//! Process-wide control of human-readable diagnostics.
//!
//! `--json` output is meant to be machine-readable, so while that mode is
//! active every warning/notice that would normally be written to stderr is
//! suppressed. The switch is global because diagnostics are emitted from deep
//! inside the mirror/network helpers, which do not know the output mode.

use std::sync::atomic::{AtomicBool, Ordering};

static QUIET: AtomicBool = AtomicBool::new(false);

/// Silence (or re-enable) diagnostics for the rest of the process.
pub fn set_quiet(quiet: bool) {
    QUIET.store(quiet, Ordering::Relaxed);
}

/// Whether diagnostics are currently suppressed.
pub fn quiet() -> bool {
    QUIET.load(Ordering::Relaxed)
}

/// `eprintln!` that is suppressed in quiet mode.
#[macro_export]
macro_rules! diagln {
    ($($arg:tt)*) => {
        if !$crate::diag::quiet() {
            eprintln!($($arg)*);
        }
    };
}
