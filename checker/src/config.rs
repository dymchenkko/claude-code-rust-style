//! Task and rule configuration read from task.yaml and rules.yaml.

use serde::Deserialize;
use serde_yaml::{Mapping, Value};

#[derive(Debug, Clone, Deserialize)]
pub struct TaskConfig {
    pub id: String,
    /// "library" or "application".
    pub framing: String,
    #[serde(default)]
    pub detector_config: Mapping,
    #[serde(default)]
    pub provided_files: Vec<String>,
    #[serde(default)]
    pub rules: Vec<String>,
    #[serde(default)]
    pub opportunistic: Vec<String>,
}

impl TaskConfig {
    /// A library task with the given detector_config YAML. Used by tests.
    pub fn library(detector_config: &str) -> Self {
        Self {
            id: "test".into(),
            framing: "library".into(),
            detector_config: serde_yaml::from_str(detector_config).unwrap_or_default(),
            provided_files: Vec::new(),
            rules: Vec::new(),
            opportunistic: Vec::new(),
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        self.detector_config.get(key).and_then(Value::as_str)
    }

    /// A list value; `None` if absent or set to the string "auto".
    pub fn list(&self, key: &str) -> Option<Vec<String>> {
        match self.detector_config.get(key)? {
            Value::Sequence(s) => Some(s.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuleDef {
    pub id: String,
    pub scope: String,
    pub check: String,
    pub detector: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RulesFile {
    pub rules: Vec<RuleDef>,
}
