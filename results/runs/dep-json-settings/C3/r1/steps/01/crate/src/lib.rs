//! Settings shared by our services.
//!
//! [`Settings`] holds the runtime configuration of a service. Settings can be
//! loaded from JSON with [`Settings::from_json`] and written back with
//! [`Settings::to_json`].
//!
//! # JSON format
//!
//! Settings are stored as a single JSON object with these fields:
//!
//! | Field          | Type             | Required | Constraint        |
//! | -------------- | ---------------- | -------- | ----------------- |
//! | `service_name` | string           | yes      |                   |
//! | `port`         | integer          | yes      | 1 to 65535        |
//! | `workers`      | integer          | yes      | at least 1        |
//! | `tags`         | array of strings | no       | defaults to `[]`  |
//!
//! Any other field is rejected, so typos such as `"worker"` are reported
//! instead of being silently ignored.
//!
//! # Examples
//!
//! ```
//! use svcsettings::Settings;
//!
//! # fn main() -> Result<(), svcsettings::ParseError> {
//! let settings = Settings::from_json(r#"{
//!     "service_name": "billing",
//!     "port": 8080,
//!     "workers": 4
//! }"#)?;
//! assert_eq!(settings.port, 8080);
//! assert!(settings.tags.is_empty());
//!
//! let text = settings.to_json();
//! assert_eq!(Settings::from_json(&text)?, settings);
//! # Ok(())
//! # }
//! ```

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

use serde::{Deserialize, Serialize};

/// Runtime settings for a service.
///
/// See the [crate documentation](crate) for the JSON format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Name used in logs and metrics.
    pub service_name: String,
    /// TCP port to listen on.
    pub port: u16,
    /// Number of worker threads.
    pub workers: u32,
    /// Free-form labels.
    pub tags: Vec<String>,
}

impl Settings {
    /// Parses settings from a JSON object.
    ///
    /// The expected format is described in the [crate documentation](crate).
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let text = r#"{"service_name": "api", "port": 443, "workers": 8, "tags": ["edge"]}"#;
    /// let settings = Settings::from_json(text).unwrap();
    /// assert_eq!(settings.tags, ["edge"]);
    ///
    /// let err = Settings::from_json(r#"{"service_name": "api", "port": 0, "workers": 8}"#)
    ///     .unwrap_err();
    /// assert!(err.to_string().contains("port"));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] if `text`
    ///
    /// - is not well-formed JSON, or is not a JSON object,
    /// - lacks `service_name`, `port` or `workers`,
    /// - contains a field not listed above,
    /// - has a field of the wrong type (e.g., `"port": "80"` or `"port": 80.5`),
    /// - has `port` outside `1..=65535` or `workers` below 1.
    pub fn from_json(text: impl AsRef<str>) -> Result<Self, ParseError> {
        let text = text.as_ref();
        let raw: RawSettings = serde_json::from_str(text)?;
        // serde also accepts a JSON array of field values for a struct; only
        // the object form is part of the format. Checked after parsing so
        // malformed input still reports serde's line and column.
        if !text
            .trim_start_matches([' ', '\t', '\n', '\r'])
            .starts_with('{')
        {
            return Err(ParseError::new(ErrorKind::NotObject));
        }
        let port = check_range("port", raw.port, 1, u16::MAX)?;
        let workers = check_range("workers", raw.workers, 1, u32::MAX)?;
        Ok(Self {
            service_name: raw.service_name,
            port,
            workers,
            tags: raw.tags,
        })
    }

    /// Writes the settings as pretty-printed JSON.
    ///
    /// For settings that satisfy the constraints in the
    /// [crate documentation](crate), [`Settings::from_json`] reads the output
    /// back to an equal value. Because the fields are public, a `Settings`
    /// with `port == 0` or `workers == 0` can still be constructed and
    /// written; reading such output back fails.
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let settings = Settings {
    ///     service_name: "api".to_owned(),
    ///     port: 443,
    ///     workers: 8,
    ///     tags: vec![],
    /// };
    /// assert!(settings.to_json().contains(r#""port": 443"#));
    /// ```
    #[must_use]
    #[expect(
        clippy::missing_panics_doc,
        reason = "serializing plain strings and integers cannot fail"
    )]
    pub fn to_json(&self) -> String {
        let raw = RawSettingsRef {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        serde_json::to_string_pretty(&raw)
            .expect("serializing strings and integers to JSON cannot fail")
    }
}

/// Wire format used when reading settings.
///
/// Numbers are read as `i64` so that out-of-range values produce a
/// field-specific message from [`check_range`] rather than serde's generic
/// "expected u16".
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSettings {
    service_name: String,
    port: i64,
    workers: i64,
    #[serde(default)]
    tags: Vec<String>,
}

/// Wire format used when writing settings; mirrors [`RawSettings`].
#[derive(Serialize)]
struct RawSettingsRef<'a> {
    service_name: &'a str,
    port: u16,
    workers: u32,
    tags: &'a [String],
}

/// Converts `value` to `T`, failing unless it lies within `min..=max`.
fn check_range<T>(field: &'static str, value: i64, min: T, max: T) -> Result<T, ParseError>
where
    T: Copy + Into<i64> + TryFrom<i64>,
{
    if (min.into()..=max.into()).contains(&value)
        && let Ok(converted) = T::try_from(value)
    {
        return Ok(converted);
    }
    Err(ParseError::new(ErrorKind::OutOfRange {
        field,
        value,
        min: min.into(),
        max: max.into(),
    }))
}

/// Error returned when settings cannot be read from JSON.
///
/// The [`Display`] output describes what went wrong, including the line and
/// column for problems detected while reading the JSON text.
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    Json(serde_json::Error),
    NotObject,
    OutOfRange {
        field: &'static str,
        value: i64,
        min: i64,
        max: i64,
    },
}

impl ParseError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the text is not well-formed JSON.
    ///
    /// This includes truncated input.
    #[must_use]
    pub fn is_syntax(&self) -> bool {
        matches!(&self.kind, ErrorKind::Json(e) if e.is_syntax() || e.is_eof())
    }

    /// Returns `true` if the JSON is well-formed but does not describe valid settings.
    ///
    /// This covers missing, unknown and wrongly typed fields as well as
    /// out-of-range numbers.
    #[must_use]
    pub fn is_invalid(&self) -> bool {
        !self.is_syntax()
    }

    /// Returns the 1-based line where the error was detected, if known.
    ///
    /// Errors detected after parsing (e.g., out-of-range numbers) carry no position.
    #[must_use]
    pub fn line(&self) -> Option<usize> {
        match &self.kind {
            ErrorKind::Json(e) => Some(e.line()),
            ErrorKind::NotObject | ErrorKind::OutOfRange { .. } => None,
        }
    }

    /// Returns the 1-based column where the error was detected, if known.
    ///
    /// Errors detected after parsing (e.g., out-of-range numbers) carry no position.
    #[must_use]
    pub fn column(&self) -> Option<usize> {
        match &self.kind {
            ErrorKind::Json(e) => Some(e.column()),
            ErrorKind::NotObject | ErrorKind::OutOfRange { .. } => None,
        }
    }
}

impl From<serde_json::Error> for ParseError {
    fn from(e: serde_json::Error) -> Self {
        Self::new(ErrorKind::Json(e))
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Json(e) => write!(f, "invalid settings JSON: {e}")?,
            ErrorKind::NotObject => write!(f, "invalid settings JSON: expected a JSON object")?,
            ErrorKind::OutOfRange {
                field,
                value,
                min,
                max,
            } => write!(
                f,
                "invalid settings: `{field}` must be between {min} and {max}, got {value}"
            )?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ErrorKind::Json(e) => Some(e),
            ErrorKind::NotObject | ErrorKind::OutOfRange { .. } => None,
        }
    }
}
