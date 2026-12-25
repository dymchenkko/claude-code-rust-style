//! Settings shared by our services.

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

/// Error returned by [`Settings::from_json`].
///
/// The `Display` output is a human-readable description suitable for showing
/// to whoever wrote the settings file. For JSON syntax and type errors it
/// includes the line and column of the problem.
#[derive(Debug)]
#[non_exhaustive]
pub enum SettingsError {
    /// The text was not valid JSON, or did not have the expected shape
    /// (missing field, unknown field, wrong type, number out of the field's
    /// integer range, ...).
    Json(serde_json::Error),
    /// The top-level JSON value was an array rather than an object.
    NotAnObject,
    /// The JSON was well-formed but a field had a value that is not allowed.
    InvalidValue {
        /// Name of the offending field.
        field: &'static str,
        /// What was wrong with it.
        message: String,
    },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::Json(e) => write!(f, "invalid settings JSON: {e}"),
            SettingsError::NotAnObject => {
                write!(
                    f,
                    "invalid settings JSON: expected an object, found an array"
                )
            }
            SettingsError::InvalidValue { field, message } => {
                write!(f, "invalid value for `{field}`: {message}")
            }
        }
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SettingsError::Json(e) => Some(e),
            SettingsError::NotAnObject | SettingsError::InvalidValue { .. } => None,
        }
    }
}

impl From<serde_json::Error> for SettingsError {
    fn from(e: serde_json::Error) -> Self {
        SettingsError::Json(e)
    }
}

/// On-disk representation used for reading. Kept private so that the JSON
/// format is decoupled from the public struct and so that deserialization
/// cannot bypass the range checks in [`Settings::from_json`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields, expecting = "a settings object")]
struct SettingsIn {
    service_name: String,
    port: u16,
    workers: u32,
    #[serde(default)]
    tags: Vec<String>,
}

/// On-disk representation used for writing.
#[derive(Serialize)]
struct SettingsOut<'a> {
    service_name: &'a str,
    port: u16,
    workers: u32,
    tags: &'a [String],
}

impl Settings {
    /// Parses settings from a JSON object.
    ///
    /// Expected fields: `service_name` (string), `port` (integer 1..=65535),
    /// `workers` (integer >= 1) and optionally `tags` (array of strings,
    /// defaults to empty). Unknown fields are rejected.
    pub fn from_json(text: &str) -> Result<Settings, SettingsError> {
        // serde's derived struct deserializer also accepts the positional
        // array form (`["name", 80, 4]`). Only objects are valid settings.
        if text
            .trim_start_matches([' ', '\t', '\n', '\r'])
            .starts_with('[')
        {
            return Err(SettingsError::NotAnObject);
        }
        let raw: SettingsIn = serde_json::from_str(text)?;
        if raw.port == 0 {
            return Err(SettingsError::InvalidValue {
                field: "port",
                message: "must be between 1 and 65535, got 0".to_string(),
            });
        }
        if raw.workers == 0 {
            return Err(SettingsError::InvalidValue {
                field: "workers",
                message: "must be at least 1, got 0".to_string(),
            });
        }
        Ok(Settings {
            service_name: raw.service_name,
            port: raw.port,
            workers: raw.workers,
            tags: raw.tags,
        })
    }

    /// Writes the settings as pretty-printed JSON that [`Settings::from_json`]
    /// reads back to an equal value (provided `port` and `workers` are
    /// non-zero, as `from_json` requires).
    pub fn to_json(&self) -> String {
        let out = SettingsOut {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        serde_json::to_string_pretty(&out)
            .expect("serializing strings and integers to JSON cannot fail")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Settings {
        Settings {
            service_name: "billing".to_string(),
            port: 8080,
            workers: 4,
            tags: vec!["prod".to_string(), "eu-west".to_string()],
        }
    }

    /// Parses `text`, expects an error, and returns its message.
    fn err(text: &str) -> String {
        match Settings::from_json(text) {
            Ok(s) => panic!("expected error for {text:?}, got {s:?}"),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn parses_full_object() {
        let s = Settings::from_json(
            r#"{"service_name":"billing","port":8080,"workers":4,"tags":["prod","eu-west"]}"#,
        )
        .unwrap();
        assert_eq!(s, sample());
    }

    #[test]
    fn tags_default_to_empty() {
        let s = Settings::from_json(r#"{"service_name":"a","port":1,"workers":1}"#).unwrap();
        assert!(s.tags.is_empty());
    }

    #[test]
    fn accepts_boundary_values() {
        let s = Settings::from_json(r#"{"service_name":"a","port":65535,"workers":1}"#).unwrap();
        assert_eq!(s.port, 65535);
        assert_eq!(s.workers, 1);
    }

    #[test]
    fn round_trips() {
        for s in [
            sample(),
            Settings {
                tags: vec![],
                ..sample()
            },
            Settings {
                service_name: "quotes \" and \\ and ünïcødé\n".to_string(),
                port: 65535,
                workers: u32::MAX,
                tags: vec![String::new()],
            },
        ] {
            let json = s.to_json();
            assert_eq!(Settings::from_json(&json).unwrap(), s, "json was:\n{json}");
        }
    }

    #[test]
    fn to_json_is_pretty() {
        let json = sample().to_json();
        assert!(json.contains('\n'));
        assert!(json.contains("\n  \"service_name\": \"billing\""));
    }

    #[test]
    fn rejects_unknown_field() {
        let msg = err(r#"{"service_name":"a","port":1,"workers":1,"colour":"red"}"#);
        assert!(msg.contains("unknown field `colour`"), "{msg}");
    }

    #[test]
    fn rejects_missing_required_fields() {
        for (field, text) in [
            ("service_name", r#"{"port":1,"workers":1}"#),
            ("port", r#"{"service_name":"a","workers":1}"#),
            ("workers", r#"{"service_name":"a","port":1}"#),
        ] {
            let msg = err(text);
            assert!(msg.contains(&format!("missing field `{field}`")), "{msg}");
        }
    }

    #[test]
    fn rejects_wrong_types() {
        for text in [
            r#"{"service_name":5,"port":1,"workers":1}"#,
            r#"{"service_name":"a","port":"80","workers":1}"#,
            r#"{"service_name":"a","port":80.5,"workers":1}"#,
            r#"{"service_name":"a","port":1,"workers":true}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":"prod"}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":[1]}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":null}"#,
            r#"{"service_name":null,"port":1,"workers":1}"#,
            r#""settings""#,
            "42",
            "null",
        ] {
            let msg = err(text);
            assert!(msg.contains("invalid type"), "{text}: {msg}");
        }
    }

    #[test]
    fn rejects_out_of_range_numbers() {
        for (field, text) in [
            ("port", r#"{"service_name":"a","port":0,"workers":1}"#),
            ("port", r#"{"service_name":"a","port":65536,"workers":1}"#),
            ("port", r#"{"service_name":"a","port":-1,"workers":1}"#),
            ("workers", r#"{"service_name":"a","port":1,"workers":0}"#),
            ("workers", r#"{"service_name":"a","port":1,"workers":-3}"#),
            (
                "workers",
                r#"{"service_name":"a","port":1,"workers":4294967296}"#,
            ),
        ] {
            let msg = err(text);
            let names_field = msg.contains(&format!("`{field}`"));
            let names_value = msg.contains("invalid value");
            assert!(names_field || names_value, "{text}: {msg}");
        }
    }

    #[test]
    fn zero_values_report_field_name() {
        let e = Settings::from_json(r#"{"service_name":"a","port":0,"workers":1}"#).unwrap_err();
        assert!(matches!(
            e,
            SettingsError::InvalidValue { field: "port", .. }
        ));
        assert_eq!(
            e.to_string(),
            "invalid value for `port`: must be between 1 and 65535, got 0"
        );

        let e = Settings::from_json(r#"{"service_name":"a","port":1,"workers":0}"#).unwrap_err();
        assert!(matches!(
            e,
            SettingsError::InvalidValue {
                field: "workers",
                ..
            }
        ));
    }

    #[test]
    fn rejects_malformed_json() {
        for text in [
            "",
            "{",
            r#"{"service_name":"a","port":1,"workers":1,}"#,
            r#"{"service_name":"a","port":1,"workers":1} trailing"#,
            "{service_name: \"a\"}",
        ] {
            let e = Settings::from_json(text).unwrap_err();
            assert!(matches!(e, SettingsError::Json(_)), "{text}: {e}");
            assert!(e.to_string().contains("line"), "{text}: {e}");
        }
    }

    #[test]
    fn rejects_top_level_array() {
        for text in [r#"["a", 80, 4, []]"#, r#"  ["a", 80, 4]"#, "[]"] {
            let e = Settings::from_json(text).unwrap_err();
            assert!(matches!(e, SettingsError::NotAnObject), "{text}: {e}");
        }
    }

    #[test]
    fn messages_do_not_leak_internal_names() {
        let msg = err("42");
        assert!(msg.contains("expected a settings object"), "{msg}");
        assert!(!msg.contains("SettingsIn"), "{msg}");
    }

    #[test]
    fn rejects_duplicate_fields() {
        let msg = err(r#"{"service_name":"a","port":1,"port":2,"workers":1}"#);
        assert!(msg.contains("duplicate field `port`"), "{msg}");
    }

    #[test]
    fn error_has_source_for_json_errors() {
        use std::error::Error;
        assert!(Settings::from_json("{").unwrap_err().source().is_some());
    }
}
