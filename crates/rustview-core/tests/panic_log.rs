//! A panic that ends the process (here: one of a thread named "main", as in an unwinding build) is written into the log file
//! with its place and message before the process could end.

use rustview_core::logging::{self, LogLevel};
use std::fs;

#[test]
fn a_panic_reaches_the_log_file() {
    let dir = tempfile::tempdir().unwrap();
    logging::init_app(LogLevel::default()).unwrap();
    logging::install_panic_hook();
    logging::set_files(Some(dir.path())).unwrap();
    let crashed = std::thread::Builder::new()
        .name("main".into())
        .spawn(|| panic!("test crash {}", 42))
        .unwrap()
        .join();
    assert!(crashed.is_err());
    let log = fs::read_to_string(dir.path().join("rustview.log")).unwrap();
    assert!(log.contains("[Crash] RustView panicked"), "{log}");
    assert!(log.contains("reason=test crash 42"), "{log}");
    assert!(log.contains("panic_log.rs"), "{log}");
    assert!(
        log.contains("[Crash] Writing the log files before the process ends"),
        "{log}"
    );
}
