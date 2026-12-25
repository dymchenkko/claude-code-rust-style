//! Output types.

use serde::Serialize;
use serde_json::{Map, Value};

/// A detector's verdict for one rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// The code follows the rule.
    Pass,
    /// The code follows part of the rule (see the rule's notes in rules.yaml).
    Partial,
    /// The code breaks the rule.
    Fail,
    /// The code has nothing the rule applies to.
    Na,
    /// The rule needs the LLM judge; evidence lists the sites to judge.
    Judge,
}

/// A location supporting a verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Evidence {
    /// Path relative to the crate root.
    pub file: String,
    /// 1-based line.
    pub line: usize,
    /// What was found.
    pub message: String,
}

/// The result for one rule.
#[derive(Debug, Clone, Serialize)]
pub struct RuleResult {
    /// Verdict.
    pub verdict: Verdict,
    /// Supporting locations.
    pub evidence: Vec<Evidence>,
    /// Detector-specific numbers (counts, shares) used by the analysis.
    pub metrics: Map<String, Value>,
}

impl RuleResult {
    pub fn new(verdict: Verdict) -> Self {
        Self { verdict, evidence: Vec::new(), metrics: Map::new() }
    }

    pub fn na(reason: &str) -> Self {
        let mut r = Self::new(Verdict::Na);
        r.metrics.insert("na_reason".into(), Value::from(reason));
        r
    }

    pub fn with_evidence(mut self, evidence: Vec<Evidence>) -> Self {
        self.evidence = evidence;
        self
    }

    pub fn metric(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.metrics.insert(key.into(), value.into());
        self
    }
}

pub fn ev(file: &str, line: usize, message: impl Into<String>) -> Evidence {
    Evidence { file: file.to_string(), line, message: message.into() }
}
