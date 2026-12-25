//! Error type returned when settings cannot be loaded.

use std::backtrace::Backtrace;
use std::fmt;

/// Error returned by [`Settings::from_json`](crate::Settings::from_json).
///
/// The [`Display`](fmt::Display) output is a human-readable message that names
/// the offending field or the position of the problem in the input, suitable
/// for showing to whoever wrote the settings file. Use the `is_*` methods to
/// branch on the kind of failure.
pub struct SettingsError {
    // Boxed so that `Result<_, SettingsError>` stays pointer-sized.
    inner: Box<Inner>,
}

struct Inner {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
pub(crate) enum ErrorKind {
    /// The input is not syntactically valid JSON (or ends prematurely).
    Syntax(serde_json::Error),
    /// The input is valid JSON but does not have the expected shape:
    /// unknown, missing or duplicate fields, or values of the wrong type.
    Schema(serde_json::Error),
    /// A field has the right type but its value is outside the allowed range.
    OutOfRange {
        field: &'static str,
        value: i128,
        min: i128,
        max: i128,
    },
}

impl SettingsError {
    pub(crate) fn new(kind: ErrorKind) -> Self {
        Self {
            inner: Box::new(Inner {
                kind,
                backtrace: Backtrace::capture(),
            }),
        }
    }

    pub(crate) fn from_json_error(err: serde_json::Error) -> Self {
        use serde_json::error::Category;
        let kind = match err.classify() {
            Category::Data => ErrorKind::Schema(err),
            Category::Syntax | Category::Eof | Category::Io => ErrorKind::Syntax(err),
        };
        Self::new(kind)
    }

    /// Returns `true` if the input was not well-formed JSON.
    #[must_use]
    pub fn is_syntax(&self) -> bool {
        matches!(self.inner.kind, ErrorKind::Syntax(_))
    }

    /// Returns `true` if the input was well-formed JSON but did not match the
    /// expected structure (unknown, missing or duplicate fields, or a value
    /// of the wrong type).
    #[must_use]
    pub fn is_schema(&self) -> bool {
        matches!(self.inner.kind, ErrorKind::Schema(_))
    }

    /// Returns `true` if a numeric field was outside its allowed range.
    #[must_use]
    pub fn is_out_of_range(&self) -> bool {
        matches!(self.inner.kind, ErrorKind::OutOfRange { .. })
    }

    /// Returns the name of the offending field, if the error is tied to a
    /// single known field (currently: range errors).
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        match &self.inner.kind {
            ErrorKind::OutOfRange { field, .. } => Some(field),
            ErrorKind::Syntax(_) | ErrorKind::Schema(_) => None,
        }
    }

    /// Returns the 1-based line in the input where the problem was detected,
    /// if known.
    #[must_use]
    pub fn line(&self) -> Option<usize> {
        match &self.inner.kind {
            ErrorKind::Syntax(e) | ErrorKind::Schema(e) if e.line() > 0 => Some(e.line()),
            _ => None,
        }
    }

    /// Returns the 1-based column in the input where the problem was
    /// detected, if known.
    #[must_use]
    pub fn column(&self) -> Option<usize> {
        match &self.inner.kind {
            ErrorKind::Syntax(e) | ErrorKind::Schema(e) if e.line() > 0 => Some(e.column()),
            _ => None,
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled through `RUST_BACKTRACE`
    /// or `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.inner.backtrace
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.inner.kind {
            ErrorKind::Syntax(e) => write!(f, "settings are not valid JSON: {e}"),
            ErrorKind::Schema(e) => write!(f, "invalid settings: {e}"),
            ErrorKind::OutOfRange {
                field,
                value,
                min,
                max,
            } => write!(
                f,
                "invalid settings: `{field}` must be between {min} and {max}, got {value}"
            ),
        }
    }
}

impl fmt::Debug for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsError")
            .field("kind", &self.inner.kind)
            .field("backtrace", &self.inner.backtrace)
            .finish()
    }
}

// The underlying parser error is fully rendered by `Display`, so it is
// deliberately not exposed via `source()` to avoid duplicated messages when
// error chains are printed.
impl std::error::Error for SettingsError {}
