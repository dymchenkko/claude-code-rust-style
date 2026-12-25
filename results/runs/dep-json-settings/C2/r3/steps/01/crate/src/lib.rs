//! Settings shared by our services.
//!
//! [`Settings`] can be loaded from and written back to JSON with
//! [`Settings::from_json`] and [`Settings::to_json`].
//!
//! ```
//! use svcsettings::Settings;
//!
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
//! # Ok::<(), svcsettings::SettingsError>(())
//! ```

use std::backtrace::Backtrace;
use std::fmt;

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
    /// The object must contain exactly these fields:
    ///
    /// | Field          | Type             | Constraint                    |
    /// |----------------|------------------|-------------------------------|
    /// | `service_name` | string           | required                      |
    /// | `port`         | integer          | required, `1..=65535`         |
    /// | `workers`      | integer          | required, at least `1`        |
    /// | `tags`         | array of strings | optional, defaults to empty   |
    ///
    /// # Errors
    ///
    /// Returns a [`SettingsError`] if `text` is not well-formed JSON, is not
    /// an object, has a missing, unknown, duplicate or wrongly typed field, or
    /// if `port` or `workers` is out of range. The error message names the
    /// offending field and, for parse errors, the line and column.
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let err = Settings::from_json(r#"{"service_name": "a", "port": 0, "workers": 1}"#)
    ///     .unwrap_err();
    /// assert!(err.is_invalid_value());
    /// assert!(err.to_string().contains("port"));
    /// ```
    pub fn from_json(text: &str) -> Result<Self, SettingsError> {
        let raw: RawSettings = serde_json::from_str(text).map_err(SettingsError::parse)?;

        let port = u16::try_from(raw.port)
            .ok()
            .filter(|&p| p != 0)
            .ok_or_else(|| {
                SettingsError::invalid_value(
                    "port",
                    format!("must be between 1 and 65535, got {}", raw.port),
                )
            })?;

        let workers = u32::try_from(raw.workers)
            .ok()
            .filter(|&w| w != 0)
            .ok_or_else(|| {
                SettingsError::invalid_value(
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

    /// Writes these settings as pretty-printed JSON.
    ///
    /// All fields, including an empty `tags` array, are written. For settings
    /// that satisfy the constraints documented on [`Settings::from_json`]
    /// (`port` and `workers` non-zero), passing the result to
    /// [`Settings::from_json`] yields a value equal to `self`.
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
    #[must_use]
    #[allow(
        clippy::missing_panics_doc,
        reason = "serializing this struct to a String cannot fail"
    )]
    pub fn to_json(&self) -> String {
        let out = RawSettingsRef {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        // Serializing strings, integers and a string array into a `String`
        // cannot fail: there is no I/O and no map with non-string keys.
        serde_json::to_string_pretty(&out).expect("serializing Settings to JSON is infallible")
    }
}

/// Wire format for parsing. Kept private so serde is not part of the public API.
///
/// Numbers are read as `u64` so that range errors can be reported with a
/// message specific to the field rather than serde's generic one.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSettings {
    service_name: String,
    port: u64,
    workers: u64,
    #[serde(default)]
    tags: Vec<String>,
}

/// Wire format for writing; borrows to avoid cloning.
#[derive(Serialize)]
struct RawSettingsRef<'a> {
    service_name: &'a str,
    port: u16,
    workers: u32,
    tags: &'a [String],
}

/// Error returned when [`Settings`] cannot be loaded from JSON.
///
/// Use [`is_parse`](Self::is_parse) and
/// [`is_invalid_value`](Self::is_invalid_value) to distinguish the cause; the
/// [`Display`](fmt::Display) output is intended for humans.
#[derive(Debug)]
pub struct SettingsError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    /// Malformed JSON, or JSON that does not have the expected shape
    /// (missing, unknown, duplicate or wrongly typed fields).
    Parse(serde_json::Error),
    /// Well-formed JSON with a field value outside its allowed range.
    InvalidValue { field: &'static str, reason: String },
}

impl SettingsError {
    fn parse(source: serde_json::Error) -> Self {
        Self {
            kind: ErrorKind::Parse(source),
            backtrace: Backtrace::capture(),
        }
    }

    fn invalid_value(field: &'static str, reason: String) -> Self {
        Self {
            kind: ErrorKind::InvalidValue { field, reason },
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the input was not well-formed JSON or did not have
    /// the expected structure (missing, unknown, duplicate or wrongly typed
    /// fields).
    #[must_use]
    pub fn is_parse(&self) -> bool {
        matches!(self.kind, ErrorKind::Parse(_))
    }

    /// Returns `true` if a field had the right type but a value outside its
    /// allowed range.
    #[must_use]
    pub fn is_invalid_value(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidValue { .. })
    }

    /// Returns the name of the offending field for
    /// [`is_invalid_value`](Self::is_invalid_value) errors.
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        match &self.kind {
            ErrorKind::InvalidValue { field, .. } => Some(field),
            ErrorKind::Parse(_) => None,
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Parse(e) => write!(f, "invalid settings JSON: {e}"),
            ErrorKind::InvalidValue { field, reason } => {
                write!(f, "invalid settings: `{field}` {reason}")
            }
        }
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ErrorKind::Parse(e) => Some(e),
            ErrorKind::InvalidValue { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Settings {
        Settings {
            service_name: "billing".to_owned(),
            port: 8080,
            workers: 4,
            tags: vec!["eu".to_owned(), "prod".to_owned()],
        }
    }

    fn parse_err(text: &str) -> SettingsError {
        Settings::from_json(text).expect_err("expected an error")
    }

    #[test]
    fn parses_all_fields() {
        let s = Settings::from_json(
            r#"{"service_name": "billing", "port": 8080, "workers": 4, "tags": ["eu", "prod"]}"#,
        )
        .unwrap();
        assert_eq!(s, sample());
    }

    #[test]
    fn tags_default_to_empty() {
        let s = Settings::from_json(r#"{"service_name": "a", "port": 1, "workers": 1}"#).unwrap();
        assert!(s.tags.is_empty());
    }

    #[test]
    fn accepts_range_boundaries() {
        let s =
            Settings::from_json(r#"{"service_name": "a", "port": 65535, "workers": 4294967295}"#)
                .unwrap();
        assert_eq!(s.port, 65535);
        assert_eq!(s.workers, u32::MAX);
    }

    #[test]
    fn round_trips() {
        for s in [
            sample(),
            Settings {
                service_name: String::new(),
                port: 1,
                workers: 1,
                tags: vec![],
            },
            Settings {
                service_name: "quotes \" and \\ and ünïcødé\n".to_owned(),
                port: u16::MAX,
                workers: u32::MAX,
                tags: vec![String::new(), "tab\t".to_owned()],
            },
        ] {
            let text = s.to_json();
            assert_eq!(
                Settings::from_json(&text).unwrap(),
                s,
                "round trip of {text}"
            );
        }
    }

    #[test]
    fn to_json_is_pretty() {
        let text = sample().to_json();
        assert!(text.contains('\n'));
        assert!(text.contains("  \"service_name\": \"billing\""));
    }

    #[test]
    fn rejects_malformed_json() {
        let e = parse_err(r#"{"service_name": "a", "port": 1,"#);
        assert!(e.is_parse());
        assert!(e.to_string().contains("line 1"), "{e}");
        assert!(std::error::Error::source(&e).is_some());
    }

    #[test]
    fn rejects_non_object() {
        for text in ["[]", "42", "null", "\"x\"", ""] {
            assert!(parse_err(text).is_parse(), "{text}");
        }
    }

    #[test]
    fn rejects_unknown_field() {
        let e = parse_err(r#"{"service_name": "a", "port": 1, "workers": 1, "verbose": true}"#);
        assert!(e.is_parse());
        assert!(e.to_string().contains("unknown field `verbose`"), "{e}");
    }

    #[test]
    fn rejects_duplicate_field() {
        let e = parse_err(r#"{"service_name": "a", "port": 1, "port": 2, "workers": 1}"#);
        assert!(e.is_parse());
        assert!(e.to_string().contains("duplicate field `port`"), "{e}");
    }

    #[test]
    fn rejects_missing_required_fields() {
        for (text, field) in [
            (r#"{"port": 1, "workers": 1}"#, "service_name"),
            (r#"{"service_name": "a", "workers": 1}"#, "port"),
            (r#"{"service_name": "a", "port": 1}"#, "workers"),
        ] {
            let e = parse_err(text);
            assert!(e.is_parse());
            assert!(
                e.to_string().contains(&format!("missing field `{field}`")),
                "{e}"
            );
        }
    }

    #[test]
    fn rejects_wrong_types() {
        for text in [
            r#"{"service_name": 1, "port": 1, "workers": 1}"#,
            r#"{"service_name": "a", "port": "80", "workers": 1}"#,
            r#"{"service_name": "a", "port": 80.0, "workers": 1}"#,
            r#"{"service_name": "a", "port": 80.5, "workers": 1}"#,
            r#"{"service_name": "a", "port": 1, "workers": true}"#,
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": "eu"}"#,
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": [1]}"#,
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": null}"#,
            r#"{"service_name": null, "port": 1, "workers": 1}"#,
        ] {
            let e = parse_err(text);
            assert!(e.is_parse(), "{text}");
            assert!(e.to_string().contains("invalid type"), "{e}");
        }
    }

    #[test]
    fn rejects_negative_numbers() {
        for text in [
            r#"{"service_name": "a", "port": -1, "workers": 1}"#,
            r#"{"service_name": "a", "port": 1, "workers": -1}"#,
        ] {
            assert!(parse_err(text).is_parse(), "{text}");
        }
    }

    #[test]
    fn rejects_out_of_range_port() {
        for port in ["0", "65536", "18446744073709551615"] {
            let e = parse_err(&format!(
                r#"{{"service_name": "a", "port": {port}, "workers": 1}}"#
            ));
            assert!(e.is_invalid_value());
            assert_eq!(e.field(), Some("port"));
            assert!(e.to_string().contains("between 1 and 65535"), "{e}");
            assert!(e.to_string().contains(port), "{e}");
        }
    }

    #[test]
    fn rejects_out_of_range_workers() {
        for workers in ["0", "4294967296"] {
            let e = parse_err(&format!(
                r#"{{"service_name": "a", "port": 1, "workers": {workers}}}"#
            ));
            assert!(e.is_invalid_value());
            assert_eq!(e.field(), Some("workers"));
            assert!(e.to_string().contains(workers), "{e}");
        }
    }

    #[test]
    fn number_too_large_for_u64_is_an_error() {
        let e = parse_err(r#"{"service_name": "a", "port": 99999999999999999999, "workers": 1}"#);
        assert!(e.is_parse());
    }

    #[test]
    fn error_is_send_sync_static() {
        fn assert_traits<T: Send + Sync + 'static + std::error::Error>() {}
        assert_traits::<SettingsError>();
    }
}
