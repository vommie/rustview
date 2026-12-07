use super::*;
use crate::library::Library;
use std::time::Duration;

struct Env {
    dir: tempfile::TempDir,
    lib: Library,
    dirs: ApiDirs,
}

fn env() -> Env {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::create_dir_all(data_dir.join("library.lmdb")).expect("library folder");
    let lib = Library::open(&data_dir.join("library.lmdb")).expect("open library");
    let dirs = ApiDirs {
        data_dir,
        config_dir: dir.path().join("config"),
    };
    Env { dir, lib, dirs }
}

/// Writes a PNG and makes it look settled (a fresh file is checked for a growing size first; that only costs time).
fn write_png(path: &Path, width: u32, height: u32) {
    image::RgbImage::from_pixel(width, height, image::Rgb([30, 140, 200]))
        .save(path)
        .expect("write png");
}

fn register(env: &Env, path: &Path) -> MediaId {
    ApiHandler::set_media(&env.lib, path, None, None, None, Some("RustCut".into()), false).expect("set-media");
    let (folder, name) = split_folder_and_filename(path).expect("split");
    find_record(&env.lib, &folder, &name)
        .expect("lookup")
        .expect("registered")
        .1
        .id
}

fn run(env: &Env, id: Option<MediaId>, path: Option<&Path>) -> (i32, ApiRegenerateThumbnailResponse) {
    let mut response = ApiRegenerateThumbnailResponse::default();
    let code = ApiHandler::regenerate_into(&env.lib, &env.dirs, id, path, &mut response).expect("regenerate");
    (code, response)
}

fn record(env: &Env, id: MediaId) -> MediaRecord {
    let rtxn = env.lib.raw_db().env.read_txn().expect("read txn");
    env.lib.raw_db().media.get(&rtxn, &id).expect("get").expect("record")
}

fn has_thumbnail(env: &Env, id: MediaId) -> bool {
    let rtxn = env.lib.raw_db().env.read_txn().expect("read txn");
    env.lib.raw_db().thumbnails.get(&rtxn, &id).expect("get").is_some()
}

fn ids_with_hash(env: &Env, hash: &crate::media::FileHash) -> Vec<MediaId> {
    let rtxn = env.lib.raw_db().env.read_txn().expect("read txn");
    env.lib
        .raw_db()
        .media_by_hash
        .get(&rtxn, &hash[..])
        .expect("get")
        .unwrap_or_default()
}

#[test]
fn a_stub_registered_before_the_file_existed_gets_its_facts_and_thumbnail() {
    let env = env();
    let file = env.dir.path().join("clip.png");
    let id = register(&env, &file);
    let stub = record(&env, id);
    assert_eq!(
        (stub.width, stub.file_size),
        (0, 0),
        "a stub knows nothing of the file yet"
    );
    assert!(!has_thumbnail(&env, id));

    write_png(&file, 64, 48);
    let (code, answer) = run(&env, Some(id), Some(&file));

    assert_eq!(code, 0, "{answer:?}");
    assert!(answer.found && answer.ready && answer.regenerated);
    assert_eq!(answer.media_id, Some(id));
    assert_eq!(answer.matched_by.as_deref(), Some("id"));
    let done = record(&env, id);
    assert_eq!((done.width, done.height), (64, 48));
    assert!(done.file_size > 0);
    assert_eq!(done.source.as_deref(), Some("RustCut"), "the source stays");
    assert!(has_thumbnail(&env, id));
    assert!(ids_with_hash(&env, &done.file_hash).contains(&id));
    assert!(
        !ids_with_hash(&env, &stub.file_hash).contains(&id),
        "the stub's hash left the index"
    );
}

#[test]
fn a_rerendered_file_replaces_the_thumbnail_and_the_facts() {
    let env = env();
    let file = env.dir.path().join("again.png");
    write_png(&file, 64, 48);
    let id = register(&env, &file);
    assert_eq!(run(&env, Some(id), Some(&file)).0, 0);
    let first = record(&env, id);
    let first_thumb = {
        let rtxn = env.lib.raw_db().env.read_txn().expect("read txn");
        env.lib.raw_db().thumbnails.get(&rtxn, &id).expect("get")
    };

    std::thread::sleep(Duration::from_millis(20));
    write_png(&file, 32, 80);
    let (code, answer) = run(&env, Some(id), Some(&file));

    assert_eq!(code, 0, "{answer:?}");
    let second = record(&env, id);
    assert_eq!((second.width, second.height), (32, 80));
    assert_ne!(second.file_hash, first.file_hash);
    assert!(
        ids_with_hash(&env, &first.file_hash).is_empty(),
        "the old file's hash left the index"
    );
    let second_thumb = {
        let rtxn = env.lib.raw_db().env.read_txn().expect("read txn");
        env.lib.raw_db().thumbnails.get(&rtxn, &id).expect("get")
    };
    assert_ne!(first_thumb, second_thumb, "a new thumbnail was stored");
}

#[test]
fn a_stale_id_falls_back_to_the_record_at_the_path() {
    let env = env();
    let file = env.dir.path().join("new.png");
    write_png(&file, 20, 20);
    let id = register(&env, &file);

    let (code, answer) = run(&env, Some(id + 1000), Some(&file));
    assert_eq!(code, 0, "{answer:?}");
    assert_eq!(answer.media_id, Some(id));
    assert_eq!(answer.matched_by.as_deref(), Some("path"));

    let (code, answer) = run(&env, Some(id), None);
    assert_eq!(
        (code, answer.matched_by.as_deref()),
        (0, Some("id")),
        "the id alone is enough"
    );
}

#[test]
fn an_id_of_a_record_elsewhere_is_not_used_for_another_file() {
    let env = env();
    let elsewhere = env.dir.path().join("elsewhere.png");
    write_png(&elsewhere, 20, 20);
    let id = register(&env, &elsewhere);
    let unknown = env.dir.path().join("unknown.png");
    write_png(&unknown, 20, 20);

    let (code, answer) = run(&env, Some(id), Some(&unknown));
    assert_eq!(code, 2);
    assert!(!answer.found && !answer.regenerated);
}

#[test]
fn nothing_is_done_for_unknown_missing_or_deleted_media() {
    let env = env();
    let (code, answer) = run(&env, None, Some(&env.dir.path().join("none.png")));
    assert_eq!((code, answer.found), (2, false));
    let (code, answer) = run(&env, Some(4242), None);
    assert_eq!((code, answer.found), (2, false));

    let missing = env.dir.path().join("missing.png");
    let id = register(&env, &missing);
    let (code, answer) = run(&env, Some(id), Some(&missing));
    assert_eq!(code, 2);
    assert!(answer.found && !answer.ready && !answer.regenerated, "{answer:?}");
    assert!(!has_thumbnail(&env, id));

    let deleted = env.dir.path().join("deleted.png");
    write_png(&deleted, 10, 10);
    let id = register(&env, &deleted);
    {
        let mut rec = record(&env, id);
        rec.is_deleted = true;
        let mut wtxn = env.lib.raw_db().env.write_txn().expect("write txn");
        env.lib.raw_db().media.put(&mut wtxn, &id, &rec).expect("put");
        wtxn.commit().expect("commit");
    }
    let (code, answer) = run(&env, Some(id), Some(&deleted));
    assert_eq!(code, 2);
    assert!(answer.found && !answer.regenerated);
    assert!(record(&env, id).is_deleted, "a deleted record is not brought back");
}

#[test]
fn an_undecodable_file_is_an_error_and_keeps_the_old_thumbnail() {
    let env = env();
    let file = env.dir.path().join("broken.png");
    write_png(&file, 16, 16);
    let id = register(&env, &file);
    assert_eq!(run(&env, Some(id), Some(&file)).0, 0);
    let before = record(&env, id);

    std::fs::write(&file, b"no picture").expect("break the file");
    let mut response = ApiRegenerateThumbnailResponse::default();
    let error = ApiHandler::regenerate_into(&env.lib, &env.dirs, Some(id), Some(&file), &mut response)
        .expect_err("an undecodable file fails");
    assert!(matches!(error, ApiError::Thumbnail(_)), "{error}");
    assert!(has_thumbnail(&env, id));
    assert_eq!(record(&env, id).file_hash, before.file_hash, "nothing was committed");
}

#[test]
fn the_settings_are_read_without_writing_anything() {
    let env = env();
    let config = thumbnail_config(&env.dirs.config_dir);
    assert_eq!(config.max_bound, ThumbnailConfig::default().max_bound);
    assert!(!env.dirs.config_dir.exists(), "no settings file is made");
}
