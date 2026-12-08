//! A panic of any thread is written into the log (terminal, the lines in memory, the log files) with its thread, place,
//! message and backtrace, before the standard hook prints it. The release build aborts on a panic, so the files are drained
//! first: without it the lines still queued for the background writer, the crash among them, would be lost.

use super::{DRAIN_WAIT, SINKS};
use crate::settings::LogObscurer;
use std::backtrace::Backtrace;
use std::panic::PanicHookInfo;

/// Installs the hook (once, right after the subscriber).
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("unnamed");
        let message = payload_text(info);
        let location = info.location().map_or_else(
            || "unknown".to_owned(),
            |l| format!("{}:{}:{}", l.file(), l.line(), l.column()),
        );
        let backtrace = Backtrace::force_capture();
        tracing::error!(
            thread = thread_name,
            location = %location,
            reason = %LogObscurer::foreign_text(&message, None),
            backtrace = %backtrace,
            "[Crash] RustView panicked"
        );
        // A panic ends the process when the build aborts, or when it unwinds the main thread; a caught panic of another
        // thread (the thumbnail runner) must not close the files.
        if cfg!(panic = "abort") || thread_name == "main" {
            tracing::error!("[Crash] Writing the log files before the process ends");
            SINKS.drain_files(DRAIN_WAIT);
        }
        previous(info);
    }));
}

fn payload_text(info: &PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_owned())
}
