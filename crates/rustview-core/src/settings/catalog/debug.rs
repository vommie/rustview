//! Options of the page Debug.

use super::{Show, Spec, opt};

const LEVELS: &[(&str, &str)] = &[
    ("error", "Errors"),
    ("warn", "Warnings"),
    ("info", "Info"),
    ("debug", "Debug"),
    ("trace", "Trace"),
];

pub(super) fn specs() -> Vec<Spec> {
    vec![
        opt!(
            "debug.log_level",
            Debug,
            "Log",
            "Level",
            "",
            "logging verbosity",
            Show::Choices(LEVELS),
            debug.log_level
        ),
        opt!(
            "debug.log_files",
            Debug,
            "Log",
            "Write log files",
            "rustview.log and rustview-private.log, the last 5 are kept.",
            "logging disk",
            Show::OnOff,
            debug.log_files
        ),
        opt!(
            "debug.mpv_log",
            Debug,
            "Log",
            "Detailed mpv log",
            "mpv.log for videos opened afterwards.",
            "logging video player",
            Show::OnOff,
            debug.mpv_log
        ),
        opt!(
            "debug.obfuscate_logs",
            Debug,
            "Privacy",
            "Obfuscate sensitive details like tag names and file paths in logs",
            "",
            "anonymize hide names paths",
            Show::OnOff,
            debug.obfuscate_logs
        ),
    ]
}
