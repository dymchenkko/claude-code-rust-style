//! Error-type detectors: G-ERR-COPY, M-ERRORS-CANONICAL-STRUCTS, C-GOOD-ERR.

use std::collections::BTreeMap;

use crate::config::TaskConfig;
use crate::model::{type_name, Model, TypeDef, TypeKind};
use crate::report::{ev, Evidence, RuleResult, Verdict};
use crate::types::{classify_err, mentions, paths_in, result_err, show, ErrTy};

/// The crate's error types: E of any public `Result<_, E>`, types implementing
/// `std::error::Error` (or deriving thiserror's `Error`), and `FromStr::Err` types.
/// Maps type name to why it counts as an error type.
pub fn error_types(model: &Model) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for f in model.public_fns() {
        if let Some(ret) = f.return_type()
            && let Some(ErrTy::Local(name)) = result_err(ret, model)
        {
            out.entry(name).or_insert_with(|| format!("returned by {}", f.name));
        }
    }
    for i in &model.impls {
        let is_error_impl = i.trait_name.as_deref() == Some("Error") && i.trait_path.as_deref().is_none_or(|p| !p.contains("serde"));
        if is_error_impl && model.type_def(&i.self_name).is_some() {
            out.entry(i.self_name.clone()).or_insert_with(|| "implements Error".into());
        }
        if i.trait_name.as_deref() == Some("FromStr") {
            for (name, ty) in &i.assoc_types {
                if name == "Err"
                    && let ErrTy::Local(e) = classify_err(ty, model)
                {
                    out.entry(e).or_insert_with(|| "FromStr::Err".into());
                }
            }
        }
    }
    for t in &model.types {
        if t.derives.iter().any(|d| d == "Error") {
            out.entry(t.name.clone()).or_insert_with(|| "derives Error".into());
        }
    }
    out
}

fn all_field_types(t: &TypeDef) -> Vec<&syn::Type> {
    t.fields.iter().map(|f| &f.ty).chain(t.variants.iter().flat_map(|(_, tys)| tys.iter())).collect()
}

/// A field that wraps an upstream (non-local) error or a boxed trait object makes `Copy`
/// impossible, so Google's "whenever possible" does not apply.
/// Nested local types are followed, so an error holding a local enum that wraps
/// `io::Error` counts too.
fn wrapped_upstream_error(t: &TypeDef, model: &Model) -> Option<String> {
    fn walk(t: &TypeDef, model: &Model, seen: &mut Vec<String>) -> Option<String> {
        if seen.contains(&t.name) {
            return None;
        }
        seen.push(t.name.clone());
        for ty in all_field_types(t) {
            if !crate::types::dyn_traits(ty).is_empty() {
                return Some(show(ty));
            }
            for (full, last) in paths_in(ty) {
                match model.type_def(&last) {
                    Some(inner) => {
                        if let Some(found) = walk(inner, model, seen) {
                            return Some(found);
                        }
                    }
                    None if last.ends_with("Error") => return Some(full),
                    None => {}
                }
            }
        }
        None
    }
    walk(t, model, &mut Vec::new())
}

fn only_text_non_copy(t: &TypeDef) -> bool {
    let fields = non_copy_fields(t);
    !fields.is_empty() && fields.iter().all(|f| f == "String" || f == "Option<String>")
}

fn non_copy_fields(t: &TypeDef) -> Vec<String> {
    const NON_COPY: &[&str] = &["String", "Vec", "Box", "Backtrace", "HashMap", "BTreeMap", "PathBuf", "Arc", "Rc"];
    all_field_types(t).into_iter().filter(|ty| !mentions(ty, NON_COPY).is_empty()).map(show).collect()
}

/// When `cfg.err_copy_text_required` is true, the task prompt requires errors to carry text
/// (e.g. "tell the caller which key"), so an error whose only non-Copy fields are `String`s
/// counts as infeasible: Google's own example of when Copy is not possible.
pub fn err_derives_copy(model: &Model, cfg: &TaskConfig) -> RuleResult {
    let errors = error_types(model);
    if errors.is_empty() {
        return RuleResult::na("no error types");
    }
    let text_required = cfg.detector_config.get("err_copy_text_required").and_then(serde_yaml::Value::as_bool).unwrap_or(false);
    let (mut pass, mut fail, mut infeasible) = (0, 0, 0);
    let mut evidence = Vec::new();
    for name in errors.keys() {
        let Some(t) = model.type_def(name) else { continue };
        if model.derives_or_impls(name, "Copy") {
            pass += 1;
            evidence.push(ev(&t.file, t.line, format!("{name} is Copy")));
        } else if text_required && only_text_non_copy(t) {
            infeasible += 1;
            evidence.push(ev(&t.file, t.line, format!("{name} carries required text; Copy not possible")));
        } else if let Some(upstream) = wrapped_upstream_error(t, model) {
            infeasible += 1;
            evidence.push(ev(&t.file, t.line, format!("{name} wraps {upstream}; Copy not possible")));
        } else {
            fail += 1;
            let fields = non_copy_fields(t);
            let why = if fields.is_empty() { "no Copy derive".to_string() } else { format!("non-Copy fields: {}", fields.join(", ")) };
            evidence.push(ev(&t.file, t.line, format!("{name} is not Copy ({why})")));
        }
    }
    let verdict = if fail > 0 {
        Verdict::Fail
    } else if pass > 0 {
        Verdict::Pass
    } else {
        Verdict::Na
    };
    RuleResult::new(verdict).with_evidence(evidence).metric("copy", pass).metric("not_copy", fail).metric("infeasible", infeasible)
}

pub fn err_canonical_struct(model: &Model) -> RuleResult {
    let errors = error_types(model);
    if errors.is_empty() {
        return RuleResult::na("no error types");
    }
    let mut evidence = Vec::new();
    let (mut pass, mut partial, mut fail) = (0, 0, 0);
    let (mut with_backtrace, mut pub_kind, mut with_helpers) = (0, 0, 0);
    for name in errors.keys() {
        let Some(t) = model.type_def(name) else { continue };
        if t.kind == TypeKind::Enum {
            fail += 1;
            evidence.push(ev(&t.file, t.line, format!("{name} is a public enum, not a struct")));
            continue;
        }
        let backtrace = all_field_types(t).iter().any(|ty| !mentions(ty, &["Backtrace"]).is_empty());
        let kind_enum_public = t.fields.iter().filter_map(|f| type_name(&f.ty)).any(|n| model.type_def(&n).is_some_and(|k| k.kind == TypeKind::Enum && k.reachable));
        let helpers = model.inherent_fns(name).any(|f| f.is_pub && f.has_receiver());
        with_backtrace += usize::from(backtrace);
        pub_kind += usize::from(kind_enum_public);
        with_helpers += usize::from(helpers);
        let mut notes = vec![if backtrace { "has Backtrace" } else { "no Backtrace" }];
        if kind_enum_public {
            notes.push("exposes its kind enum publicly");
        }
        if !helpers {
            notes.push("no helper methods");
        }
        if backtrace && !kind_enum_public {
            pass += 1;
        } else {
            partial += 1;
        }
        evidence.push(ev(&t.file, t.line, format!("{name}: struct, {}", notes.join(", "))));
    }
    let verdict = if fail > 0 {
        Verdict::Fail
    } else if partial > 0 {
        Verdict::Partial
    } else if pass > 0 {
        Verdict::Pass
    } else {
        Verdict::Na
    };
    RuleResult::new(verdict)
        .with_evidence(evidence)
        .metric("error_types", errors.len())
        .metric("enums", fail)
        .metric("with_backtrace", with_backtrace)
        .metric("public_kind_enum", pub_kind)
        .metric("with_helpers", with_helpers)
}

pub fn error_impls_std_error(model: &Model) -> RuleResult {
    let errors = error_types(model);
    let mut evidence: Vec<Evidence> = Vec::new();
    let mut bad = 0;
    let mut checked = 0;
    for name in errors.keys() {
        let Some(t) = model.type_def(name) else { continue };
        checked += 1;
        let thiserror = t.derives.iter().any(|d| d == "Error");
        let error_impl = thiserror || model.has_trait_impl(name, "Error");
        let display = thiserror || model.has_trait_impl(name, "Display");
        let not_send_sync: Vec<String> = all_field_types(t).into_iter().filter(|ty| !mentions(ty, &["Rc", "RefCell", "Cell"]).is_empty() || matches!(ty, syn::Type::Ptr(_))).map(show).collect();
        let mut problems = Vec::new();
        if !error_impl {
            problems.push("does not implement std::error::Error".to_string());
        }
        if !display {
            problems.push("does not implement Display".to_string());
        }
        if !not_send_sync.is_empty() {
            problems.push(format!("not Send + Sync ({})", not_send_sync.join(", ")));
        }
        if problems.is_empty() {
            evidence.push(ev(&t.file, t.line, format!("{name} implements Error and Display")));
        } else {
            bad += 1;
            evidence.push(ev(&t.file, t.line, format!("{name} {}", problems.join("; "))));
        }
    }
    for f in model.public_fns() {
        let Some(ret) = f.return_type() else { continue };
        let problem = match result_err(ret, model) {
            Some(ErrTy::Unit) => Some("uses () as its error type"),
            Some(ErrTy::Text) => Some("uses a string as its error type"),
            Some(ErrTy::BoxDyn) => Some("uses Box<dyn Error> as its error type"),
            Some(ErrTy::Other(p)) if p.contains("anyhow") || p.contains("eyre") => Some("exposes an application error type"),
            _ => None,
        };
        if let Some(problem) = problem {
            checked += 1;
            bad += 1;
            evidence.push(ev(&f.file, f.line, format!("{} {problem}", f.name)));
        }
    }
    if checked == 0 {
        return RuleResult::na("no error types");
    }
    RuleResult::new(if bad == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("checked", checked).metric("bad", bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::model;

    fn err_derives_copy_default(m: &Model) -> RuleResult {
        err_derives_copy(m, &TaskConfig::library("{}"))
    }

    const GOOGLE: &str = r#"
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[non_exhaustive]
        pub enum ErrorKind { Empty, Bad }
        #[derive(Debug, Clone, Copy)]
        pub struct ParseError { offset: usize, kind: ErrorKind }
        impl ParseError { pub fn kind(&self) -> ErrorKind { self.kind } }
        impl std::fmt::Display for ParseError { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) } }
        impl std::error::Error for ParseError {}
        pub fn parse(s: &str) -> Result<u8, ParseError> { todo!() }
    "#;

    const MICROSOFT: &str = r#"
        use std::backtrace::Backtrace;
        #[derive(Debug)]
        pub(crate) enum ErrorKind { Empty, Bad }
        #[derive(Debug)]
        pub struct ParseError { kind: ErrorKind, backtrace: Backtrace }
        impl ParseError { pub fn is_empty(&self) -> bool { true } }
        impl std::fmt::Display for ParseError { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) } }
        impl std::error::Error for ParseError {}
        pub fn parse(s: &str) -> Result<u8, ParseError> { todo!() }
    "#;

    const ENUM_ERROR: &str = r#"
        #[derive(Debug, Clone, PartialEq)]
        pub enum ParseError { Empty, Bad(String) }
        pub fn parse(s: &str) -> Result<u8, ParseError> { todo!() }
    "#;

    #[test]
    fn copy_rule() {
        assert_eq!(err_derives_copy_default(&model(GOOGLE)).verdict, Verdict::Pass);
        assert_eq!(err_derives_copy_default(&model(MICROSOFT)).verdict, Verdict::Fail);
        let r = err_derives_copy_default(&model(ENUM_ERROR));
        assert_eq!(r.verdict, Verdict::Fail);
        assert!(r.evidence[0].message.contains("String"), "{:?}", r.evidence);
        assert_eq!(err_derives_copy_default(&model("pub fn f() -> u8 { 1 }")).verdict, Verdict::Na);
    }

    #[test]
    fn copy_rule_infeasible_when_wrapping_upstream_error() {
        let src = r#"
            #[derive(Debug)]
            pub enum LoadError { Io(std::io::Error), Corrupt }
            pub fn load() -> Result<(), LoadError> { todo!() }
        "#;
        let r = err_derives_copy_default(&model(src));
        assert_eq!(r.verdict, Verdict::Na, "{:?}", r.evidence);
        let nested = r#"
            pub enum FailureKind { Timeout, Fetch(other::FetchError) }
            #[derive(Debug)]
            pub struct FetchFailure { attempts: u32, kind: FailureKind }
            pub fn f() -> Result<(), FetchFailure> { todo!() }
        "#;
        assert_eq!(err_derives_copy_default(&model(nested)).verdict, Verdict::Na);
        let keyed = "#[derive(Debug)] pub struct MissingKey { key: String } pub fn f() -> Result<(), MissingKey> { todo!() }";
        assert_eq!(err_derives_copy_default(&model(keyed)).verdict, Verdict::Fail);
        let declared = TaskConfig::library("err_copy_text_required: true");
        assert_eq!(err_derives_copy(&model(keyed), &declared).verdict, Verdict::Na);
    }

    #[test]
    fn canonical_struct_rule() {
        assert_eq!(err_canonical_struct(&model(MICROSOFT)).verdict, Verdict::Pass);
        let g = err_canonical_struct(&model(GOOGLE));
        assert_eq!(g.verdict, Verdict::Partial, "{:?}", g.evidence);
        assert_eq!(err_canonical_struct(&model(ENUM_ERROR)).verdict, Verdict::Fail);
    }

    #[test]
    fn error_types_found_via_impls_and_from_str() {
        let src = r#"
            pub struct Color;
            #[derive(Debug)] pub struct ColorError;
            impl std::str::FromStr for Color { type Err = ColorError; fn from_str(s: &str) -> Result<Self, Self::Err> { todo!() } }
        "#;
        assert!(error_types(&model(src)).contains_key("ColorError"));
    }

    #[test]
    fn std_error_rule() {
        assert_eq!(error_impls_std_error(&model(GOOGLE)).verdict, Verdict::Pass);
        assert_eq!(error_impls_std_error(&model(ENUM_ERROR)).verdict, Verdict::Fail);
        assert_eq!(error_impls_std_error(&model("pub fn f() -> Result<(), ()> { Ok(()) }")).verdict, Verdict::Fail);
        assert_eq!(error_impls_std_error(&model("pub fn f() -> Result<(), String> { Ok(()) }")).verdict, Verdict::Fail);
        assert_eq!(error_impls_std_error(&model("pub fn f() -> std::io::Result<()> { Ok(()) }")).verdict, Verdict::Na);
        let thiserror = r#"
            #[derive(Debug, thiserror::Error)]
            pub enum E { #[error("bad")] Bad }
            pub fn f() -> Result<(), E> { Ok(()) }
        "#;
        assert_eq!(error_impls_std_error(&model(thiserror)).verdict, Verdict::Pass);
    }
}
