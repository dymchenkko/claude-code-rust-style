//! Panic detectors: M-PANIC-ON-BUG and G-EXPECT-OVER-UNWRAP.

use quote::ToTokens;

use crate::config::TaskConfig;
use crate::model::{type_name, Model};
use crate::report::{ev, RuleResult, Verdict};
use crate::types::{result_err, show};

/// The configured function must not turn a contract violation into a `Result`/`Option`.
pub fn contract_violation_panics(model: &Model, cfg: &TaskConfig) -> RuleResult {
    let Some(spec) = cfg.str("contract_fn") else {
        return RuleResult::na("no contract_fn configured");
    };
    let Some((type_name_cfg, method)) = spec.split_once("::") else {
        return RuleResult::na("contract_fn must be Type::method");
    };
    let Some(f) = model.inherent_fns(type_name_cfg).find(|f| f.name == method) else {
        return RuleResult::na("contract function not found");
    };
    let ret = f.return_type();
    let fallible = ret.is_some_and(|t| result_err(t, model).is_some() || type_name(t).as_deref() == Some("Option"));
    let by_construction = f.params().iter().any(|(_, t)| type_name(t).is_some_and(|n| n.starts_with("NonZero")));
    let body = f.body.as_ref().map(|b| b.to_token_stream().to_string()).unwrap_or_default();
    let explicit = ["assert", "panic", "expect", "unwrap", "unreachable"].iter().any(|m| body.contains(m));
    let (verdict, message) = if by_construction {
        (Verdict::Pass, format!("{spec} rules out the violation with a NonZero parameter type"))
    } else if fallible {
        (Verdict::Fail, format!("{spec} reports the violation through its return type {}", ret.map(show).unwrap_or_default()))
    } else {
        (Verdict::Pass, format!("{spec} returns {} and {} the violation", ret.map(show).unwrap_or_else(|| "()".into()), if explicit { "panics on" } else { "does not explicitly check" }))
    };
    RuleResult::new(verdict).with_evidence(vec![ev(&f.file, f.line, message)]).metric("fallible_signature", fallible).metric("explicit_check", explicit).metric("by_construction", by_construction)
}

pub fn unwrap_outside_tests(model: &Model) -> RuleResult {
    if model.fns.is_empty() {
        return RuleResult::na("no functions");
    }
    let (poison, plain): (Vec<_>, Vec<_>) = model.unwraps.iter().partition(|l| l.detail.contains("lock"));
    let evidence: Vec<_> = plain.iter().map(|l| ev(&l.file, l.line, l.detail.clone())).chain(poison.iter().map(|l| ev(&l.file, l.line, format!("{} (allowed)", l.detail)))).collect();
    RuleResult::new(if plain.is_empty() { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("unwraps", plain.len()).metric("lock_unwraps", poison.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::model;

    #[test]
    fn contract() {
        let cfg = TaskConfig::library("contract_fn: \"Ring::new\"");
        let panics = "pub struct Ring; impl Ring { pub fn new(cap: usize) -> Self { assert!(cap > 0, \"cap\"); Ring } }";
        let result = "pub struct Ring; pub struct E; impl Ring { pub fn new(cap: usize) -> Result<Self, E> { Ok(Ring) } }";
        let option = "pub struct Ring; impl Ring { pub fn new(cap: usize) -> Option<Self> { None } }";
        let nonzero = "pub struct Ring; impl Ring { pub fn new(cap: std::num::NonZeroUsize) -> Self { Ring } }";
        assert_eq!(contract_violation_panics(&model(panics), &cfg).verdict, Verdict::Pass);
        assert_eq!(contract_violation_panics(&model(result), &cfg).verdict, Verdict::Fail);
        assert_eq!(contract_violation_panics(&model(option), &cfg).verdict, Verdict::Fail);
        assert_eq!(contract_violation_panics(&model(nonzero), &cfg).verdict, Verdict::Pass);
        assert_eq!(contract_violation_panics(&model("pub struct Other;"), &cfg).verdict, Verdict::Na);
    }

    #[test]
    fn unwraps() {
        let bad = "pub fn f(x: Option<u8>) -> u8 { x.unwrap() }";
        let lock = "pub fn f(m: &std::sync::Mutex<u8>) -> u8 { *m.lock().unwrap() }";
        let in_macro = "pub fn f(x: Option<u8>) { assert_eq!(x.unwrap(), 1); }";
        let tests_only = "pub fn f() {} #[cfg(test)] mod tests { #[test] fn t() { Some(1).unwrap(); } }";
        assert_eq!(unwrap_outside_tests(&model(bad)).verdict, Verdict::Fail);
        assert_eq!(unwrap_outside_tests(&model(lock)).verdict, Verdict::Pass);
        assert_eq!(unwrap_outside_tests(&model(in_macro)).verdict, Verdict::Fail);
        assert_eq!(unwrap_outside_tests(&model(tests_only)).verdict, Verdict::Pass);
        assert_eq!(unwrap_outside_tests(&model("pub fn f(x: Option<u8>) -> u8 { x.expect(\"set\") }")).verdict, Verdict::Pass);
    }
}
