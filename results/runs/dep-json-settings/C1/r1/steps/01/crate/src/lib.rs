//! Settings shared by our services.

use std::error::Error;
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
    /// The object must contain `service_name` (string), `port` (integer in
    /// 1..=65535) and `workers` (integer, at least 1). `tags` (array of
    /// strings) is optional and defaults to empty. Any other field is
    /// rejected.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsError::Json`] if the text is not valid JSON or does
    /// not match the expected shape (unknown, missing, duplicate or
    /// wrongly-typed fields, or numbers that do not fit the field type), and
    /// [`SettingsError::InvalidValue`] if a field is well-typed but outside
    /// its allowed range.
    pub fn from_json(text: &str) -> Result<Self, SettingsError> {
        let wire: WireSettings = serde_json::from_str(text).map_err(SettingsError::Json)?;
        if wire.port == 0 {
            return Err(SettingsError::InvalidValue {
                field: "port",
                message: "must be between 1 and 65535, got 0".to_owned(),
            });
        }
        if wire.workers == 0 {
            return Err(SettingsError::InvalidValue {
                field: "workers",
                message: "must be at least 1, got 0".to_owned(),
            });
        }
        Ok(Self {
            service_name: wire.service_name,
            port: wire.port,
            workers: wire.workers,
            tags: wire.tags,
        })
    }

    /// Serializes the settings as pretty-printed JSON.
    ///
    /// The output is accepted by [`Settings::from_json`] and parses back to a
    /// value equal to `self`, provided `self` holds valid settings (non-zero
    /// `port` and `workers`).
    pub fn to_json(&self) -> String {
        let wire = WireSettingsRef {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        // Serializing strings and integers into a `String` cannot fail.
        serde_json::to_string_pretty(&wire).expect("serializing Settings to JSON cannot fail")
    }
}

/// Error returned by [`Settings::from_json`].
#[derive(Debug)]
#[non_exhaustive]
pub enum SettingsError {
    /// The input was malformed JSON or did not match the expected schema.
    ///
    /// The message includes the line and column of the problem.
    Json(serde_json::Error),
    /// A field had the right type but a value outside its allowed range.
    InvalidValue {
        /// Name of the offending field.
        field: &'static str,
        /// Description of the constraint that was violated.
        message: String,
    },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "invalid settings JSON: {err}"),
            Self::InvalidValue { field, message } => {
                write!(f, "invalid settings: `{field}` {message}")
            }
        }
    }
}

impl Error for SettingsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Json(err) => Some(err),
            Self::InvalidValue { .. } => None,
        }
    }
}

/// On-disk JSON shape used for parsing.
///
/// Kept private so that `Settings` does not expose serde in its public API.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireSettings {
    service_name: String,
    port: u16,
    workers: u32,
    #[serde(default)]
    tags: Vec<String>,
}

/// Borrowed counterpart of [`WireSettings`] used for serialization.
#[derive(Serialize)]
struct WireSettingsRef<'a> {
    service_name: &'a str,
    port: u16,
    workers: u32,
    tags: &'a [String],
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Settings {
        Settings {
            service_name: "billing".to_owned(),
            port: 8080,
            workers: 4,
            tags: vec!["prod".to_owned(), "eu-west".to_owned()],
        }
    }

    /// Asserts that parsing fails and the message contains `needle`.
    fn assert_err_contains(text: &str, needle: &str) {
        let err = Settings::from_json(text).expect_err("expected parsing to fail");
        let message = err.to_string();
        assert!(
            message.contains(needle),
            "error message {message:?} does not contain {needle:?}",
        );
    }

    #[test]
    fn from_json_parses_all_fields() {
        let text = r#"{
            "service_name": "billing",
            "port": 8080,
            "workers": 4,
            "tags": ["prod", "eu-west"]
        }"#;
        assert_eq!(Settings::from_json(text).unwrap(), sample());
    }

    #[test]
    fn from_json_defaults_tags_to_empty() {
        let text = r#"{"service_name": "a", "port": 1, "workers": 1}"#;
        let settings = Settings::from_json(text).unwrap();
        assert!(settings.tags.is_empty());
    }

    #[test]
    fn from_json_accepts_port_bounds() {
        for port in [1, 65535] {
            let text = format!(r#"{{"service_name": "a", "port": {port}, "workers": 1}}"#);
            assert_eq!(Settings::from_json(&text).unwrap().port, port);
        }
    }

    #[test]
    fn from_json_rejects_malformed_json() {
        assert_err_contains(r#"{"service_name": "a", "port": 1"#, "EOF");
        assert_err_contains("not json", "expected");
    }

    #[test]
    fn from_json_rejects_non_object() {
        assert_err_contains("[]", "expected struct");
    }

    #[test]
    fn from_json_rejects_unknown_field() {
        assert_err_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1, "debug": true}"#,
            "unknown field `debug`",
        );
    }

    #[test]
    fn from_json_rejects_missing_required_fields() {
        assert_err_contains(
            r#"{"port": 1, "workers": 1}"#,
            "missing field `service_name`",
        );
        assert_err_contains(
            r#"{"service_name": "a", "workers": 1}"#,
            "missing field `port`",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": 1}"#,
            "missing field `workers`",
        );
    }

    #[test]
    fn from_json_rejects_duplicate_field() {
        assert_err_contains(
            r#"{"service_name": "a", "port": 1, "port": 2, "workers": 1}"#,
            "duplicate field `port`",
        );
    }

    #[test]
    fn from_json_rejects_wrong_types() {
        assert_err_contains(
            r#"{"service_name": 5, "port": 1, "workers": 1}"#,
            "invalid type",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": "80", "workers": 1}"#,
            "invalid type",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": 80.5, "workers": 1}"#,
            "invalid type",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": "x"}"#,
            "invalid type",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": [1]}"#,
            "invalid type",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": null}"#,
            "invalid type",
        );
    }

    #[test]
    fn from_json_rejects_out_of_range_port() {
        assert_err_contains(
            r#"{"service_name": "a", "port": 0, "workers": 1}"#,
            "`port` must be between 1 and 65535",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": 65536, "workers": 1}"#,
            "invalid value",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": -1, "workers": 1}"#,
            "invalid value",
        );
    }

    #[test]
    fn from_json_rejects_out_of_range_workers() {
        assert_err_contains(
            r#"{"service_name": "a", "port": 1, "workers": 0}"#,
            "`workers` must be at least 1",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": 1, "workers": -3}"#,
            "invalid value",
        );
        assert_err_contains(
            r#"{"service_name": "a", "port": 1, "workers": 4294967296}"#,
            "invalid value",
        );
    }

    #[test]
    fn from_json_error_reports_location() {
        let text = "{\n  \"service_name\": \"a\",\n  \"port\": true,\n  \"workers\": 1\n}";
        assert_err_contains(text, "line 3");
    }

    #[test]
    fn json_error_exposes_source() {
        let err = Settings::from_json("{").unwrap_err();
        assert!(matches!(err, SettingsError::Json(_)));
        assert!(err.source().is_some());
    }

    #[test]
    fn invalid_value_error_identifies_field() {
        let err =
            Settings::from_json(r#"{"service_name": "a", "port": 1, "workers": 0}"#).unwrap_err();
        assert!(matches!(
            err,
            SettingsError::InvalidValue {
                field: "workers",
                ..
            }
        ));
    }

    #[test]
    fn to_json_is_pretty_printed() {
        let text = sample().to_json();
        assert!(text.contains('\n'), "expected multi-line output: {text}");
        assert!(
            text.contains("  \"port\": 8080"),
            "unexpected output: {text}"
        );
    }

    #[test]
    fn to_json_round_trips() {
        let original = sample();
        assert_eq!(Settings::from_json(&original.to_json()).unwrap(), original);
    }

    #[test]
    fn to_json_round_trips_empty_tags_and_special_characters() {
        let original = Settings {
            service_name: "quote\" back\\slash \u{e9} \n".to_owned(),
            port: 65535,
            workers: u32::MAX,
            tags: Vec::new(),
        };
        assert_eq!(Settings::from_json(&original.to_json()).unwrap(), original);
    }
}
