//! Deterministic style checker for the Rust style-guide adherence benchmark.
//!
//! [`check`] loads a crate's `src/`, runs every rule's detector from `rules/rules.yaml`, and
//! returns per-rule verdicts with evidence.

pub mod config;
mod detectors;
pub mod model;
pub mod report;
pub mod types;

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use config::{RuleDef, TaskConfig};
use model::Model;
use report::RuleResult;

/// The checker's output for one crate.
#[derive(Debug, Serialize)]
pub struct Report {
    pub task: String,
    pub framing: String,
    pub checker_version: &'static str,
    pub rules: BTreeMap<String, RuleResult>,
}

/// Runs all rules against the crate at `crate_dir`.
pub fn check(crate_dir: &Path, task: &TaskConfig, rules: &[RuleDef]) -> Result<Report, String> {
    let model = Model::load(crate_dir, &task.provided_files)?;
    check_model(&model, task, rules)
}

pub fn check_model(model: &Model, task: &TaskConfig, rules: &[RuleDef]) -> Result<Report, String> {
    let mut out = BTreeMap::new();
    for rule in rules {
        let out_of_scope = match rule.scope.as_str() {
            "library" => task.framing != "library",
            "application" => task.framing != "application",
            _ => false,
        };
        let result = if out_of_scope {
            RuleResult::na(&format!("rule scope is {}, task is {}", rule.scope, task.framing))
        } else {
            match &rule.detector {
                Some(d) => detectors::run(&rule.id, d, model, task)?,
                None => RuleResult::new(report::Verdict::Judge),
            }
        };
        out.insert(rule.id.clone(), result);
    }
    Ok(Report { task: task.id.clone(), framing: task.framing.clone(), checker_version: env!("CARGO_PKG_VERSION"), rules: out })
}
