//! Settings shared by our services.

use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

/// Runtime settings for a service.
///
/// Settings can be loaded from and saved to JSON with [`Settings::from_json`]
/// and [`Settings::to_json`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Settings {
    /// Name used in logs and metrics.
    pub service_name: String,
    /// TCP port to listen on. Must be in `1..=65535`.
    pub port: u16,
    /// Number of worker threads. Must be at least 1.
    pub workers: u32,
    /// Free-form labels. Optional in JSON; defaults to empty.
    pub tags: Vec<String>,
}

/// Wire form of [`Settings`], carrying the field-level validation rules.
///
/// This is kept separate from `Settings` because the derived `Deserialize`
/// also accepts a JSON array of field values; `Settings`' own impl restricts
/// the input to JSON objects and then delegates here.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSettings {
    service_name: String,
    #[serde(deserialize_with = "deserialize_port")]
    port: u16,
    #[serde(deserialize_with = "deserialize_workers")]
    workers: u32,
    #[serde(default)]
    tags: Vec<String>,
}

impl From<RawSettings> for Settings {
    fn from(raw: RawSettings) -> Self {
        Self {
            service_name: raw.service_name,
            port: raw.port,
            workers: raw.workers,
            tags: raw.tags,
        }
    }
}

impl<'de> Deserialize<'de> for Settings {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_map(ObjectVisitor)
    }
}

/// Visitor that accepts only a map (JSON object) and parses it as settings.
struct ObjectVisitor;

impl<'de> Visitor<'de> for ObjectVisitor {
    type Value = Settings;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON object of settings")
    }

    fn visit_map<A>(self, map: A) -> Result<Settings, A::Error>
    where
        A: MapAccess<'de>,
    {
        RawSettings::deserialize(MapAccessDeserializer::new(map)).map(Settings::from)
    }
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
    /// Returns an [`Error`] if `text` is not valid JSON, is not an object,
    /// contains unknown fields, is missing a required field, has a field of the
    /// wrong type, or has a number outside its allowed range. The error message
    /// names the problem and, where available, its line and column.
    pub fn from_json(text: &str) -> Result<Self, Error> {
        serde_json::from_str(text).map_err(Error)
    }

    /// Serializes the settings as pretty-printed JSON.
    ///
    /// The output is accepted by [`Settings::from_json`], which returns a value
    /// equal to `self`.
    pub fn to_json(&self) -> String {
        // Serialization only fails for non-string map keys or failing custom
        // `Serialize` impls, neither of which `Settings` has.
        serde_json::to_string_pretty(self).expect("Settings is always serializable to JSON")
    }
}

/// An error encountered while parsing [`Settings`] from JSON.
#[derive(Debug)]
pub struct Error(serde_json::Error);

impl Error {
    /// Returns the 1-based line at which the error was detected, or 0 if
    /// unknown.
    pub fn line(&self) -> usize {
        self.0.line()
    }

    /// Returns the 1-based column at which the error was detected, or 0 if
    /// unknown.
    pub fn column(&self) -> usize {
        self.0.column()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid settings JSON: {}", self.0)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// Deserializes a JSON integer, checking that it lies in `min..=max`.
///
/// Accepts any JSON number so that negative, fractional and oversized values
/// produce a range message naming the field rather than a generic type error.
fn deserialize_in_range<'de, D>(
    deserializer: D,
    field: &str,
    min: u64,
    max: u64,
) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    let number = serde_json::Number::deserialize(deserializer)?;
    match number.as_u64() {
        Some(value) if (min..=max).contains(&value) => Ok(value),
        _ => Err(serde::de::Error::custom(format!(
            "`{field}` must be an integer from {min} to {max}, got {number}"
        ))),
    }
}

fn deserialize_port<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let value = deserialize_in_range(deserializer, "port", 1, u16::MAX.into())?;
    // The range check guarantees the value fits.
    Ok(u16::try_from(value).expect("port was range-checked"))
}

fn deserialize_workers<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = deserialize_in_range(deserializer, "workers", 1, u32::MAX.into())?;
    // The range check guarantees the value fits.
    Ok(u32::try_from(value).expect("workers was range-checked"))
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

    /// Asserts that parsing `text` fails with a message containing `needle`.
    fn assert_error_contains(text: &str, needle: &str) {
        let err = Settings::from_json(text).expect_err("parsing should fail");
        let message = err.to_string();
        assert!(
            message.contains(needle),
            "expected error containing {needle:?}, got {message:?}"
        );
    }

    #[test]
    fn parses_all_fields() {
        let text = r#"{
            "service_name": "billing",
            "port": 8080,
            "workers": 4,
            "tags": ["prod", "eu-west"]
        }"#;
        assert_eq!(Settings::from_json(text).unwrap(), sample());
    }

    #[test]
    fn tags_default_to_empty() {
        let settings =
            Settings::from_json(r#"{"service_name": "a", "port": 1, "workers": 1}"#).unwrap();
        assert!(settings.tags.is_empty());
    }

    #[test]
    fn accepts_boundary_values() {
        let settings =
            Settings::from_json(r#"{"service_name": "a", "port": 65535, "workers": 4294967295}"#)
                .unwrap();
        assert_eq!(settings.port, 65535);
        assert_eq!(settings.workers, u32::MAX);
    }

    #[test]
    fn round_trips_through_json() {
        for settings in [
            sample(),
            Settings {
                service_name: String::new(),
                port: 1,
                workers: 1,
                tags: Vec::new(),
            },
            Settings {
                service_name: "quote \" and unicode \u{e9}".to_string(),
                port: u16::MAX,
                workers: u32::MAX,
                tags: vec!["\n".to_string()],
            },
        ] {
            let text = settings.to_json();
            assert_eq!(Settings::from_json(&text).unwrap(), settings);
        }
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
    fn rejects_unknown_field() {
        assert_error_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1, "debug": true}"#,
            "unknown field `debug`",
        );
    }

    #[test]
    fn rejects_missing_required_fields() {
        assert_error_contains(
            r#"{"port": 1, "workers": 1}"#,
            "missing field `service_name`",
        );
        assert_error_contains(
            r#"{"service_name": "a", "workers": 1}"#,
            "missing field `port`",
        );
        assert_error_contains(
            r#"{"service_name": "a", "port": 1}"#,
            "missing field `workers`",
        );
    }

    #[test]
    fn rejects_wrong_types() {
        assert_error_contains(
            r#"{"service_name": 5, "port": 1, "workers": 1}"#,
            "invalid type: integer `5`, expected a string",
        );
        assert_error_contains(
            r#"{"service_name": "a", "port": "80", "workers": 1}"#,
            "invalid type: string \"80\"",
        );
        assert_error_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": "x"}"#,
            "invalid type: string \"x\", expected a sequence",
        );
        assert_error_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": [1]}"#,
            "invalid type: integer `1`, expected a string",
        );
        assert_error_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": null}"#,
            "invalid type: null",
        );
    }

    #[test]
    fn rejects_out_of_range_port() {
        for port in ["0", "65536", "-1", "80.5", "18446744073709551616"] {
            let text = format!(r#"{{"service_name": "a", "port": {port}, "workers": 1}}"#);
            assert_error_contains(&text, "`port` must be an integer from 1 to 65535");
        }
    }

    #[test]
    fn rejects_out_of_range_workers() {
        for workers in ["0", "4294967296", "-3", "1.5"] {
            let text = format!(r#"{{"service_name": "a", "port": 1, "workers": {workers}}}"#);
            assert_error_contains(&text, "`workers` must be an integer from 1 to 4294967295");
        }
    }

    #[test]
    fn rejects_malformed_json() {
        assert_error_contains(r#"{"service_name": "a", "port": 1,"#, "EOF");
        assert_error_contains("", "EOF");
        assert_error_contains(
            r#"["a", 1, 1]"#,
            "invalid type: sequence, expected a JSON object",
        );
        assert_error_contains("42", "expected a JSON object");
        assert_error_contains(
            r#"{"service_name": "a", "port": 1, "workers": 1} extra"#,
            "trailing characters",
        );
    }

    #[test]
    fn error_reports_location() {
        let err = Settings::from_json(
            "{\n  \"service_name\": \"a\",\n  \"port\": 0,\n  \"workers\": 1\n}",
        )
        .unwrap_err();
        assert_eq!(err.line(), 3);
        assert!(err.column() > 0);
        assert!(err.to_string().contains("line 3"), "got {err}");
    }
}
