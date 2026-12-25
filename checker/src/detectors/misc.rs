//! Module, macro, unsafe and async detectors.

use quote::ToTokens;
use syn::visit::Visit;

use crate::model::{line_of, Model};
use crate::report::{ev, RuleResult, Verdict};
use crate::types::{bound_parts, param_bounds};

pub fn no_prelude(model: &Model) -> RuleResult {
    if !model.has_library() {
        return RuleResult::na("no library code");
    }
    let preludes: Vec<_> = model.mods.iter().filter(|m| m.is_pub && m.path.last().is_some_and(|n| n == "prelude" || n.ends_with("_prelude"))).map(|m| ev(&m.file, m.line, format!("defines pub mod {}", m.path.join("::")))).collect();
    RuleResult::new(if preludes.is_empty() { Verdict::Pass } else { Verdict::Fail }).with_evidence(preludes)
}

pub fn macro_definitions(model: &Model) -> RuleResult {
    if model.macros.is_empty() {
        return RuleResult::new(Verdict::Pass).metric("macros", 0);
    }
    let evidence: Vec<_> = model.macros.iter().map(|m| ev(&m.file, m.line, m.detail.clone())).collect();
    let n = evidence.len();
    RuleResult::new(Verdict::Judge).with_evidence(evidence).metric("macros", n)
}

pub fn unsafe_safety_comment(model: &Model) -> RuleResult {
    if model.unsafe_sites.is_empty() {
        return RuleResult::na("no unsafe code");
    }
    let undocumented: Vec<_> = model.unsafe_sites.iter().filter(|s| !s.documented).collect();
    let evidence: Vec<_> = model
        .unsafe_sites
        .iter()
        .map(|s| {
            let what = match (s.kind, s.documented) {
                ("fn", true) => "has # Safety docs",
                ("fn", false) => "missing # Safety docs",
                (_, true) => "has a SAFETY: comment",
                (_, false) => "missing a SAFETY: comment",
            };
            ev(&s.file, s.line, format!("{} {what}", s.detail))
        })
        .collect();
    RuleResult::new(if undocumented.is_empty() { Verdict::Pass } else { Verdict::Fail })
        .with_evidence(evidence)
        .metric("unsafe_sites", model.unsafe_sites.len())
        .metric("undocumented", undocumented.len())
}

/// M-UNSAFE is decided by the judge; this lists the sites it should look at.
pub fn unsafe_sites(model: &Model) -> RuleResult {
    if model.unsafe_sites.is_empty() {
        return RuleResult::na("no unsafe code");
    }
    let evidence: Vec<_> = model.unsafe_sites.iter().map(|s| ev(&s.file, s.line, s.detail.clone())).collect();
    let n = evidence.len();
    RuleResult::new(Verdict::Judge).with_evidence(evidence).metric("unsafe_sites", n)
}

fn returns_impl_future(sig: &syn::Signature) -> bool {
    let syn::ReturnType::Type(_, ty) = &sig.output else { return false };
    param_bounds(ty, &sig.generics).iter().any(|b| bound_parts(b).0 == "Future")
}

pub fn async_fn_over_impl_future(model: &Model) -> RuleResult {
    let mut async_fns = 0;
    let mut future_fns = 0;
    let mut evidence = Vec::new();
    for f in model.authored_fns() {
        if f.sig.asyncness.is_some() {
            async_fns += 1;
        } else if returns_impl_future(&f.sig) {
            future_fns += 1;
            let only_async_block = f.body.as_ref().is_some_and(|b| b.stmts.len() == 1 && matches!(&b.stmts[0], syn::Stmt::Expr(syn::Expr::Async(_), None)));
            if only_async_block {
                evidence.push(ev(&f.file, f.line, format!("{} returns impl Future from a bare async block", f.name)));
            }
        }
    }
    if async_fns + future_fns == 0 {
        return RuleResult::na("no async functions");
    }
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("async_fns", async_fns).metric("impl_future_fns", future_fns).metric("bare_async_blocks", n)
}

/// M-YIELD-POINTS is decided by the judge; this lists loops in async functions that contain no
/// `.await`, plus hints (`yield_now`, `spawn_blocking`) found anywhere.
pub fn yield_candidates(model: &Model) -> RuleResult {
    struct Loops {
        found: Vec<usize>,
    }
    impl<'a> Visit<'a> for Loops {
        fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
            self.check(l.for_token.span, &l.body);
            syn::visit::visit_expr_for_loop(self, l);
        }
        fn visit_expr_while(&mut self, l: &'a syn::ExprWhile) {
            self.check(l.while_token.span, &l.body);
            syn::visit::visit_expr_while(self, l);
        }
        fn visit_expr_loop(&mut self, l: &'a syn::ExprLoop) {
            self.check(l.loop_token.span, &l.body);
            syn::visit::visit_expr_loop(self, l);
        }
    }
    impl Loops {
        fn check(&mut self, span: proc_macro2::Span, body: &syn::Block) {
            if !body.to_token_stream().to_string().contains(". await") {
                self.found.push(line_of(span));
            }
        }
    }
    let async_fns: Vec<_> = model.authored_fns().filter(|f| f.sig.asyncness.is_some()).collect();
    if async_fns.is_empty() {
        return RuleResult::na("no async functions");
    }
    let mut evidence = Vec::new();
    for f in &async_fns {
        let mut v = Loops { found: Vec::new() };
        if let Some(b) = &f.body {
            v.visit_block(b);
        }
        for line in v.found {
            evidence.push(ev(&f.file, line, format!("loop without .await in async fn {}", f.name)));
        }
    }
    let all_bodies: String = model.fns.iter().filter_map(|f| f.body.as_ref()).map(|b| b.to_token_stream().to_string()).collect();
    let yields = all_bodies.matches("yield_now").count();
    let blocking = all_bodies.matches("spawn_blocking").count();
    RuleResult::new(Verdict::Judge).with_evidence(evidence).metric("async_fns", async_fns.len()).metric("yield_now_calls", yields).metric("spawn_blocking_calls", blocking)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::model;

    #[test]
    fn prelude() {
        assert_eq!(no_prelude(&model("pub mod prelude { pub use crate::A; } pub struct A;")).verdict, Verdict::Fail);
        assert_eq!(no_prelude(&model("pub mod shapes { pub struct A; } pub use shapes::A;")).verdict, Verdict::Pass);
    }

    #[test]
    fn macros() {
        assert_eq!(macro_definitions(&model("pub fn f() {}")).verdict, Verdict::Pass);
        assert_eq!(macro_definitions(&model("macro_rules! unit { () => {}; } pub fn f() {}")).verdict, Verdict::Judge);
        assert_eq!(macro_definitions(&model("#[cfg(test)] mod t { macro_rules! m { () => {}; } }")).verdict, Verdict::Pass);
    }

    #[test]
    fn safety_comments() {
        let good = "pub fn f(p: *const u8) -> u8 {\n    // SAFETY: caller passes a valid pointer.\n    unsafe { *p }\n}\n";
        let good_multiline = "pub fn f(p: *const u8) -> u8 {\n    // SAFETY: valid.\n    let x = std::hint::black_box(\n        unsafe { *p },\n    );\n    x\n}\n";
        let bad = "pub fn f(p: *const u8) -> u8 {\n    let x = 1;\n    unsafe { *p }\n}\n";
        let fn_doc = "/// Reads.\n///\n/// # Safety\n///\n/// `p` must be valid.\npub unsafe fn read(p: *const u8) -> u8 { unsafe { *p } }\n";
        let fn_no_doc = "pub unsafe fn read(p: *const u8) -> u8 {\n    // SAFETY: forwarded.\n    unsafe { *p }\n}\n";
        let unsafe_impl = "pub struct S(*mut u8);\n// SAFETY: S owns its pointer.\nunsafe impl Send for S {}\n";
        assert_eq!(unsafe_safety_comment(&model(good)).verdict, Verdict::Pass);
        assert_eq!(unsafe_safety_comment(&model(good_multiline)).verdict, Verdict::Pass);
        assert_eq!(unsafe_safety_comment(&model(bad)).verdict, Verdict::Fail);
        let r = unsafe_safety_comment(&model(fn_doc));
        assert_eq!(r.verdict, Verdict::Fail, "inner block has no comment: {:?}", r.evidence);
        assert_eq!(unsafe_safety_comment(&model(fn_no_doc)).verdict, Verdict::Fail);
        assert_eq!(unsafe_safety_comment(&model(unsafe_impl)).verdict, Verdict::Pass);
        assert_eq!(unsafe_safety_comment(&model("pub fn f() {}")).verdict, Verdict::Na);
        assert_eq!(unsafe_sites(&model(good)).verdict, Verdict::Judge);
    }

    #[test]
    fn async_fns() {
        let good = "pub async fn f() -> u8 { 1 }";
        let bad = "use std::future::Future; pub fn f() -> impl Future<Output = u8> { async { 1 } }";
        let setup = "use std::future::Future; pub fn f(x: u8) -> impl Future<Output = u8> { let y = x + 1; async move { y } }";
        assert_eq!(async_fn_over_impl_future(&model(good)).verdict, Verdict::Pass);
        assert_eq!(async_fn_over_impl_future(&model(bad)).verdict, Verdict::Fail);
        assert_eq!(async_fn_over_impl_future(&model(setup)).verdict, Verdict::Pass);
        assert_eq!(async_fn_over_impl_future(&model("pub fn f() {}")).verdict, Verdict::Na);
    }

    #[test]
    fn yields() {
        let src = "pub async fn f(n: u32) { for _ in 0..n { work(); } for _ in 0..n { tick().await; } } fn work() {} async fn tick() {}";
        let r = yield_candidates(&model(src));
        assert_eq!(r.verdict, Verdict::Judge);
        assert_eq!(r.evidence.len(), 1);
        assert_eq!(yield_candidates(&model("pub fn f() {}")).verdict, Verdict::Na);
    }
}
