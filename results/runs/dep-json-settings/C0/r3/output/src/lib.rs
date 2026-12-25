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
/// The `Display` output is a human-readable description of the problem,
/// including the line and column in the input when they are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsError {
    message: String,
    location: Option<(usize, usize)>,
}

impl SettingsError {
    /// Description of the problem, without location information.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 1-based line in the input where the problem was detected, if known.
    pub fn line(&self) -> Option<usize> {
        self.location.map(|(line, _)| line)
    }

    /// 1-based column in the input where the problem was detected, if known.
    pub fn column(&self) -> Option<usize> {
        self.location.map(|(_, column)| column)
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid settings: {}", self.message)?;
        if let Some((line, column)) = self.location {
            write!(f, " at line {line} column {column}")?;
        }
        Ok(())
    }
}

impl std::error::Error for SettingsError {}

impl From<serde_json::Error> for SettingsError {
    fn from(err: serde_json::Error) -> Self {
        // serde_json's Display appends " at line X column Y"; keep the bare
        // message and record the location separately. Line 0 means unknown.
        let full = err.to_string();
        let location = (err.line() > 0).then(|| (err.line(), err.column()));
        let message = match location {
            Some((line, column)) => full
                .strip_suffix(&format!(" at line {line} column {column}"))
                .map(str::to_owned)
                .unwrap_or(full),
            None => full,
        };
        SettingsError { message, location }
    }
}

/// Wire format for reading. Kept private so serde stays an implementation
/// detail of this crate rather than part of its public API.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsIn {
    service_name: String,
    #[serde(deserialize_with = "deserialize_port")]
    port: u16,
    #[serde(deserialize_with = "deserialize_workers")]
    workers: u32,
    #[serde(default)]
    tags: Vec<String>,
}

/// Reads a JSON integer and checks it lies in `min..=max`, so out-of-range
/// values get a message stating the allowed range rather than a Rust type name.
fn integer_in_range<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
    field: &str,
    min: u64,
    max: u64,
    range: &str,
) -> Result<u64, D::Error> {
    use serde::de::{Error, Unexpected};

    let number = serde_json::Number::deserialize(deserializer)?;
    let expected: &str = &format!("`{field}` to be an integer {range}");
    match (number.as_u64(), number.as_i64()) {
        (Some(n), _) if (min..=max).contains(&n) => Ok(n),
        (Some(n), _) => Err(D::Error::invalid_value(Unexpected::Unsigned(n), &expected)),
        (None, Some(n)) => Err(D::Error::invalid_value(Unexpected::Signed(n), &expected)),
        (None, None) => Err(D::Error::invalid_type(
            Unexpected::Float(number.as_f64().unwrap_or(f64::NAN)),
            &expected,
        )),
    }
}

fn deserialize_port<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u16, D::Error> {
    let n = integer_in_range(deserializer, "port", 1, u16::MAX.into(), "from 1 to 65535")?;
    Ok(u16::try_from(n).expect("range checked"))
}

fn deserialize_workers<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let n = integer_in_range(
        deserializer,
        "workers",
        1,
        u32::MAX.into(),
        "from 1 to 4294967295",
    )?;
    Ok(u32::try_from(n).expect("range checked"))
}

/// Accepts only a JSON object. Serde's derived struct impl would also accept
/// an array of values in field order, which is not a valid settings file.
struct ObjectOnly(SettingsIn);

impl<'de> Deserialize<'de> for ObjectOnly {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor;

        impl<'de> serde::de::Visitor<'de> for ObjectVisitor {
            type Value = ObjectOnly;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<ObjectOnly, A::Error> {
                SettingsIn::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    .map(ObjectOnly)
            }
        }

        deserializer.deserialize_map(ObjectVisitor)
    }
}

/// Wire format for writing.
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
        let ObjectOnly(raw) = serde_json::from_str(text)?;
        Ok(Settings {
            service_name: raw.service_name,
            port: raw.port,
            workers: raw.workers,
            tags: raw.tags,
        })
    }

    /// Writes the settings as pretty-printed JSON readable by
    /// [`Settings::from_json`].
    pub fn to_json(&self) -> String {
        let out = SettingsOut {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        // Serializing strings, integers and a string array to a String
        // cannot fail.
        serde_json::to_string_pretty(&out).expect("settings serialization is infallible")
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

    fn err(text: &str) -> String {
        Settings::from_json(text)
            .expect_err("expected an error")
            .to_string()
    }

    #[test]
    fn parses_all_fields() {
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
                service_name: "weird \"name\" \\ é \n".to_owned(),
                port: 1,
                workers: u32::MAX,
                tags: vec![],
            },
        ] {
            let json = s.to_json();
            assert_eq!(Settings::from_json(&json).unwrap(), s, "json: {json}");
        }
    }

    #[test]
    fn to_json_is_pretty() {
        let json = sample().to_json();
        assert!(json.contains('\n'));
        assert!(json.contains("  \"service_name\": \"billing\""));
        assert!(json.contains("\"tags\": ["));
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
            r#"{"service_name":5,"port":1,"workers":1}"#,
            r#"{"service_name":"a","port":"80","workers":1}"#,
            r#"{"service_name":"a","port":80.5,"workers":1}"#,
            r#"{"service_name":"a","port":1,"workers":true}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":"x"}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":[1]}"#,
            r#"{"service_name":"a","port":1,"workers":1,"tags":null}"#,
            r#"["a",1,1]"#,
            r#"[]"#,
            r#""a""#,
            r#"null"#,
        ] {
            let e = err(text);
            assert!(e.contains("invalid type"), "{text}: {e}");
            assert!(!e.contains("SettingsIn"), "{text}: {e}");
        }
    }

    #[test]
    fn rejects_out_of_range_port() {
        for (port, shown) in [
            ("0", "0"),
            ("65536", "65536"),
            ("-1", "-1"),
            ("1e3", "1000"),
        ] {
            let e = err(&format!(
                r#"{{"service_name":"a","port":{port},"workers":1}}"#
            ));
            assert!(e.contains("`port` to be an integer from 1 to 65535"), "{e}");
            assert!(e.contains(shown), "{e}");
            assert!(e.contains("at line 1"), "{e}");
        }
    }

    #[test]
    fn rejects_out_of_range_workers() {
        for workers in ["0", "-3", "4294967296", "18446744073709551616"] {
            let e = err(&format!(
                r#"{{"service_name":"a","port":1,"workers":{workers}}}"#
            ));
            assert!(
                e.contains("`workers` to be an integer from 1 to 4294967295"),
                "{e}"
            );
        }
    }

    #[test]
    fn rejects_malformed_json_with_location() {
        let e = Settings::from_json("{\n  \"service_name\": \"a\",\n  \"port\": 1,\n").unwrap_err();
        assert_eq!(e.line(), Some(4));
        assert!(e.to_string().contains("at line 4"), "{e}");

        assert!(Settings::from_json("").is_err());
        assert!(Settings::from_json("not json").is_err());
        // Trailing content after the object is also malformed.
        let e = err(r#"{"service_name":"a","port":1,"workers":1} {}"#);
        assert!(e.contains("trailing characters"), "{e}");
    }

    #[test]
    fn rejects_duplicate_fields() {
        let e = err(r#"{"service_name":"a","port":1,"port":2,"workers":1}"#);
        assert!(e.contains("duplicate field `port`"), "{e}");
    }

    #[test]
    fn error_message_has_no_duplicated_location() {
        let e =
            Settings::from_json(r#"{"service_name":"a","port":1,"workers":1,"x":1}"#).unwrap_err();
        assert!(!e.message().contains("at line"), "{}", e.message());
        assert_eq!(e.to_string().matches("at line").count(), 1);
    }
}
