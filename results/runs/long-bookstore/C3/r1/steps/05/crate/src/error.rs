//! Helpers shared by the crate's error types.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Formatter};

/// Appends a captured backtrace to an error message, if one was captured.
pub(crate) fn write_backtrace(f: &mut Formatter<'_>, backtrace: &Backtrace) -> fmt::Result {
    if backtrace.status() == BacktraceStatus::Captured {
        write!(f, "\n\nbacktrace:\n{backtrace}")?;
    }
    Ok(())
}
