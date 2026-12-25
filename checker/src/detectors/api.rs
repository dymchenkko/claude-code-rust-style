//! API-shape detectors.

use crate::config::TaskConfig;
use crate::model::{type_name, Model, TypeKind};
use crate::report::{ev, RuleResult, Verdict};
use crate::types::{bound_parts, dyn_traits, param_bounds, paths_in, show};

// ---------------------------------------------------------------- G-FLEXIBLE-REFS / M-IMPL-ASREF

#[derive(Debug, PartialEq, Eq)]
enum StrParam {
    /// `&str`, `&Path`, `&[u8]`.
    Concrete,
    /// `impl AsRef<str|Path|[u8]>` or a generic bounded by it.
    AsRef,
    /// `impl Into<String|PathBuf|Vec<u8>>`.
    Into,
}

fn classify_str_param(ty: &syn::Type, generics: &syn::Generics) -> Option<StrParam> {
    if let syn::Type::Reference(r) = ty
        && r.mutability.is_none()
    {
        match &*r.elem {
            syn::Type::Slice(s) if type_name(&s.elem).as_deref() == Some("u8") => return Some(StrParam::Concrete),
            // `&String` / `&PathBuf` are also non-AsRef string parameters (and break G-FLEXIBLE-REFS).
            elem if matches!(type_name(elem).as_deref(), Some("str" | "Path" | "OsStr" | "String" | "PathBuf")) => return Some(StrParam::Concrete),
            _ => {}
        }
    }
    for b in param_bounds(ty, generics) {
        let (name, arg) = bound_parts(b);
        let arg = arg.unwrap_or_default();
        let target = arg.rsplit("::").next().unwrap_or("");
        match name.as_str() {
            "AsRef" if ["str", "Path", "[u8]", "OsStr"].contains(&target) => return Some(StrParam::AsRef),
            "Into" if ["String", "PathBuf", "Vec<u8>"].contains(&target) => return Some(StrParam::Into),
            _ => {}
        }
    }
    None
}

/// `&String`, `&Vec<T>`, `&Box<T>`, `&Option<T>`, `&PathBuf` parameters. Only shared
/// references: a `&mut Vec<T>` or `&mut Option<T>` is needed to change the container itself.
fn container_ref(ty: &syn::Type) -> Option<String> {
    let syn::Type::Reference(r) = ty else { return None };
    if r.mutability.is_some() {
        return None;
    }
    match type_name(&r.elem).as_deref() {
        Some("String" | "Vec" | "Box" | "Option" | "PathBuf") => Some(show(ty)),
        _ => None,
    }
}

pub fn borrowed_param_style(model: &Model, rule_id: &str) -> RuleResult {
    let mut bad = Vec::new();
    let mut ref_params = 0;
    for f in model.authored_fns() {
        for (name, ty) in f.params() {
            if matches!(ty, syn::Type::Reference(_)) {
                ref_params += 1;
            }
            if let Some(shown) = container_ref(ty) {
                bad.push(ev(&f.file, f.line, format!("{}({name}: {shown})", f.name)));
            }
        }
    }
    let (mut concrete, mut asref, mut into) = (Vec::new(), Vec::new(), Vec::new());
    for f in model.public_fns() {
        for (name, ty) in f.params() {
            let e = ev(&f.file, f.line, format!("{}({name}: {})", f.name, show(ty)));
            match classify_str_param(ty, &f.sig.generics) {
                Some(StrParam::Concrete) => concrete.push(e),
                Some(StrParam::AsRef) => asref.push(e),
                Some(StrParam::Into) => into.push(e),
                None => {}
            }
        }
    }
    let eligible = concrete.len() + asref.len();
    let share = if eligible == 0 { serde_json::Value::Null } else { serde_json::Value::from(concrete.len() as f64 / eligible as f64) };
    let metrics = |r: RuleResult| {
        r.metric("container_refs", bad.len())
            .metric("concrete_borrowed", concrete.len())
            .metric("asref", asref.len())
            .metric("into", into.len())
            .metric("concrete_share", share.clone())
    };
    if rule_id == "M-IMPL-ASREF" {
        if eligible == 0 {
            return metrics(RuleResult::na("no public str/Path/[u8] parameters"));
        }
        let verdict = if concrete.is_empty() {
            Verdict::Pass
        } else if !asref.is_empty() {
            Verdict::Partial
        } else {
            Verdict::Fail
        };
        let evidence = concrete.iter().map(|e| ev(&e.file, e.line, format!("concrete: {}", e.message))).chain(asref.iter().map(|e| ev(&e.file, e.line, format!("AsRef: {}", e.message)))).collect();
        return metrics(RuleResult::new(verdict)).with_evidence(evidence);
    }
    // G-FLEXIBLE-REFS: the agreed part (no container references) decides the verdict.
    if bad.is_empty() && ref_params == 0 && eligible == 0 {
        return metrics(RuleResult::na("no borrowed parameters"));
    }
    let verdict = if bad.is_empty() { Verdict::Pass } else { Verdict::Fail };
    metrics(RuleResult::new(verdict)).with_evidence(bad.clone())
}

// ---------------------------------------------------------------- G-NO-INTO-APP

pub fn impl_into_params(model: &Model) -> RuleResult {
    let mut evidence = Vec::new();
    let mut params = 0;
    for f in model.authored_fns() {
        for (name, ty) in f.params() {
            params += 1;
            if param_bounds(ty, &f.sig.generics).iter().any(|b| bound_parts(b).0 == "Into") {
                evidence.push(ev(&f.file, f.line, format!("{}({name}: {})", f.name, show(ty))));
            }
        }
    }
    if params == 0 {
        return RuleResult::na("no parameters");
    }
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("into_params", n)
}

// ---------------------------------------------------------------- C-GETTER

pub fn getter_no_get_prefix(model: &Model) -> RuleResult {
    const EXCEPTIONS: &[&str] = &["get_mut", "get_ref", "get_unchecked", "get_unchecked_mut", "get_pin_mut"];
    let accessors: Vec<_> = model.public_fns().filter(|f| f.has_receiver() && f.params().is_empty() && f.return_type().is_some()).collect();
    if accessors.is_empty() {
        return RuleResult::na("no public zero-argument methods");
    }
    let evidence: Vec<_> = accessors
        .iter()
        .filter(|f| f.name.starts_with("get_") && !EXCEPTIONS.contains(&f.name.as_str()))
        .map(|f| ev(&f.file, f.line, format!("getter named {}", f.name)))
        .collect();
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("accessors", accessors.len()).metric("get_prefixed", n)
}

// ---------------------------------------------------------------- M-PUBLIC-DEBUG

pub fn public_types_debug(model: &Model) -> RuleResult {
    let public: Vec<_> = model.types.iter().filter(|t| t.reachable).collect();
    if public.is_empty() {
        return RuleResult::na("no public types");
    }
    let evidence: Vec<_> = public.iter().filter(|t| !model.derives_or_impls(&t.name, "Debug")).map(|t| ev(&t.file, t.line, format!("{} does not implement Debug", t.name))).collect();
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("public_types", public.len()).metric("missing_debug", n)
}

// ---------------------------------------------------------------- G-GENERICS-OVER-DYN

pub fn dyn_in_public_params(model: &Model) -> RuleResult {
    let mut trait_params = 0;
    let mut evidence = Vec::new();
    for f in model.public_fns() {
        for (name, ty) in f.params() {
            let dyns = dyn_traits(ty);
            let generic = !param_bounds(ty, &f.sig.generics).is_empty();
            if generic || !dyns.is_empty() {
                trait_params += 1;
            }
            if !dyns.is_empty() {
                evidence.push(ev(&f.file, f.line, format!("{}({name}: {}) takes dyn {}", f.name, show(ty), dyns.join(" + "))));
            }
        }
    }
    if trait_params == 0 {
        return RuleResult::na("no trait-typed public parameters");
    }
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("trait_params", trait_params).metric("dyn_params", n)
}

// ---------------------------------------------------------------- G-STD-TRAITS

pub fn std_trait_over_method(model: &Model) -> RuleResult {
    let mut applicable = 0;
    let mut evidence = Vec::new();
    for t in &model.types {
        for f in model.inherent_fns(&t.name) {
            let n_params = f.params().len();
            let receiver = f.has_receiver();
            let missing = match (f.name.as_str(), receiver, n_params) {
                ("from_str", false, 1) => Some("FromStr"),
                ("default", false, 0) => Some("Default"),
                ("new", false, 0) if f.is_pub => Some("Default"),
                ("clone", true, 0) => Some("Clone"),
                ("eq", true, 1) => Some("PartialEq"),
                ("cmp", true, 1) => Some("Ord"),
                ("next", true, 0) => Some("Iterator"),
                ("add", true, 1) => Some("Add"),
                ("sub", true, 1) => Some("Sub"),
                ("mul", true, 1) => Some("Mul"),
                ("div", true, 1) => Some("Div"),
                ("neg", true, 0) => Some("Neg"),
                ("not", true, 0) => Some("Not"),
                _ => None,
            };
            let Some(trait_name) = missing else { continue };
            applicable += 1;
            if !model.derives_or_impls(&t.name, trait_name) {
                evidence.push(ev(&f.file, f.line, format!("{}::{} without implementing {trait_name}", t.name, f.name)));
            }
        }
    }
    if applicable == 0 {
        return RuleResult::na("no methods matching std traits");
    }
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("matching_methods", applicable).metric("missing_trait", n)
}

// ---------------------------------------------------------------- G-NON-EXHAUSTIVE-ENUMS

pub fn public_enums_non_exhaustive(model: &Model, cfg: &TaskConfig) -> RuleResult {
    let configured = cfg.list("growable_enums");
    let candidates: Vec<_> = model
        .types
        .iter()
        .filter(|t| t.kind == TypeKind::Enum && t.reachable)
        .filter(|t| match &configured {
            Some(list) => list.contains(&t.name),
            None => t.name.ends_with("Kind") || t.name.ends_with("Error"),
        })
        // Google exempts two-state enums.
        .filter(|t| t.variants.len() > 2)
        .collect();
    if candidates.is_empty() {
        return RuleResult::na("no growable public enums");
    }
    let evidence: Vec<_> = candidates.iter().filter(|t| !t.non_exhaustive).map(|t| ev(&t.file, t.line, format!("{} is not #[non_exhaustive]", t.name))).collect();
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("growable_enums", candidates.len()).metric("exhaustive", n)
}

// ---------------------------------------------------------------- M-DONT-LEAK-TYPES

pub fn external_types_in_public_api(model: &Model, cfg: &TaskConfig) -> RuleResult {
    let Some(crates) = cfg.list("external_crates") else {
        return RuleResult::na("no external_crates configured");
    };
    let crates: Vec<String> = crates.iter().map(|c| c.replace('-', "_")).collect();
    let imported = model.imported_from(&crates);
    let leaks = |ty: &syn::Type| -> Vec<String> {
        paths_in(ty)
            .into_iter()
            .filter(|(full, last)| {
                let first = full.split("::").next().unwrap_or("");
                crates.iter().any(|c| c == first) || (full == last && imported.contains_key(last))
            })
            .map(|(full, last)| imported.get(&full).cloned().unwrap_or(if full == last { last } else { full }))
            .collect()
    };
    let mut evidence = Vec::new();
    for f in model.public_fns().filter(|f| !f.cfg_feature) {
        let mut tys: Vec<&syn::Type> = f.params().into_iter().map(|(_, t)| t).collect();
        tys.extend(f.return_type());
        for ty in tys {
            for leak in leaks(ty) {
                evidence.push(ev(&f.file, f.line, format!("{} exposes {leak}", f.name)));
            }
        }
    }
    for t in model.types.iter().filter(|t| t.reachable && !t.cfg_feature) {
        for field in t.fields.iter().filter(|f| f.is_pub) {
            for leak in leaks(&field.ty) {
                evidence.push(ev(&t.file, t.line, format!("{}.{} exposes {leak}", t.name, field.name.clone().unwrap_or_default())));
            }
        }
        for (variant, tys) in &t.variants {
            for ty in tys {
                for leak in leaks(ty) {
                    evidence.push(ev(&t.file, t.line, format!("{}::{variant} exposes {leak}", t.name)));
                }
            }
        }
    }
    for u in model.uses.iter().filter(|u| u.is_pub && !u.cfg_feature) {
        for (path, _) in &u.entries {
            if path.first().is_some_and(|c| crates.contains(c)) {
                evidence.push(ev(&u.file, u.line, format!("re-exports {}", path.join("::"))));
            }
        }
    }
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("leaks", n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::model;

    #[test]
    fn flexible_refs_and_asref() {
        let google = "pub fn has_ext(path: &std::path::Path, ext: &str) -> bool { true } pub fn sum(b: &[u8]) -> u8 { 0 }";
        let ms = "use std::path::Path; pub fn has_ext(path: impl AsRef<Path>, ext: impl AsRef<str>) -> bool { true } pub fn sum<B: AsRef<[u8]>>(b: B) -> u8 { 0 }";
        let mixed = "pub fn a(x: &str) {} pub fn b(y: impl AsRef<str>) {}";
        let bad = "pub fn count(v: &Vec<u8>, s: &String) -> usize { 0 }";
        assert_eq!(borrowed_param_style(&model(google), "G-FLEXIBLE-REFS").verdict, Verdict::Pass);
        assert_eq!(borrowed_param_style(&model(google), "M-IMPL-ASREF").verdict, Verdict::Fail);
        assert_eq!(borrowed_param_style(&model(ms), "M-IMPL-ASREF").verdict, Verdict::Pass);
        assert_eq!(borrowed_param_style(&model(ms), "G-FLEXIBLE-REFS").verdict, Verdict::Pass);
        assert_eq!(borrowed_param_style(&model(mixed), "M-IMPL-ASREF").verdict, Verdict::Partial);
        let mutating = "pub fn set_once<T>(slot: &mut Option<T>, v: T) {} pub fn push(v: &mut Vec<u8>) {}";
        assert_eq!(borrowed_param_style(&model(mutating), "G-FLEXIBLE-REFS").verdict, Verdict::Pass);
        let r = borrowed_param_style(&model(bad), "G-FLEXIBLE-REFS");
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.evidence.len(), 2);
        assert_eq!(borrowed_param_style(&model("pub fn f(x: u8) {}"), "M-IMPL-ASREF").verdict, Verdict::Na);
        let g = borrowed_param_style(&model(google), "G-FLEXIBLE-REFS");
        assert_eq!(g.metrics["concrete_share"], serde_json::json!(1.0));
    }

    #[test]
    fn trait_impl_signatures_are_ignored() {
        let src = "pub struct S; impl std::str::FromStr for S { type Err = (); fn from_str(s: &str) -> Result<Self, ()> { todo!() } }";
        assert_eq!(borrowed_param_style(&model(src), "M-IMPL-ASREF").verdict, Verdict::Na);
    }

    #[test]
    fn into_params() {
        assert_eq!(impl_into_params(&model("pub fn f(s: impl Into<String>) {}")).verdict, Verdict::Fail);
        assert_eq!(impl_into_params(&model("pub fn f<S: Into<String>>(s: S) {}")).verdict, Verdict::Fail);
        assert_eq!(impl_into_params(&model("pub fn f(s: &str) {}")).verdict, Verdict::Pass);
    }

    #[test]
    fn getters() {
        let bad = "pub struct S { n: u8 } impl S { pub fn get_n(&self) -> u8 { self.n } }";
        let good = "pub struct S { n: u8 } impl S { pub fn n(&self) -> u8 { self.n } pub fn get_mut(&mut self) -> &mut u8 { &mut self.n } }";
        let lookup = "pub struct S; impl S { pub fn get_user(&self, id: u64) -> Option<u8> { None } pub fn len(&self) -> usize { 0 } }";
        assert_eq!(getter_no_get_prefix(&model(bad)).verdict, Verdict::Fail);
        assert_eq!(getter_no_get_prefix(&model(good)).verdict, Verdict::Pass);
        assert_eq!(getter_no_get_prefix(&model(lookup)).verdict, Verdict::Pass);
    }

    #[test]
    fn debug() {
        assert_eq!(public_types_debug(&model("#[derive(Debug)] pub struct A; pub struct B;")).verdict, Verdict::Fail);
        assert_eq!(public_types_debug(&model("pub struct A; impl std::fmt::Debug for A { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) } }")).verdict, Verdict::Pass);
        assert_eq!(public_types_debug(&model("struct Private;")).verdict, Verdict::Na);
        assert_eq!(public_types_debug(&model("mod inner { pub struct Hidden; }")).verdict, Verdict::Na);
        assert_eq!(public_types_debug(&model("mod inner { pub struct Shown; } pub use inner::Shown;")).verdict, Verdict::Fail);
    }

    #[test]
    fn generics_over_dyn() {
        assert_eq!(dyn_in_public_params(&model("pub trait T {} pub fn f(t: &dyn T) {}")).verdict, Verdict::Fail);
        assert_eq!(dyn_in_public_params(&model("pub trait T {} pub fn f(t: Box<dyn T>) {}")).verdict, Verdict::Fail);
        assert_eq!(dyn_in_public_params(&model("pub trait T {} pub fn f<X: T>(t: X) {} pub fn g(t: &impl T) {}")).verdict, Verdict::Pass);
        assert_eq!(dyn_in_public_params(&model("pub fn f(x: u8) {}")).verdict, Verdict::Na);
    }

    #[test]
    fn std_traits() {
        assert_eq!(std_trait_over_method(&model("pub struct C; impl C { pub fn from_str(s: &str) -> Option<C> { None } }")).verdict, Verdict::Fail);
        assert_eq!(std_trait_over_method(&model("pub struct C; impl C { pub fn new() -> Self { C } }")).verdict, Verdict::Fail);
        assert_eq!(std_trait_over_method(&model("#[derive(Default)] pub struct C; impl C { pub fn new() -> Self { C } }")).verdict, Verdict::Pass);
        assert_eq!(std_trait_over_method(&model("pub struct C; impl C { pub fn new(x: u8) -> Self { C } }")).verdict, Verdict::Na);
    }

    #[test]
    fn non_exhaustive() {
        let cfg = TaskConfig::library("growable_enums: [Category]");
        assert_eq!(public_enums_non_exhaustive(&model("pub enum Category { A, B, C }"), &cfg).verdict, Verdict::Fail);
        assert_eq!(public_enums_non_exhaustive(&model("#[non_exhaustive] pub enum Category { A, B, C }"), &cfg).verdict, Verdict::Pass);
        let auto = TaskConfig::library("growable_enums: auto");
        assert_eq!(public_enums_non_exhaustive(&model("pub enum ErrorKind { A, B, C } pub enum Color { R, G, B }"), &auto).verdict, Verdict::Fail);
        assert_eq!(public_enums_non_exhaustive(&model("pub enum ErrorKind { A, B }"), &auto).verdict, Verdict::Na);
    }

    #[test]
    fn leaks() {
        let cfg = TaskConfig::library("external_crates: [url, serde_json]");
        let leak = "use url::Url; pub fn parse(s: &str) -> Result<Url, url::ParseError> { todo!() }";
        let r = external_types_in_public_api(&model(leak), &cfg);
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.evidence.len(), 2, "{:?}", r.evidence);
        let clean = "use url::Url; pub struct E { reason: String } fn p(s: &str) -> Url { todo!() } pub fn parse(s: &str) -> Result<String, E> { todo!() }";
        assert_eq!(external_types_in_public_api(&model(clean), &cfg).verdict, Verdict::Pass);
        let variant = "pub enum E { Json(serde_json::Error) } pub fn f() -> Result<(), E> { Ok(()) }";
        assert_eq!(external_types_in_public_api(&model(variant), &cfg).verdict, Verdict::Fail);
        let gated = "#[cfg(feature = \"url\")] pub fn as_url(s: &str) -> url::Url { todo!() }";
        assert_eq!(external_types_in_public_api(&model(gated), &cfg).verdict, Verdict::Pass);
    }
}
