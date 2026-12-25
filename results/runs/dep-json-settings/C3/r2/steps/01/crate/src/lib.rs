//! Settings shared by our services.
//!
//! [`Settings`] holds the runtime configuration of a service. Settings can be
//! loaded from a JSON document with [`Settings::from_json`] and written back
//! with [`Settings::to_json`].
//!
//! # JSON format
//!
//! The document must be a single JSON object with these fields, and no others:
//!
//! | Field          | Type             | Constraint          | Required |
//! | -------------- | ---------------- | ------------------- | -------- |
//! | `service_name` | string           |                     | yes      |
//! | `port`         | integer          | `1..=65535`         | yes      |
//! | `workers`      | integer          | at least `1`        | yes      |
//! | `tags`         | array of strings |                     | no, defaults to `[]` |
//!
//! ```
//! use svcsettings::Settings;
//!
//! let settings = Settings::from_json(r#"{
//!     "service_name": "billing",
//!     "port": 8080,
//!     "workers": 4,
//!     "tags": ["prod"]
//! }"#)?;
//! assert_eq!(settings.port, 8080);
//!
//! let text = settings.to_json();
//! assert_eq!(Settings::from_json(&text)?, settings);
//! # Ok::<(), svcsettings::ParseError>(())
//! ```

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

use serde::de::value::MapAccessDeserializer;
use serde::de::{Deserializer, MapAccess, Visitor};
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
    /// See the [crate-level documentation](crate#json-format) for the expected format.
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let s = Settings::from_json(r#"{"service_name": "api", "port": 80, "workers": 2}"#)?;
    /// assert!(s.tags.is_empty());
    /// # Ok::<(), svcsettings::ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] if `text` is not valid JSON, is not an object,
    /// contains unknown fields, lacks a required field, has a field of the
    /// wrong type, or has a `port` outside `1..=65535` or `workers` below `1`.
    pub fn from_json(text: impl AsRef<str>) -> Result<Self, ParseError> {
        let ObjectOnly(raw): ObjectOnly<RawSettings> = serde_json::from_str(text.as_ref())?;

        let port = u16::try_from(raw.port)
            .ok()
            .filter(|&p| p != 0)
            .ok_or_else(|| ParseError::out_of_range("port", raw.port, "1 to 65535"))?;
        let workers = u32::try_from(raw.workers)
            .ok()
            .filter(|&w| w != 0)
            .ok_or_else(|| ParseError::out_of_range("workers", raw.workers, "1 to 4294967295"))?;

        Ok(Self {
            service_name: raw.service_name,
            port,
            workers,
            tags: raw.tags,
        })
    }

    /// Writes the settings as pretty-printed JSON.
    ///
    /// For any settings value accepted by [`Settings::from_json`], parsing the
    /// output yields an equal value. Since the fields are public, a value with
    /// `port` or `workers` set to `0` can be constructed directly; such values
    /// are written as-is and will be rejected when read back.
    ///
    /// # Panics
    ///
    /// Never panics in practice; serializing strings and integers cannot fail.
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let s = Settings {
    ///     service_name: "api".into(),
    ///     port: 443,
    ///     workers: 8,
    ///     tags: vec![],
    /// };
    /// assert!(s.to_json().contains("\"port\": 443"));
    /// ```
    #[must_use]
    pub fn to_json(&self) -> String {
        let out = SettingsRef {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        // Strings, integers and string arrays always serialize successfully.
        serde_json::to_string_pretty(&out).expect("serializing settings to JSON cannot fail")
    }
}

/// On-disk shape used for parsing.
///
/// Numbers are read as `i64` so that out-of-range values (including negative
/// ones) are reported with a domain-specific message rather than a generic
/// integer-type error.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSettings {
    service_name: String,
    port: i64,
    workers: i64,
    #[serde(default)]
    tags: Vec<String>,
}

/// Deserializes `T` only from a JSON object.
///
/// Derived `Deserialize` impls for structs also accept arrays of field values
/// in declaration order (e.g. `["api", 80, 4]`), which is not a valid settings
/// document. This wrapper rejects anything but a map before delegating to `T`.
struct ObjectOnly<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for ObjectOnly<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T>(std::marker::PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjectVisitor<T> {
            type Value = ObjectOnly<T>;

            fn expecting(&self, f: &mut Formatter<'_>) -> fmt::Result {
                f.write_str("a settings object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(ObjectOnly)
            }
        }

        deserializer.deserialize_map(ObjectVisitor(std::marker::PhantomData))
    }
}

/// On-disk shape used for writing; mirrors [`RawSettings`].
#[derive(Serialize)]
struct SettingsRef<'a> {
    service_name: &'a str,
    port: u16,
    workers: u32,
    tags: &'a [String],
}

/// Error returned when settings cannot be parsed from JSON.
///
/// The [`Display`] output describes what went wrong, including the line and
/// column for errors that can be located in the input.
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    Json(serde_json::Error),
    OutOfRange {
        field: &'static str,
        value: i64,
        expected: &'static str,
    },
}

impl ParseError {
    fn out_of_range(field: &'static str, value: i64, expected: &'static str) -> Self {
        Self {
            kind: ErrorKind::OutOfRange {
                field,
                value,
                expected,
            },
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the input is not syntactically valid JSON.
    #[must_use]
    pub fn is_syntax(&self) -> bool {
        matches!(&self.kind, ErrorKind::Json(e) if e.is_syntax() || e.is_eof())
    }

    /// Returns `true` if the input is valid JSON but does not describe valid settings.
    ///
    /// This covers unknown or missing fields, wrong types and out-of-range numbers.
    #[must_use]
    pub fn is_invalid(&self) -> bool {
        !self.is_syntax()
    }

    /// Returns the name of the field whose value was out of range, if any.
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        match &self.kind {
            ErrorKind::OutOfRange { field, .. } => Some(field),
            ErrorKind::Json(_) => None,
        }
    }

    /// Returns the 1-based line in the input where the error was detected, if known.
    #[must_use]
    pub fn line(&self) -> Option<usize> {
        match &self.kind {
            ErrorKind::Json(e) if e.line() > 0 => Some(e.line()),
            _ => None,
        }
    }

    /// Returns the 1-based column in the input where the error was detected, if known.
    #[must_use]
    pub fn column(&self) -> Option<usize> {
        match &self.kind {
            ErrorKind::Json(e) if e.line() > 0 => Some(e.column()),
            _ => None,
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
            ErrorKind::Json(e) if self.is_syntax() => write!(f, "malformed settings JSON: {e}")?,
            ErrorKind::Json(e) => write!(f, "invalid settings: {e}")?,
            ErrorKind::OutOfRange {
                field,
                value,
                expected,
            } => {
                write!(
                    f,
                    "invalid settings: `{field}` is {value}, expected {expected}"
                )?;
            }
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
            ErrorKind::OutOfRange { .. } => None,
        }
    }
}
