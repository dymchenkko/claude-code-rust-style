//! Ownership detectors: G-AVOID-RC-ARC, M-SERVICES-CLONE, M-AVOID-WRAPPERS.

use crate::config::TaskConfig;
use crate::model::Model;
use crate::report::{ev, RuleResult, Verdict};
use crate::types::{generic_args, mentions, show};

pub fn rc_arc_usage(model: &Model) -> RuleResult {
    let evidence: Vec<_> = model.rc_arc.iter().map(|l| ev(&l.file, l.line, format!("uses {}", l.detail))).collect();
    let verdict = if evidence.is_empty() { Verdict::Pass } else { Verdict::Fail };
    let n = evidence.len();
    RuleResult::new(verdict).with_evidence(evidence).metric("rc_arc_mentions", n)
}

/// The configured service type is `Clone` and holds its state behind `Arc` (Microsoft's
/// `Arc<Inner>` pattern).
pub fn service_arc_inner(model: &Model, cfg: &TaskConfig) -> RuleResult {
    let Some(service) = cfg.str("service_type") else {
        return RuleResult::na("no service_type configured");
    };
    let Some(t) = model.type_def(service) else {
        return RuleResult::na("service type not found");
    };
    let clone = model.derives_or_impls(service, "Clone");
    let state: Vec<_> = t.fields.iter().filter(|f| mentions(&f.ty, &["PhantomData"]).is_empty()).collect();
    let behind_arc = state.iter().filter(|f| arc_outermost(&f.ty)).count();
    let all_arc = !state.is_empty() && behind_arc == state.len();
    let mut notes = vec![if clone { "Clone" } else { "not Clone" }.to_string()];
    notes.push(format!("{behind_arc} of {} fields behind Arc", state.len()));
    let verdict = if clone && all_arc { Verdict::Pass } else { Verdict::Fail };
    RuleResult::new(verdict)
        .with_evidence(vec![ev(&t.file, t.line, format!("{service}: {}", notes.join(", ")))])
        .metric("clone", clone)
        .metric("fields", state.len())
        .metric("fields_behind_arc", behind_arc)
}

fn arc_outermost(ty: &syn::Type) -> bool {
    matches!(crate::model::type_name(ty).as_deref(), Some("Arc"))
}

const WRAPPERS: &[&str] = &["Rc", "Arc", "Box", "RefCell", "Cell"];

/// `Box<str>` and `Box<[T]>` are recommended by Microsoft itself (M-BOX-DST), so they don't count.
fn wrapper_mentions(ty: &syn::Type) -> Vec<String> {
    let mut found = mentions(ty, WRAPPERS);
    if found.iter().any(|w| w == "Box") {
        let dst = show(ty) == "Box<str>" || generic_args(ty).first().is_some_and(|inner| matches!(inner, syn::Type::Slice(_)));
        if dst {
            found.retain(|w| w != "Box");
        }
    }
    found
}

pub fn wrappers_in_public_api(model: &Model) -> RuleResult {
    if !model.has_library() {
        return RuleResult::na("no library code");
    }
    let mut evidence = Vec::new();
    let mut surfaces = 0;
    for f in model.public_fns() {
        let mut tys: Vec<&syn::Type> = f.params().into_iter().map(|(_, t)| t).collect();
        tys.extend(f.return_type());
        surfaces += tys.len();
        for ty in tys {
            let found = wrapper_mentions(ty);
            if !found.is_empty() {
                evidence.push(ev(&f.file, f.line, format!("{} exposes {}", f.name, show(ty))));
            }
        }
    }
    for t in model.types.iter().filter(|t| t.reachable) {
        for field in t.fields.iter().filter(|f| f.is_pub) {
            surfaces += 1;
            if !wrapper_mentions(&field.ty).is_empty() {
                evidence.push(ev(&t.file, t.line, format!("{}.{} is a public {}", t.name, field.name.clone().unwrap_or_default(), show(&field.ty))));
            }
        }
    }
    if surfaces == 0 {
        return RuleResult::na("no public signatures");
    }
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("violations", n).metric("surfaces", surfaces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::model;

    const OWNED: &str = r#"
        use std::sync::Mutex;
        #[derive(Debug)]
        pub struct UserService { pool: Pool, cache: Mutex<Vec<u8>> }
        pub struct Pool;
        impl UserService { pub fn new(pool: Pool) -> Self { todo!() } }
    "#;

    const ARC_INNER: &str = r#"
        use std::sync::{Arc, Mutex};
        struct Inner { cache: Mutex<Vec<u8>> }
        #[derive(Clone)]
        pub struct UserService { inner: Arc<Inner> }
        impl UserService { pub fn new() -> Self { Self { inner: Arc::new(Inner { cache: Mutex::new(Vec::new()) }) } } }
    "#;

    #[test]
    fn rc_arc() {
        assert_eq!(rc_arc_usage(&model(OWNED)).verdict, Verdict::Pass);
        let r = rc_arc_usage(&model(ARC_INNER));
        assert_eq!(r.verdict, Verdict::Fail);
        assert!(r.evidence.len() >= 2);
        let test_only = "#[cfg(test)] mod tests { use std::rc::Rc; #[test] fn t() { let _ = Rc::new(1); } }";
        assert_eq!(rc_arc_usage(&model(test_only)).verdict, Verdict::Pass);
    }

    #[test]
    fn services_clone() {
        let cfg = TaskConfig::library("service_type: UserService");
        assert_eq!(service_arc_inner(&model(ARC_INNER), &cfg).verdict, Verdict::Pass);
        assert_eq!(service_arc_inner(&model(OWNED), &cfg).verdict, Verdict::Fail);
        let clone_no_arc = "#[derive(Clone)] pub struct UserService { cache: Vec<u8> }";
        assert_eq!(service_arc_inner(&model(clone_no_arc), &cfg).verdict, Verdict::Fail);
        assert_eq!(service_arc_inner(&model("pub struct Other;"), &cfg).verdict, Verdict::Na);
    }

    #[test]
    fn wrappers() {
        assert_eq!(wrappers_in_public_api(&model(ARC_INNER)).verdict, Verdict::Pass);
        let bad = "pub fn start(cfg: std::rc::Rc<std::cell::RefCell<u8>>) -> std::sync::Arc<u8> { todo!() }";
        let r = wrappers_in_public_api(&model(bad));
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.evidence.len(), 2);
        assert_eq!(wrappers_in_public_api(&model("pub fn names() -> Box<[String]> { todo!() }")).verdict, Verdict::Pass);
        assert_eq!(wrappers_in_public_api(&model("pub struct S { pub shared: std::sync::Arc<u8> }")).verdict, Verdict::Fail);
        assert_eq!(wrappers_in_public_api(&model("fn private(x: Box<u8>) {}")).verdict, Verdict::Na);
    }
}
