//! Settings shared by our services.
//!
//! [`Settings`] holds a service's runtime configuration. Use
//! [`Settings::from_json`] to load it from JSON and [`Settings::to_json`] to
//! write it back.
//!
//! # JSON format
//!
//! Settings are stored as a single JSON object with these fields:
//!
//! | Field          | Type             | Required | Constraint        |
//! | -------------- | ---------------- | -------- | ----------------- |
//! | `service_name` | string           | yes      |                   |
//! | `port`         | integer          | yes      | 1 to 65535        |
//! | `workers`      | integer          | yes      | 1 to 4294967295   |
//! | `tags`         | array of strings | no       | defaults to `[]`  |
//!
//! Unknown and duplicate fields are rejected.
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
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};

use serde::{Deserialize, Serialize};

/// Runtime settings for a service.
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
    /// See the [crate documentation](crate#json-format) for the expected format.
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let err = Settings::from_json(r#"{"service_name": "a", "port": 0, "workers": 1}"#)
    ///     .unwrap_err();
    /// assert_eq!(err.field(), Some("port"));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] if `text`
    ///
    /// - is not well-formed JSON, or is not a JSON object,
    /// - lacks `service_name`, `port` or `workers`,
    /// - contains an unknown or duplicate field,
    /// - has a field of the wrong type, or
    /// - has `port` outside 1 to 65535 or `workers` outside 1 to [`u32::MAX`].
    pub fn from_json(text: impl AsRef<str>) -> Result<Self, ParseError> {
        let text = text.as_ref();
        reject_non_object(text)?;
        let raw: RawSettings = serde_json::from_str(text)?;

        let port = u16::try_from(raw.port)
            .ok()
            .filter(|&p| p >= 1)
            .ok_or_else(|| {
                ParseError::invalid(
                    "port",
                    format!("must be between 1 and 65535, got {}", raw.port),
                )
            })?;

        let workers = u32::try_from(raw.workers)
            .ok()
            .filter(|&w| w >= 1)
            .ok_or_else(|| {
                ParseError::invalid(
                    "workers",
                    format!("must be between 1 and {}, got {}", u32::MAX, raw.workers),
                )
            })?;

        Ok(Self {
            service_name: raw.service_name,
            port,
            workers,
            tags: raw.tags,
        })
    }

    /// Writes the settings as pretty-printed JSON.
    ///
    /// For any settings that satisfy the constraints in the
    /// [crate documentation](crate#json-format), passing the output to
    /// [`Settings::from_json`] yields a value equal to `self`. Settings built
    /// by hand with `port` or `workers` set to `0` are written as-is, and
    /// will be rejected when read back.
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let settings = Settings {
    ///     service_name: "billing".to_owned(),
    ///     port: 8080,
    ///     workers: 4,
    ///     tags: vec!["eu".to_owned()],
    /// };
    /// assert!(settings.to_json().contains("\"port\": 8080"));
    /// ```
    ///
    /// # Panics
    ///
    /// Does not panic in practice; serializing these field types into a
    /// `String` has no failure path.
    #[must_use]
    pub fn to_json(&self) -> String {
        let out = OutSettings {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        // Serializing strings, integers and string arrays into a `String`
        // has no failure path in serde_json.
        serde_json::to_string_pretty(&out).expect("serializing settings to JSON cannot fail")
    }
}

/// Fails unless `text` starts with a JSON object.
///
/// serde's derived `Deserialize` also accepts a JSON array and maps its
/// elements to struct fields by position, which this format does not allow.
/// For anything other than an object, parsing as a map yields `serde_json`'s
/// own error (e.g. "invalid type: sequence, expected a map") with location.
fn reject_non_object(text: &str) -> Result<(), ParseError> {
    if text
        .trim_start_matches([' ', '\t', '\n', '\r'])
        .starts_with('{')
    {
        return Ok(());
    }
    match serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(text) {
        Err(e) => Err(e.into()),
        Ok(_) => unreachable!("input not starting with `{{` parsed as a JSON object: {text:?}"),
    }
}

/// Wire representation used for reading.
///
/// Numbers are read as `i64` so out-of-range values (including negative
/// ones) are reported by our own range checks with a clear message.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSettings {
    service_name: String,
    port: i64,
    workers: i64,
    #[serde(default)]
    tags: Vec<String>,
}

/// Wire representation used for writing.
#[derive(Serialize)]
struct OutSettings<'a> {
    service_name: &'a str,
    port: u16,
    workers: u32,
    tags: &'a [String],
}

/// Error returned when [`Settings::from_json`] cannot read its input.
///
/// The [`Display`] output describes what went wrong, including the field
/// name or the line and column where applicable.
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    /// Malformed JSON, wrong shape, missing/unknown field or wrong type.
    Json(serde_json::Error),
    /// Well-typed field whose value violates a constraint.
    Invalid {
        field: &'static str,
        message: String,
    },
}

impl ParseError {
    fn invalid(field: &'static str, message: String) -> Self {
        Self {
            kind: ErrorKind::Invalid { field, message },
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the input is not syntactically valid JSON.
    #[must_use]
    pub fn is_syntax(&self) -> bool {
        matches!(&self.kind, ErrorKind::Json(e) if e.is_syntax() || e.is_eof())
    }

    /// Returns the field whose value is out of range, if that caused the error.
    ///
    /// Returns `None` for syntax errors and for missing, unknown or
    /// wrongly-typed fields; their details are part of the message.
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        match &self.kind {
            ErrorKind::Invalid { field, .. } => Some(field),
            ErrorKind::Json(_) => None,
        }
    }

    /// Returns the 1-based line in the input where the error was detected.
    ///
    /// Returns `None` for out-of-range values, which are detected after parsing.
    #[must_use]
    pub fn line(&self) -> Option<usize> {
        match &self.kind {
            ErrorKind::Json(e) => Some(e.line()),
            ErrorKind::Invalid { .. } => None,
        }
    }

    /// Returns the 1-based column in the input where the error was detected.
    ///
    /// Returns `None` for out-of-range values, which are detected after parsing.
    #[must_use]
    pub fn column(&self) -> Option<usize> {
        match &self.kind {
            ErrorKind::Json(e) => Some(e.column()),
            ErrorKind::Invalid { .. } => None,
        }
    }
}

impl From<serde_json::Error> for ParseError {
    fn from(e: serde_json::Error) -> Self {
        Self {
            kind: ErrorKind::Json(e),
            backtrace: Backtrace::capture(),
        }
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Json(e) => write!(f, "invalid settings JSON: {e}")?,
            ErrorKind::Invalid { field, message } => {
                write!(f, "invalid settings: `{field}` {message}")?;
            }
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

// `source()` is intentionally not overridden: the upstream cause is already
// part of the `Display` output, and reporting it again would duplicate it in
// error chains.
impl StdError for ParseError {}
