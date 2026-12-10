//! The pre-cache of a paging viewer tab: the pictures around the shown one are decoded ahead into memory, so paging shows
//! them at once. The viewer tab plans a window (`plan`: the shown picture, then `count` pictures in the paging direction,
//! then `count` on the other side; `window.rs`), the store keeps what the window still holds and drops the rest
//! (`store.rs`), and a few worker threads decode the missing pictures in the window's order, at exactly the size a tile
//! decodes for (`decode`). Rules:
//!
//! - The shown picture comes first: the workers wait while a tile decodes its own picture (`visible_started` /
//!   `visible_done`), so pre-caching never delays the picture the user is looking at, also not the first one.
//! - A tile asks the cache before it decodes (`lookup`): a picture that is ready is shown at once, one that is being decoded
//!   is handed to the tile when it is done (never decoded twice), otherwise the tile decodes it itself.
//! - Memory is bounded twice: by the number of pictures (Settings > Viewer) and by the cache's share of the RAM budget
//!   (`MemoryPlan::picture_cache_bytes`); far pictures are left out first.
//! - A file that changed on the drive is never shown from the cache: a page step compares the file's identity with the one
//!   taken when it was decoded (`validate`, on the page worker), a refresh drops it (`forget`).

mod store;
mod window;

pub use store::{Key, Lookup};
pub use window::positions;

use crate::viewer::edit::tile_edit::EditSource;
use crate::viewer::multiview::follow::TileKey;
use crate::viewer::multiview::image_decode;
use parking_lot::{Condvar, Mutex};
use rustview_core::image_edit::conflict::FileIdentity;
use rustview_core::image_edit::probe;
use rustview_core::media::MediaFormat;
use rustview_core::settings::LogObscurer;
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::collections::HashMap;
use std::fs::Metadata;
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use store::{Store, Weighed};

/// A decoded picture with what the decoder learned about its file.
#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: SharedPixelBuffer<Rgb8Pixel>,
    pub source: EditSource,
}

impl Weighed for Picture {
    fn bytes(&self) -> usize {
        self.pixels.as_bytes().len()
    }
}

/// Gets the picture of a tile that waited for a running decode (called on the worker thread).
pub type Waiter = Box<dyn FnOnce(Result<Picture, String>) + Send>;

/// A tile decoding its own picture longer than this no longer holds the workers back (a decode whose result never arrived).
const VISIBLE_HOLD: Duration = Duration::from_secs(3);

struct Shared {
    store: Store<Picture, Waiter>,
    /// Pictures on each side of the shown one; 0 = the pre-cache is off.
    count: usize,
    /// Tiles decoding their own picture, since when.
    visible: HashMap<TileKey, Instant>,
    workers_started: bool,
    /// When the last page step started (for the log of how long it took until its picture showed).
    page_started: Option<Instant>,
}

static STATE: LazyLock<(Mutex<Shared>, Condvar)> = LazyLock::new(|| {
    (
        Mutex::new(Shared {
            store: Store::new(0),
            count: 0,
            visible: HashMap::new(),
            workers_started: false,
            page_started: None,
        }),
        Condvar::new(),
    )
});

/// Decodes the picture at `path` fitted into `max_w` x `max_h` (any thread): the one decoder of image tiles and the pre-cache.
pub fn decode(path: &Path, max_w: u32, max_h: u32) -> Result<Picture, String> {
    // The identity is taken before the pixels are read: a change while decoding shows up when saving.
    let identity = FileIdentity::read(path).ok();
    let (width, height, pixels) = image_decode::load_scaled(path, max_w, max_h)?;
    let format = MediaFormat::from_path(path);
    Ok(Picture {
        width,
        height,
        pixels,
        source: EditSource {
            identity,
            probe: probe::probe(path, format).map_err(|e| e.to_string()),
            format,
            size: (width, height),
        },
    })
}

/// Sets how many pictures on each side are decoded ahead (0 = off) and the bytes they may take.
pub fn configure(count: usize, budget_bytes: usize) {
    let (lock, signal) = &*STATE;
    let mut shared = lock.lock();
    shared.count = count;
    shared.store.set_budget(budget_bytes);
    if count == 0 {
        shared.store.clear();
    }
    tracing::info!(
        count,
        budget_mb = budget_bytes / (1024 * 1024),
        "[Precache] Pictures decoded ahead while paging"
    );
    signal.notify_all();
}

/// Pictures on each side of the shown one (0 = off).
pub fn count() -> usize {
    STATE.0.lock().count
}

/// Holds the pictures of `keys` (in priority order, all of one size) and decodes the missing ones on the workers.
pub fn plan(keys: Vec<Key>) {
    let (lock, signal) = &*STATE;
    let mut shared = lock.lock();
    if shared.count == 0 {
        return;
    }
    let estimate = keys.first().map_or(0, |k| {
        usize::try_from(u64::from(k.width) * u64::from(k.height) * 3).unwrap_or(usize::MAX)
    });
    let asked = keys.len();
    let wanted = shared.store.plan(keys, estimate);
    let (ready, bytes, running) = shared.store.stats();
    tracing::debug!(
        asked,
        wanted,
        ready,
        mb = bytes / (1024 * 1024),
        running,
        "[Precache] Window planned"
    );
    if !shared.workers_started {
        shared.workers_started = start_workers();
    }
    signal.notify_all();
}

/// The picture of `path` at that size: ready, being decoded (then `waiter` gets it), or not there.
pub fn lookup(path: &Path, max_w: u32, max_h: u32, waiter: Waiter) -> Lookup<Picture> {
    let key = Key {
        path: path.to_path_buf(),
        width: max_w,
        height: max_h,
    };
    STATE.0.lock().store.lookup(&key, waiter)
}

/// A picture a tile decoded itself: kept when the window wants it.
pub fn offer(path: &Path, max_w: u32, max_h: u32, picture: &Picture) {
    let key = Key {
        path: path.to_path_buf(),
        width: max_w,
        height: max_h,
    };
    STATE.0.lock().store.offer(&key, picture);
}

/// The file at `path` may have changed (a refresh): its pictures are dropped.
pub fn forget(path: &Path) {
    let dropped = STATE.0.lock().store.forget(path);
    if dropped > 0 {
        tracing::debug!(dropped, "[Precache] Pictures of a refreshed file were dropped");
    }
}

/// Drops the pictures of `path` when the file is not the one they were decoded from (page worker; `metadata` was just read).
pub fn validate(path: &Path, metadata: &Metadata) {
    let now = FileIdentity::of_metadata(metadata);
    let mut shared = STATE.0.lock();
    let changed = shared
        .store
        .ready_value(path)
        .any(|picture| picture.source.identity.is_some_and(|then| then != now));
    if changed {
        shared.store.forget(path);
        tracing::info!(media = %LogObscurer::path(path), "[Precache] The file changed since it was decoded; it is decoded again");
    }
}

/// Drops everything (no viewer tab pages any more).
pub fn clear() {
    let mut shared = STATE.0.lock();
    let (ready, bytes, _) = shared.store.stats();
    shared.store.clear();
    if ready > 0 {
        tracing::info!(ready, mb = bytes / (1024 * 1024), "[Precache] Cleared");
    }
}

/// A tile started decoding its own picture: the workers wait until it is there.
pub fn visible_started(tile: TileKey) {
    STATE.0.lock().visible.insert(tile, Instant::now());
}

/// The picture of `tile` arrived (or the tile left): the workers go on.
pub fn visible_done(tile: TileKey) {
    let (lock, signal) = &*STATE;
    if lock.lock().visible.remove(&tile).is_some() {
        signal.notify_all();
    }
}

/// A page step starts now.
pub fn page_started() {
    STATE.0.lock().page_started = Some(Instant::now());
}

/// The picture of the last page step is in its tile: logs how long the step took.
pub fn page_shown(from_cache: bool) {
    let started = STATE.0.lock().page_started.take();
    if let Some(started) = started {
        tracing::info!(
            elapsed_us = started.elapsed().as_micros(),
            from_cache,
            "[Precache] Page step shows its picture"
        );
    }
}

/// The worker threads: as many as leave two cores to the UI and the shown picture, at most four.
fn start_workers() -> bool {
    let cores = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
    let workers = cores.saturating_sub(2).clamp(1, 4);
    let mut started = 0;
    for n in 0..workers {
        match std::thread::Builder::new().name(format!("precache-{n}")).spawn(work) {
            Ok(_) => started += 1,
            Err(e) => tracing::error!(error = %e, "[Precache] A worker could not start"),
        }
    }
    tracing::info!(workers = started, cores, "[Precache] Workers started");
    started > 0
}

fn work() {
    let (lock, signal) = &*STATE;
    loop {
        let key = {
            let mut shared = lock.lock();
            loop {
                let now = Instant::now();
                shared
                    .visible
                    .retain(|_, since| now.duration_since(*since) < VISIBLE_HOLD);
                if shared.count > 0
                    && shared.visible.is_empty()
                    && let Some(key) = shared.store.next_job()
                {
                    break key;
                }
                // Woken by a plan, a picture shown or a setting; the timeout ends a hold whose picture never arrived.
                signal.wait_for(&mut shared, VISIBLE_HOLD);
            }
        };
        let started = Instant::now();
        let result = decode(&key.path, key.width, key.height);
        let decode_ms = started.elapsed().as_millis();
        let waiters = lock.lock().store.finish(&key, result.as_ref().map_err(|_| ()));
        match &result {
            Ok(picture) => tracing::debug!(
                decode_ms,
                width = picture.width,
                height = picture.height,
                waiting_tiles = waiters.len(),
                "[Precache] Picture decoded ahead"
            ),
            Err(e) => {
                tracing::info!(media = %LogObscurer::path(&key.path), error = %LogObscurer::foreign_text(e, Some(&key.path)),
                "[Precache] A picture could not be decoded ahead");
            }
        }
        for waiter in waiters {
            waiter(result.clone());
        }
    }
}
