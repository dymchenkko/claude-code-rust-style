//! Settings shared by our services.

use std::error::Error;
use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

/// Runtime settings for a service.
///
/// Settings can be loaded from JSON with [`Settings::from_json`] and written
/// back with [`Settings::to_json`]. Deserializing through `serde` applies the
/// same validation as `from_json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
    /// `1..=65535`) and `workers` (integer, at least 1). `tags` (array of
    /// strings) is optional and defaults to empty.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseError`] if `text` is not valid JSON, is not an object,
    /// contains unknown or duplicate fields, lacks a required field, has a
    /// field of the wrong type, or has a number out of range. The error
    /// message names the problem and, where available, its line and column.
    pub fn from_json(text: &str) -> Result<Self, ParseError> {
        serde_json::from_str(text).map_err(|source| ParseError { source })
    }

    /// Serializes the settings as pretty-printed JSON.
    ///
    /// The output is always accepted by [`Settings::from_json`] if the
    /// settings are valid (`port` and `workers` non-zero), and parses back to
    /// an equal value.
    pub fn to_json(&self) -> String {
        // Serializing a struct of strings and integers into a `String` cannot
        // fail: there are no maps with non-string keys and no I/O.
        serde_json::to_string_pretty(self).expect("Settings is always serializable to JSON")
    }
}

/// An error returned by [`Settings::from_json`].
#[derive(Debug)]
pub struct ParseError {
    source: serde_json::Error,
}

impl ParseError {
    /// Returns the 1-based line where the error was detected, or 0 if unknown.
    pub fn line(&self) -> usize {
        self.source.line()
    }

    /// Returns the 1-based column where the error was detected, or 0 if
    /// unknown.
    pub fn column(&self) -> usize {
        self.source.column()
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid settings JSON: {}", self.source)
    }
}

impl Error for ParseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

impl<'de> Deserialize<'de> for Settings {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Only accept maps. A derived struct deserializer would also accept a
        // positional sequence such as `["name", 80, 4]`, which is not a JSON
        // object.
        deserializer.deserialize_map(SettingsVisitor)
    }
}

struct SettingsVisitor;

impl<'de> Visitor<'de> for SettingsVisitor {
    type Value = Settings;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON object with settings fields")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        let repr = SettingsRepr::deserialize(MapAccessDeserializer::new(map))?;
        Settings::try_from(repr).map_err(de::Error::custom)
    }
}

/// The wire format of [`Settings`], before range validation.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsRepr {
    service_name: String,
    port: u16,
    workers: u32,
    #[serde(default)]
    tags: Vec<String>,
}

impl TryFrom<SettingsRepr> for Settings {
    type Error = String;

    fn try_from(repr: SettingsRepr) -> Result<Self, Self::Error> {
        if repr.port == 0 {
            return Err("field `port` must be between 1 and 65535, got 0".to_owned());
        }
        if repr.workers == 0 {
            return Err("field `workers` must be at least 1, got 0".to_owned());
        }
        Ok(Self {
            service_name: repr.service_name,
            port: repr.port,
            workers: repr.workers,
            tags: repr.tags,
        })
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
            tags: vec!["prod".to_owned(), "eu-west".to_owned()],
        }
    }

    /// Asserts that `text` fails to parse with a message containing `needle`.
    fn assert_parse_error(text: &str, needle: &str) {
        let err = Settings::from_json(text).expect_err("parse should fail");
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
        let text = r#"{"service_name": "billing", "port": 8080, "workers": 4}"#;

        let settings = Settings::from_json(text).unwrap();

        assert!(settings.tags.is_empty());
    }

    #[test]
    fn from_json_accepts_boundary_values() {
        let text = r#"{"service_name": "", "port": 65535, "workers": 1, "tags": []}"#;
        let settings = Settings::from_json(text).unwrap();
        assert_eq!(settings.port, 65535);
        assert_eq!(settings.workers, 1);

        let text = r#"{"service_name": "x", "port": 1, "workers": 4294967295}"#;
        let settings = Settings::from_json(text).unwrap();
        assert_eq!(settings.port, 1);
        assert_eq!(settings.workers, u32::MAX);
    }

    #[test]
    fn from_json_rejects_unknown_field() {
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": 1, "debug": true}"#,
            "unknown field `debug`",
        );
    }

    #[test]
    fn from_json_rejects_duplicate_field() {
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "port": 2, "workers": 1}"#,
            "duplicate field `port`",
        );
    }

    #[test]
    fn from_json_rejects_missing_required_fields() {
        assert_parse_error(
            r#"{"port": 1, "workers": 1}"#,
            "missing field `service_name`",
        );
        assert_parse_error(
            r#"{"service_name": "a", "workers": 1}"#,
            "missing field `port`",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 1}"#,
            "missing field `workers`",
        );
    }

    #[test]
    fn from_json_rejects_wrong_types() {
        assert_parse_error(
            r#"{"service_name": 7, "port": 1, "workers": 1}"#,
            "invalid type: integer `7`, expected a string",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": "80", "workers": 1}"#,
            "invalid type: string \"80\"",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 80.5, "workers": 1}"#,
            "invalid type: floating point `80.5`",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": true}"#,
            "invalid type: boolean `true`",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": "prod"}"#,
            "invalid type: string \"prod\", expected a sequence",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": [1]}"#,
            "invalid type: integer `1`, expected a string",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": null}"#,
            "invalid type: null, expected a sequence",
        );
    }

    #[test]
    fn from_json_rejects_non_object() {
        assert_parse_error(
            r#"["a", 80, 4, []]"#,
            "invalid type: sequence, expected a JSON object",
        );
        assert_parse_error("null", "invalid type: null, expected a JSON object");
        assert_parse_error("8080", "invalid type: integer `8080`");
    }

    #[test]
    fn from_json_rejects_port_out_of_range() {
        assert_parse_error(
            r#"{"service_name": "a", "port": 0, "workers": 1}"#,
            "field `port` must be between 1 and 65535, got 0",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 65536, "workers": 1}"#,
            "invalid value: integer `65536`",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": -1, "workers": 1}"#,
            "invalid value: integer `-1`",
        );
    }

    #[test]
    fn from_json_rejects_workers_out_of_range() {
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": 0}"#,
            "field `workers` must be at least 1, got 0",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": -3}"#,
            "invalid value: integer `-3`",
        );
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": 4294967296}"#,
            "invalid value: integer `4294967296`",
        );
    }

    #[test]
    fn from_json_rejects_malformed_json() {
        assert_parse_error("", "EOF while parsing");
        assert_parse_error(r#"{"service_name": "a","#, "EOF while parsing");
        assert_parse_error(
            r#"{"service_name": "a", "port": 1, "workers": 1} extra"#,
            "trailing characters",
        );
    }

    #[test]
    fn parse_error_reports_position() {
        let text = "{\n  \"service_name\": \"a\",\n  \"port\": \"x\",\n  \"workers\": 1\n}";

        let err = Settings::from_json(text).unwrap_err();

        assert_eq!(err.line(), 3);
        assert!(err.to_string().starts_with("invalid settings JSON: "));
        assert!(err.to_string().contains("line 3"));
        assert!(err.source().is_some());
    }

    #[test]
    fn to_json_is_pretty_printed() {
        let expected = r#"{
  "service_name": "billing",
  "port": 8080,
  "workers": 4,
  "tags": [
    "prod",
    "eu-west"
  ]
}"#;

        assert_eq!(sample().to_json(), expected);
    }

    #[test]
    fn to_json_round_trips() {
        let cases = [
            sample(),
            Settings {
                service_name: "quote \" backslash \\ unicode é \u{1F600}".to_owned(),
                port: 65535,
                workers: u32::MAX,
                tags: Vec::new(),
            },
            Settings {
                service_name: String::new(),
                port: 1,
                workers: 1,
                tags: vec![String::new(), "\n\t".to_owned()],
            },
        ];

        for settings in cases {
            let text = settings.to_json();
            assert_eq!(Settings::from_json(&text).unwrap(), settings, "{text}");
        }
    }
}
