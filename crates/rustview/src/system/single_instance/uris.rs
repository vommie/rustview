//! The files given on the command line and in `org.freedesktop.Application.Open`: local paths and `file://` URIs. Paths stay
//! `OsString`/`PathBuf` end to end (names need not be UTF-8); a relative path is made absolute against the working folder of
//! the process that got it, before it is handed to another instance. Other URI schemes and `-` (standard input) are refused:
//! with `Exec=rustview %F` the file manager hands over local paths only (KIO and `GVfs` mount or copy remote files).

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// Why an argument is not a file `RustView` can open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// `-`: reading a picture from standard input is not supported.
    StandardInput,
    /// A URI of another scheme than `file` (`smb://`, `https://`, ...); the scheme is named.
    Scheme(String),
    /// A `file://` URI that names no local path (another host, a broken escape).
    BadFileUri,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StandardInput => f.write_str("reading from standard input is not supported"),
            Self::Scheme(scheme) => write!(f, "{scheme}:// addresses are not supported, only local files"),
            Self::BadFileUri => f.write_str("the file:// address names no local file"),
        }
    }
}

/// The local path an argument names, absolute (against `cwd` when it was relative). Nothing is read from the drive.
pub fn to_path(argument: &OsStr, cwd: &Path) -> Result<PathBuf, Refused> {
    let bytes = argument.as_bytes();
    if bytes == b"-" {
        return Err(Refused::StandardInput);
    }
    if let Some(scheme) = uri_scheme(bytes) {
        if !scheme.eq_ignore_ascii_case("file") {
            return Err(Refused::Scheme(scheme.to_ascii_lowercase()));
        }
        return from_file_uri(argument);
    }
    let path = Path::new(argument);
    Ok(if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    })
}

/// The `file://` URI of an absolute path (percent-encoded; non-UTF-8 bytes included), for `Open`.
pub fn to_uri(path: &Path) -> Option<String> {
    url::Url::from_file_path(path).ok().map(String::from)
}

/// The scheme of `scheme://...` (RFC 3986: a letter, then letters, digits, `+`, `-`, `.`), `None` for anything else.
fn uri_scheme(bytes: &[u8]) -> Option<String> {
    let end = bytes.windows(3).position(|w| w == b"://")?;
    let scheme = &bytes[..end];
    let valid = scheme.first().is_some_and(u8::is_ascii_alphabetic)
        && scheme
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
    valid.then(|| String::from_utf8_lossy(scheme).into_owned())
}

fn from_file_uri(argument: &OsStr) -> Result<PathBuf, Refused> {
    let text = argument.to_str().ok_or(Refused::BadFileUri)?;
    let url = url::Url::parse(text).map_err(|_| Refused::BadFileUri)?;
    match url.host_str() {
        None | Some("" | "localhost") => {}
        Some(_) => return Err(Refused::BadFileUri),
    }
    url.to_file_path().map_err(|()| Refused::BadFileUri)
}

/// The paths of `arguments`, in order; refused arguments are returned apart, each with its reason.
pub fn to_paths(arguments: &[OsString], cwd: &Path) -> (Vec<PathBuf>, Vec<(OsString, Refused)>) {
    let mut paths = Vec::new();
    let mut refused = Vec::new();
    for argument in arguments {
        match to_path(argument, cwd) {
            Ok(path) => paths.push(path),
            Err(reason) => refused.push((argument.clone(), reason)),
        }
    }
    (paths, refused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    fn path(text: &str) -> Result<PathBuf, Refused> {
        to_path(OsStr::new(text), Path::new("/work"))
    }

    #[test]
    fn plain_paths_are_made_absolute() {
        assert_eq!(path("/a/b.jpg"), Ok(PathBuf::from("/a/b.jpg")));
        assert_eq!(path("b.jpg"), Ok(PathBuf::from("/work/b.jpg")));
        assert_eq!(path("../c d.png"), Ok(PathBuf::from("/work/../c d.png")));
        // A colon alone is no scheme.
        assert_eq!(path("a:b.jpg"), Ok(PathBuf::from("/work/a:b.jpg")));
    }

    #[test]
    fn file_uris_are_decoded() {
        assert_eq!(path("file:///a/b%20c.jpg"), Ok(PathBuf::from("/a/b c.jpg")));
        assert_eq!(
            path("FILE://localhost/a/%C3%A4.jpg"),
            Ok(PathBuf::from("/a/\u{e4}.jpg"))
        );
        let raw = to_path(OsStr::new("file:///a/%FF.jpg"), Path::new("/")).expect("non-UTF-8 name");
        assert_eq!(raw.as_os_str().as_bytes(), b"/a/\xff.jpg");
        assert_eq!(path("file://otherhost/a.jpg"), Err(Refused::BadFileUri));
    }

    #[test]
    fn other_schemes_and_stdin_are_refused() {
        assert_eq!(path("smb://nas/a.jpg"), Err(Refused::Scheme("smb".into())));
        assert_eq!(path("HTTPS://x/a.jpg"), Err(Refused::Scheme("https".into())));
        assert_eq!(path("-"), Err(Refused::StandardInput));
    }

    #[test]
    fn uris_round_trip() {
        let name = PathBuf::from(OsString::from_vec(b"/a/b c/\xff #%.jpg".to_vec()));
        let uri = to_uri(&name).expect("absolute path");
        assert!(uri.starts_with("file:///a/b%20c/"));
        assert_eq!(to_path(OsStr::new(&uri), Path::new("/")), Ok(name));
    }

    #[test]
    fn to_paths_keeps_the_order_and_names_the_refused() {
        let args: Vec<OsString> = ["a.jpg", "-", "/b.jpg"].iter().map(OsString::from).collect();
        let (paths, refused) = to_paths(&args, Path::new("/w"));
        assert_eq!(paths, vec![PathBuf::from("/w/a.jpg"), PathBuf::from("/b.jpg")]);
        assert_eq!(refused, vec![(OsString::from("-"), Refused::StandardInput)]);
    }
}
