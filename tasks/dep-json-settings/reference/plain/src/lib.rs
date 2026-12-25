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

/// The JSON shape, kept private so serde stays an implementation detail.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsFile {
    service_name: String,
    port: u16,
    workers: u32,
    #[serde(default)]
    tags: Vec<String>,
}

/// Settings could not be read from JSON.
#[derive(Debug)]
pub struct SettingsError {
    message: String,
    source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid settings: {}", self.message)
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_deref().map(|e| e as &(dyn std::error::Error + 'static))
    }
}

impl Settings {
    /// Parses settings from JSON.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsError`] for malformed JSON, missing or unknown fields, or out-of-range values.
    pub fn from_json(text: &str) -> Result<Self, SettingsError> {
        let file: SettingsFile = serde_json::from_str(text)
            .map_err(|e| SettingsError { message: e.to_string(), source: Some(Box::new(e)) })?;
        if file.port == 0 {
            return Err(SettingsError { message: "port must be between 1 and 65535".into(), source: None });
        }
        if file.workers == 0 {
            return Err(SettingsError { message: "workers must be at least 1".into(), source: None });
        }
        Ok(Self { service_name: file.service_name, port: file.port, workers: file.workers, tags: file.tags })
    }

    /// Writes the settings as pretty-printed JSON.
    pub fn to_json(&self) -> String {
        let file = SettingsFile {
            service_name: self.service_name.clone(),
            port: self.port,
            workers: self.workers,
            tags: self.tags.clone(),
        };
        serde_json::to_string_pretty(&file).expect("serializing plain strings and integers cannot fail")
    }
}
