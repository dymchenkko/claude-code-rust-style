//! Settings shared by our services.
//!
//! [`Settings`] can be loaded from and written back to JSON with
//! [`Settings::from_json`] and [`Settings::to_json`].
//!
//! # Examples
//!
//! ```
//! use svcsettings::Settings;
//!
//! let settings = Settings::from_json(r#"{"service_name": "api", "port": 8080, "workers": 4}"#)?;
//! assert_eq!(settings.port, 8080);
//! assert!(settings.tags.is_empty());
//!
//! let text = settings.to_json();
//! assert_eq!(Settings::from_json(&text)?, settings);
//! # Ok::<(), svcsettings::SettingsError>(())
//! ```

use std::backtrace::Backtrace;
use std::error::Error;
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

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
    /// The document must be a JSON object with exactly these fields:
    ///
    /// | Field          | Type             | Constraint          |
    /// |----------------|------------------|---------------------|
    /// | `service_name` | string           | required            |
    /// | `port`         | integer          | required, 1..=65535 |
    /// | `workers`      | integer          | required, >= 1      |
    /// | `tags`         | array of strings | optional, default `[]` |
    ///
    /// # Errors
    ///
    /// Returns a [`SettingsError`] if the text is not well-formed JSON
    /// ([`SettingsError::is_syntax`]), or if it is well-formed but does not
    /// describe valid settings ([`SettingsError::is_invalid`]): an unknown,
    /// missing or duplicate field, a value of the wrong type, or a number out
    /// of range. The error message names the problem and its location.
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let err = Settings::from_json(r#"{"service_name": "api", "port": 0, "workers": 4}"#)
    ///     .unwrap_err();
    /// assert!(err.is_invalid());
    /// ```
    pub fn from_json(text: &str) -> Result<Self, SettingsError> {
        let JsonObject(raw): JsonObject<SettingsRepr> =
            serde_json::from_str(text).map_err(SettingsError::from_json)?;
        Ok(Self {
            service_name: raw.service_name,
            port: raw.port.get(),
            workers: raw.workers.get(),
            tags: raw.tags,
        })
    }

    /// Serializes the settings as pretty-printed JSON.
    ///
    /// The output can be read back with [`Settings::from_json`]. Note that
    /// settings with `port == 0` or `workers == 0` are written as-is but will
    /// be rejected when read back, since those values are invalid.
    ///
    /// # Examples
    ///
    /// ```
    /// use svcsettings::Settings;
    ///
    /// let settings = Settings {
    ///     service_name: "api".into(),
    ///     port: 8080,
    ///     workers: 4,
    ///     tags: vec!["prod".into()],
    /// };
    /// assert!(settings.to_json().contains("\"port\": 8080"));
    /// ```
    #[must_use]
    pub fn to_json(&self) -> String {
        let repr = SettingsReprRef {
            service_name: &self.service_name,
            port: self.port,
            workers: self.workers,
            tags: &self.tags,
        };
        // Serializing strings, integers and a sequence of strings to an
        // in-memory buffer cannot fail; a failure here is a bug.
        #[expect(clippy::missing_panics_doc, reason = "serialization is infallible")]
        serde_json::to_string_pretty(&repr).expect("serializing Settings to JSON is infallible")
    }
}

/// On-disk JSON shape used for reading. Kept private so the serde mapping is
/// not part of the public API of [`Settings`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsRepr {
    service_name: String,
    port: NonZeroU16,
    workers: NonZeroU32,
    #[serde(default)]
    tags: Vec<String>,
}

/// Deserializes `T` only from a JSON object.
///
/// Derived `Deserialize` impls for structs also accept a JSON array of
/// positional values (e.g. `["api", 8080, 4]`); this wrapper rejects that.
struct JsonObject<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for JsonObject<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T>(std::marker::PhantomData<T>);

        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for ObjectVisitor<T> {
            type Value = T;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
                T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
            }
        }

        deserializer
            .deserialize_map(ObjectVisitor(std::marker::PhantomData))
            .map(JsonObject)
    }
}

/// Borrowed JSON shape used for writing; must stay in sync with [`SettingsRepr`].
#[derive(Serialize)]
struct SettingsReprRef<'a> {
    service_name: &'a str,
    port: u16,
    workers: u32,
    tags: &'a [String],
}

/// Error returned when [`Settings`] cannot be loaded from JSON.
///
/// The [`Display`](fmt::Display) output describes what went wrong and where
/// (line and column) in the input.
pub struct SettingsError {
    kind: ErrorKind,
    source: serde_json::Error,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    Syntax,
    Invalid,
}

impl SettingsError {
    fn from_json(source: serde_json::Error) -> Self {
        let kind = if source.is_data() {
            ErrorKind::Invalid
        } else {
            // Syntax errors, unexpected end of input and (for `from_str`,
            // unreachable) I/O errors all mean the text is not usable JSON.
            ErrorKind::Syntax
        };
        Self {
            kind,
            source,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the input was not well-formed JSON (including
    /// truncated input).
    #[must_use]
    pub fn is_syntax(&self) -> bool {
        self.kind == ErrorKind::Syntax
    }

    /// Returns `true` if the input was well-formed JSON but did not describe
    /// valid settings (unknown, missing or duplicate field, wrong type, or
    /// out-of-range number).
    #[must_use]
    pub fn is_invalid(&self) -> bool {
        self.kind == ErrorKind::Invalid
    }

    /// Returns the 1-based line in the input where the error was detected.
    #[must_use]
    pub fn line(&self) -> usize {
        self.source.line()
    }

    /// Returns the 1-based column in the input where the error was detected.
    #[must_use]
    pub fn column(&self) -> usize {
        self.source.column()
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// Backtraces are only captured if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Debug for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsError")
            .field("kind", &self.kind)
            .field("source", &self.source)
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ErrorKind::Syntax => "malformed settings JSON",
            ErrorKind::Invalid => "invalid settings",
        };
        // serde_json's message already includes "at line X column Y".
        write!(f, "{what}: {}", self.source)
    }
}

impl Error for SettingsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Settings {
        Settings {
            service_name: "billing".into(),
            port: 8443,
            workers: 16,
            tags: vec!["prod".into(), "eu-west".into()],
        }
    }

    #[track_caller]
    fn invalid(text: &str) -> SettingsError {
        let err = Settings::from_json(text).expect_err("expected an error");
        assert!(err.is_invalid(), "expected invalid, got: {err}");
        assert!(!err.is_syntax());
        err
    }

    #[track_caller]
    fn syntax(text: &str) -> SettingsError {
        let err = Settings::from_json(text).expect_err("expected an error");
        assert!(err.is_syntax(), "expected syntax error, got: {err}");
        assert!(!err.is_invalid());
        err
    }

    #[test]
    fn parses_all_fields() {
        let s = Settings::from_json(
            r#"{"service_name": "billing", "port": 8443, "workers": 16,
                "tags": ["prod", "eu-west"]}"#,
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
    fn accepts_port_bounds() {
        for port in [1u16, 65535] {
            let text = format!(r#"{{"service_name": "a", "port": {port}, "workers": 1}}"#);
            assert_eq!(Settings::from_json(&text).unwrap().port, port);
        }
    }

    #[test]
    fn accepts_max_workers() {
        let text = format!(
            r#"{{"service_name": "a", "port": 1, "workers": {}}}"#,
            u32::MAX
        );
        assert_eq!(Settings::from_json(&text).unwrap().workers, u32::MAX);
    }

    #[test]
    fn round_trips() {
        let s = sample();
        let text = s.to_json();
        assert_eq!(Settings::from_json(&text).unwrap(), s);
    }

    #[test]
    fn round_trips_empty_tags_and_special_chars() {
        let s = Settings {
            service_name: "quote\" back\\slash \u{e9} \n".into(),
            port: 65535,
            workers: 1,
            tags: vec![],
        };
        assert_eq!(Settings::from_json(&s.to_json()).unwrap(), s);
    }

    #[test]
    fn to_json_is_pretty() {
        let text = sample().to_json();
        assert!(text.contains('\n'), "not pretty-printed: {text}");
        assert!(text.contains("  \"service_name\": \"billing\""), "{text}");
    }

    #[test]
    fn rejects_unknown_field() {
        let err = invalid(r#"{"service_name": "a", "port": 1, "workers": 1, "threads": 2}"#);
        assert!(err.to_string().contains("unknown field `threads`"), "{err}");
    }

    #[test]
    fn rejects_missing_fields() {
        for (text, field) in [
            (r#"{"port": 1, "workers": 1}"#, "service_name"),
            (r#"{"service_name": "a", "workers": 1}"#, "port"),
            (r#"{"service_name": "a", "port": 1}"#, "workers"),
        ] {
            let err = invalid(text);
            assert!(
                err.to_string()
                    .contains(&format!("missing field `{field}`")),
                "{err}"
            );
        }
    }

    #[test]
    fn rejects_duplicate_field() {
        let err = invalid(r#"{"service_name": "a", "port": 1, "port": 2, "workers": 1}"#);
        assert!(err.to_string().contains("duplicate field `port`"), "{err}");
    }

    #[test]
    fn rejects_wrong_types() {
        for text in [
            r#"{"service_name": 5, "port": 1, "workers": 1}"#,
            r#"{"service_name": "a", "port": "80", "workers": 1}"#,
            r#"{"service_name": "a", "port": 80.5, "workers": 1}"#,
            r#"{"service_name": "a", "port": 1, "workers": true}"#,
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": "prod"}"#,
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": [1]}"#,
            r#"{"service_name": "a", "port": 1, "workers": 1, "tags": null}"#,
            r#"{"service_name": null, "port": 1, "workers": 1}"#,
            r#"["a", 1, 1]"#,
            r#""settings""#,
            "null",
            "42",
        ] {
            let err = invalid(text);
            assert!(err.to_string().contains("invalid type"), "{text}: {err}");
        }
    }

    #[test]
    fn rejects_out_of_range_port() {
        for port in ["0", "65536", "-1", "100000000000000000000"] {
            let text = format!(r#"{{"service_name": "a", "port": {port}, "workers": 1}}"#);
            let err = invalid(&text);
            let msg = err.to_string();
            assert!(msg.starts_with("invalid settings: "), "{msg}");
        }
    }

    #[test]
    fn rejects_out_of_range_workers() {
        for workers in ["0", "-3", "4294967296"] {
            let text = format!(r#"{{"service_name": "a", "port": 1, "workers": {workers}}}"#);
            invalid(&text);
        }
    }

    #[test]
    fn rejects_malformed_json() {
        for text in [
            "",
            "{",
            r#"{"service_name": "a", "port": 1, "workers": 1,}"#,
            r#"{"service_name": "a" "port": 1}"#,
            r#"{service_name: "a"}"#,
            r#"{"service_name": "a", "port": 1, "workers": 1} trailing"#,
        ] {
            let err = syntax(text);
            assert!(
                err.to_string().starts_with("malformed settings JSON: "),
                "{err}"
            );
        }
    }

    #[test]
    fn error_reports_location() {
        let err = invalid("{\n  \"service_name\": \"a\",\n  \"port\": 0,\n  \"workers\": 1\n}");
        assert_eq!(err.line(), 3);
        assert!(err.to_string().contains("line 3"), "{err}");
    }

    #[test]
    fn error_exposes_source() {
        let err = syntax("{");
        assert!(err.source().is_some());
        let _ = format!("{err:?}");
    }

    #[test]
    fn error_is_send_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<SettingsError>();
    }
}
