//! Settings shared by our services.
//!
//! Settings can be loaded from and saved to JSON:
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
//! # Ok::<(), svcsettings::SettingsError>(())
//! ```

mod error;

pub use error::SettingsError;

use error::ErrorKind;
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
    /// Parses settings from a JSON document.
    ///
    /// The document must be a single JSON object with exactly these fields:
    ///
    /// | field          | type             | constraint          |
    /// |----------------|------------------|---------------------|
    /// | `service_name` | string           | required            |
    /// | `port`         | integer          | required, 1–65535   |
    /// | `workers`      | integer          | required, ≥ 1       |
    /// | `tags`         | array of strings | optional, default `[]` |
    ///
    /// # Errors
    ///
    /// Returns a [`SettingsError`] if the text is not valid JSON, if the
    /// object has unknown, duplicate or missing fields, if a value has the
    /// wrong type, or if `port` or `workers` is out of range. The error's
    /// message describes the problem and, where possible, its location.
    pub fn from_json(text: &str) -> Result<Self, SettingsError> {
        let ObjectOnly(wire) =
            serde_json::from_str(text).map_err(SettingsError::from_json_error)?;
        Ok(Self {
            service_name: wire.service_name,
            port: check_range("port", wire.port, 1, u16::MAX)?,
            workers: check_range("workers", wire.workers, 1, u32::MAX)?,
            tags: wire.tags,
        })
    }

    /// Serializes the settings as pretty-printed JSON.
    ///
    /// The output is always accepted by [`Settings::from_json`] and parses
    /// back to a value equal to `self`, provided the fields satisfy the
    /// documented constraints (in particular `port` and `workers` are
    /// non-zero).
    ///
    /// # Panics
    ///
    /// Never panics in practice: every field is a string or integer, which
    /// `serde_json` always serializes successfully.
    #[must_use]
    pub fn to_json(&self) -> String {
        let wire = WireOut {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        // Serializing strings and integers into a `String` cannot fail.
        serde_json::to_string_pretty(&wire).expect("serializing settings to JSON is infallible")
    }
}

/// On-disk representation used for parsing.
///
/// Every field uses a custom deserializer whose "expected ..." text names the
/// field, so type errors tell the user which field is wrong. Numbers are read
/// as `i128` so that any JSON integer, including negative or very large ones,
/// produces a range error naming the field rather than a generic type error.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireIn {
    #[serde(deserialize_with = "de::service_name")]
    service_name: String,
    #[serde(deserialize_with = "de::port")]
    port: i128,
    #[serde(deserialize_with = "de::workers")]
    workers: i128,
    #[serde(default, deserialize_with = "de::tags")]
    tags: Vec<String>,
}

/// Field deserializers that produce messages naming the field.
mod de {
    use serde::Deserializer;
    use serde::de::{DeserializeSeed, Error, SeqAccess, Visitor};
    use std::fmt;

    pub(super) fn service_name<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        d.deserialize_string(Str("a string for `service_name`"))
    }

    pub(super) fn port<'de, D: Deserializer<'de>>(d: D) -> Result<i128, D::Error> {
        d.deserialize_i64(Int("an integer for `port`"))
    }

    pub(super) fn workers<'de, D: Deserializer<'de>>(d: D) -> Result<i128, D::Error> {
        d.deserialize_i64(Int("an integer for `workers`"))
    }

    pub(super) fn tags<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
        d.deserialize_seq(Tags)
    }

    /// Accepts a string; the payload is the "expected ..." description.
    struct Str(&'static str);

    impl Visitor<'_> for Str {
        type Value = String;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(self.0)
        }

        fn visit_str<E: Error>(self, v: &str) -> Result<String, E> {
            Ok(v.to_owned())
        }

        fn visit_string<E: Error>(self, v: String) -> Result<String, E> {
            Ok(v)
        }
    }

    impl<'de> DeserializeSeed<'de> for Str {
        type Value = String;

        fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<String, D::Error> {
            d.deserialize_string(self)
        }
    }

    /// Accepts any JSON integer (but not floats); the payload is the
    /// "expected ..." description.
    struct Int(&'static str);

    impl Visitor<'_> for Int {
        type Value = i128;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(self.0)
        }

        fn visit_i64<E: Error>(self, v: i64) -> Result<i128, E> {
            Ok(v.into())
        }

        fn visit_u64<E: Error>(self, v: u64) -> Result<i128, E> {
            Ok(v.into())
        }
    }

    struct Tags;

    impl<'de> Visitor<'de> for Tags {
        type Value = Vec<String>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an array of strings for `tags`")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<String>, A::Error> {
            let mut tags = Vec::with_capacity(seq.size_hint().unwrap_or(0));
            while let Some(tag) = seq.next_element_seed(Str("a string for each entry of `tags`"))? {
                tags.push(tag);
            }
            Ok(tags)
        }
    }
}

/// Wrapper that only accepts a JSON object.
///
/// The derived `Deserialize` for structs also accepts a JSON array of the
/// field values in order (e.g. `["a", 80, 4]`); the settings format is
/// defined as an object only, so arrays are rejected here.
struct ObjectOnly(WireIn);

impl<'de> Deserialize<'de> for ObjectOnly {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor;

        impl<'de> serde::de::Visitor<'de> for ObjectVisitor {
            type Value = ObjectOnly;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<ObjectOnly, A::Error> {
                WireIn::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    .map(ObjectOnly)
            }
        }

        deserializer.deserialize_map(ObjectVisitor)
    }
}

/// On-disk representation used for writing; borrows from [`Settings`].
#[derive(Serialize)]
struct WireOut<'a> {
    service_name: &'a str,
    port: u16,
    workers: u32,
    tags: &'a [String],
}

fn check_range<T>(field: &'static str, value: i128, min: T, max: T) -> Result<T, SettingsError>
where
    T: TryFrom<i128> + Into<i128> + Copy,
{
    let (min, max) = (min.into(), max.into());
    if (min..=max).contains(&value)
        && let Ok(v) = T::try_from(value)
    {
        return Ok(v);
    }
    Err(SettingsError::new(ErrorKind::OutOfRange {
        field,
        value,
        min,
        max,
    }))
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

    #[track_caller]
    fn parse_err(text: &str) -> SettingsError {
        match Settings::from_json(text) {
            Ok(s) => panic!("expected error for {text:?}, got {s:?}"),
            Err(e) => e,
        }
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
        let s = Settings::from_json(r#"{"service_name":"a","port":65535,"workers":4294967295}"#)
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
                service_name: "quote\" back\\slash \u{1F600}\n".to_owned(),
                port: u16::MAX,
                workers: u32::MAX,
                tags: vec![String::new(), "\t".to_owned()],
            },
        ] {
            let text = s.to_json();
            assert_eq!(Settings::from_json(&text).unwrap(), s, "{text}");
        }
    }

    #[test]
    fn to_json_is_pretty() {
        let text = sample().to_json();
        assert!(text.contains('\n'));
        assert!(text.contains("  \"service_name\": \"billing\""));
    }

    #[test]
    fn rejects_unknown_field() {
        let e = parse_err(r#"{"service_name":"a","port":1,"workers":1,"colour":"red"}"#);
        assert!(e.is_schema());
        assert!(e.to_string().contains("unknown field `colour`"), "{e}");
    }

    #[test]
    fn rejects_missing_required_fields() {
        for (text, field) in [
            (r#"{"port":1,"workers":1}"#, "service_name"),
            (r#"{"service_name":"a","workers":1}"#, "port"),
            (r#"{"service_name":"a","port":1}"#, "workers"),
        ] {
            let e = parse_err(text);
            assert!(e.is_schema());
            assert!(
                e.to_string().contains(&format!("missing field `{field}`")),
                "{e}"
            );
        }
    }

    #[test]
    fn rejects_duplicate_field() {
        let e = parse_err(r#"{"service_name":"a","port":1,"port":2,"workers":1}"#);
        assert!(e.is_schema());
        assert!(e.to_string().contains("duplicate field `port`"), "{e}");
    }

    #[test]
    fn rejects_wrong_types_naming_the_field() {
        for (text, expected) in [
            (
                r#"{"service_name":1,"port":1,"workers":1}"#,
                "invalid type: integer `1`, expected a string for `service_name`",
            ),
            (
                r#"{"service_name":null,"port":1,"workers":1}"#,
                "expected a string for `service_name`",
            ),
            (
                r#"{"service_name":"a","port":"80","workers":1}"#,
                "invalid type: string \"80\", expected an integer for `port`",
            ),
            (
                r#"{"service_name":"a","port":80.5,"workers":1}"#,
                "expected an integer for `port`",
            ),
            (
                r#"{"service_name":"a","port":80.0,"workers":1}"#,
                "expected an integer for `port`",
            ),
            (
                r#"{"service_name":"a","port":99999999999999999999,"workers":1}"#,
                "expected an integer for `port`",
            ),
            (
                r#"{"service_name":"a","port":1,"workers":true}"#,
                "expected an integer for `workers`",
            ),
            (
                r#"{"service_name":"a","port":1,"workers":1,"tags":"x"}"#,
                "expected an array of strings for `tags`",
            ),
            (
                r#"{"service_name":"a","port":1,"workers":1,"tags":null}"#,
                "expected an array of strings for `tags`",
            ),
            (
                r#"{"service_name":"a","port":1,"workers":1,"tags":["ok",1]}"#,
                "expected a string for each entry of `tags`",
            ),
            (
                r#"["a",1,1]"#,
                "invalid type: sequence, expected a JSON object",
            ),
            (r#""settings""#, "expected a JSON object"),
            ("null", "expected a JSON object"),
        ] {
            let e = parse_err(text);
            assert!(e.is_schema(), "{text}: {e}");
            assert!(e.to_string().contains(expected), "{text}: {e}");
            assert_eq!(e.line(), Some(1), "{text}: {e}");
        }
    }

    #[test]
    fn rejects_out_of_range_port() {
        for (port, value) in [("0", 0), ("65536", 65536), ("-1", -1)] {
            let text = format!(r#"{{"service_name":"a","port":{port},"workers":1}}"#);
            let e = parse_err(&text);
            assert!(e.is_out_of_range(), "{e}");
            assert_eq!(e.field(), Some("port"));
            assert_eq!(
                e.to_string(),
                format!("invalid settings: `port` must be between 1 and 65535, got {value}")
            );
        }
    }

    #[test]
    fn rejects_out_of_range_workers() {
        for workers in [
            "0",
            "-3",
            "4294967296",
            "18446744073709551615",
            "-9223372036854775808",
        ] {
            let text = format!(r#"{{"service_name":"a","port":1,"workers":{workers}}}"#);
            let e = parse_err(&text);
            assert!(e.is_out_of_range(), "{e}");
            assert_eq!(e.field(), Some("workers"));
            assert!(
                e.to_string().contains("`workers` must be between 1 and"),
                "{e}"
            );
        }
    }

    #[test]
    fn rejects_malformed_json() {
        for text in [
            "",
            "{",
            r#"{"service_name":"a","port":1,"workers":1"#,
            r#"{"service_name":"a",,"port":1,"workers":1}"#,
            r#"{"service_name":"a","port":1,"workers":1,}"#,
            r#"{"service_name":"a","port":1,"workers":1} trailing"#,
            "{service_name: 'a'}",
        ] {
            let e = parse_err(text);
            assert!(e.is_syntax(), "{text:?}: {e}");
            assert!(
                e.to_string().starts_with("settings are not valid JSON"),
                "{e}"
            );
        }
    }

    #[test]
    fn reports_location() {
        let e = parse_err("{\n  \"service_name\": \"a\",\n  \"port\": 1,\n  \"workers\": x\n}");
        assert!(e.is_syntax());
        assert_eq!(e.line(), Some(4));
        assert!(e.column().is_some());
        assert!(e.to_string().contains("line 4"), "{e}");
    }

    #[test]
    fn error_is_send_sync_and_std_error() {
        fn check<T: std::error::Error + Send + Sync + 'static>() {}
        check::<SettingsError>();
    }
}
