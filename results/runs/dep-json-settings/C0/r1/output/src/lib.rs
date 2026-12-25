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
#[derive(Debug)]
#[non_exhaustive]
pub enum SettingsError {
    /// The text is not valid JSON, or does not have the expected shape:
    /// unknown or missing fields, wrong types, or numbers outside the range
    /// of the field's type. The message includes the line and column.
    Json(serde_json::Error),
    /// The JSON is well formed but a value violates a constraint.
    Invalid {
        /// Name of the offending field.
        field: &'static str,
        /// Human-readable description of the problem.
        message: String,
    },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::Json(e) => write!(f, "invalid settings JSON: {e}"),
            SettingsError::Invalid { field, message } => {
                write!(f, "invalid settings: `{field}` {message}")
            }
        }
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SettingsError::Json(e) => Some(e),
            SettingsError::Invalid { .. } => None,
        }
    }
}

impl From<serde_json::Error> for SettingsError {
    fn from(e: serde_json::Error) -> Self {
        SettingsError::Json(e)
    }
}

/// On-disk representation. Kept private so that `Settings` does not expose a
/// `Deserialize` impl that would bypass the range checks in `from_json`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsIn {
    service_name: String,
    port: u16,
    workers: u32,
    #[serde(default)]
    tags: Vec<String>,
}

/// Wrapper that only accepts a JSON object. The derived impl for
/// `SettingsIn` would also accept an array of values in field order.
struct ObjectOnly(SettingsIn);

impl<'de> Deserialize<'de> for ObjectOnly {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = ObjectOnly;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a settings object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<ObjectOnly, A::Error> {
                SettingsIn::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    .map(ObjectOnly)
            }
        }
        deserializer.deserialize_map(V)
    }
}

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
    /// Expected fields: `service_name` (string), `port` (integer 1–65535),
    /// `workers` (integer ≥ 1) and optionally `tags` (array of strings,
    /// defaults to empty). Unknown fields are rejected.
    pub fn from_json(text: &str) -> Result<Settings, SettingsError> {
        let ObjectOnly(raw) = serde_json::from_str(text)?;
        if raw.port == 0 {
            return Err(SettingsError::Invalid {
                field: "port",
                message: "must be between 1 and 65535, got 0".to_string(),
            });
        }
        if raw.workers == 0 {
            return Err(SettingsError::Invalid {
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

    /// Writes the settings as pretty-printed JSON readable by [`Settings::from_json`].
    pub fn to_json(&self) -> String {
        let out = SettingsOut {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        // Serializing strings and integers into a String cannot fail.
        serde_json::to_string_pretty(&out).expect("settings serialization cannot fail")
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

    fn err(text: &str) -> String {
        Settings::from_json(text)
            .expect_err("expected an error")
            .to_string()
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
    fn accepts_port_bounds() {
        for port in [1u16, 65535] {
            let s = Settings::from_json(&format!(
                r#"{{"service_name":"a","port":{port},"workers":1}}"#
            ))
            .unwrap();
            assert_eq!(s.port, port);
        }
    }

    #[test]
    fn round_trips() {
        for s in [
            sample(),
            Settings {
                service_name: "quotes \" and \\ and ünïcode\n".to_string(),
                port: 65535,
                workers: u32::MAX,
                tags: vec![],
            },
        ] {
            let json = s.to_json();
            assert_eq!(Settings::from_json(&json).unwrap(), s);
        }
    }

    #[test]
    fn to_json_is_pretty() {
        let json = sample().to_json();
        assert!(json.contains('\n'));
        assert!(json.contains("  \"service_name\": \"billing\""));
    }

    #[test]
    fn rejects_unknown_field() {
        let e = err(r#"{"service_name":"a","port":1,"workers":1,"extra":true}"#);
        assert!(e.contains("unknown field `extra`"), "{e}");
    }

    #[test]
    fn rejects_missing_fields() {
        for (text, field) in [
            (r#"{"port":1,"workers":1}"#, "service_name"),
            (r#"{"service_name":"a","workers":1}"#, "port"),
            (r#"{"service_name":"a","port":1}"#, "workers"),
        ] {
            let e = err(text);
            assert!(e.contains(&format!("missing field `{field}`")), "{e}");
        }
    }

    #[test]
    fn rejects_wrong_types() {
        for text in [
            r#"{"service_name":1,"port":1,"workers":1}"#,
            r#"{"service_name":"a","port":"80","workers":1}"#,
            r#"{"service_name":"a","port":80.5,"workers":1}"#,
            r#"{"service_name":"a","port":1,"workers":true}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":"x"}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":[1]}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":null}"#,
            r#"["a",1,1]"#,
        ] {
            let e = Settings::from_json(text).expect_err(text);
            assert!(matches!(e, SettingsError::Json(_)), "{text}: {e}");
            assert!(e.to_string().contains("invalid type"), "{text}: {e}");
        }
    }

    #[test]
    fn rejects_out_of_range_port() {
        assert!(err(r#"{"service_name":"a","port":0,"workers":1}"#).contains("`port`"));
        for text in [
            r#"{"service_name":"a","port":65536,"workers":1}"#,
            r#"{"service_name":"a","port":-1,"workers":1}"#,
        ] {
            let e = err(text);
            assert!(e.contains("invalid value"), "{e}");
        }
    }

    #[test]
    fn rejects_out_of_range_workers() {
        let e = Settings::from_json(r#"{"service_name":"a","port":1,"workers":0}"#).unwrap_err();
        assert!(matches!(
            e,
            SettingsError::Invalid {
                field: "workers",
                ..
            }
        ));
        assert!(e.to_string().contains("at least 1"), "{e}");
        assert!(err(r#"{"service_name":"a","port":1,"workers":-3}"#).contains("invalid value"));
        assert!(
            err(r#"{"service_name":"a","port":1,"workers":4294967296}"#).contains("invalid value")
        );
    }

    #[test]
    fn rejects_malformed_json() {
        for text in ["", "{", r#"{"service_name":"a",}"#, "not json"] {
            let e = Settings::from_json(text).expect_err(text);
            assert!(matches!(e, SettingsError::Json(_)), "{text}: {e}");
            assert!(e.to_string().contains("line"), "{text}: {e}");
        }
    }

    #[test]
    fn rejects_trailing_data_and_duplicates() {
        assert!(Settings::from_json(r#"{"service_name":"a","port":1,"workers":1} {}"#).is_err());
        let e = err(r#"{"service_name":"a","port":1,"port":2,"workers":1}"#);
        assert!(e.contains("duplicate field `port`"), "{e}");
    }
}
