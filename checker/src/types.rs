//! Helpers for inspecting `syn::Type`s.

use quote::ToTokens;
use syn::visit::Visit;

use crate::model::{type_name, Model};

/// Compact text of a type, e.g. `Arc<Mutex<Inner>>`.
pub fn show(ty: &syn::Type) -> String {
    ty.to_token_stream().to_string().replace(' ', "").replace(",", ", ")
}

/// Every path in a type, as (full path, last segment).
pub fn paths_in(ty: &syn::Type) -> Vec<(String, String)> {
    struct V(Vec<(String, String)>);
    impl<'a> Visit<'a> for V {
        fn visit_path(&mut self, p: &'a syn::Path) {
            let full = p.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>().join("::");
            let last = p.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
            self.0.push((full, last));
            syn::visit::visit_path(self, p);
        }
    }
    let mut v = V(Vec::new());
    v.visit_type(ty);
    v.0
}

/// Last segments in `ty` that are one of `names`.
pub fn mentions(ty: &syn::Type, names: &[&str]) -> Vec<String> {
    paths_in(ty).into_iter().map(|(_, last)| last).filter(|l| names.contains(&l.as_str())).collect()
}

/// Generic type arguments of the outermost path type, e.g. `Result<T, E>` -> [T, E].
pub fn generic_args(ty: &syn::Type) -> Vec<&syn::Type> {
    let syn::Type::Path(p) = ty else { return Vec::new() };
    let Some(seg) = p.path.segments.last() else { return Vec::new() };
    let syn::PathArguments::AngleBracketed(a) = &seg.arguments else { return Vec::new() };
    a.args
        .iter()
        .filter_map(|g| match g {
            syn::GenericArgument::Type(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// Trait names used as `dyn Trait` anywhere in the type.
pub fn dyn_traits(ty: &syn::Type) -> Vec<String> {
    struct V(Vec<String>);
    impl<'a> Visit<'a> for V {
        fn visit_type_trait_object(&mut self, t: &'a syn::TypeTraitObject) {
            for b in &t.bounds {
                if let syn::TypeParamBound::Trait(tb) = b
                    && let Some(seg) = tb.path.segments.last()
                {
                    self.0.push(seg.ident.to_string());
                }
            }
            syn::visit::visit_type_trait_object(self, t);
        }
    }
    let mut v = V(Vec::new());
    v.visit_type(ty);
    v.0
}

/// How the error half of a `Result` return type resolves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrTy {
    /// A type defined in this crate.
    Local(String),
    /// `()`.
    Unit,
    /// `String` or `&str`.
    Text,
    /// `Box<dyn Error ...>`.
    BoxDyn,
    /// Anything else (std or third-party), with its path.
    Other(String),
}

/// The error type of a `Result`-returning type, following local `type Result<T> = ...` aliases.
pub fn result_err(ty: &syn::Type, model: &Model) -> Option<ErrTy> {
    let syn::Type::Path(p) = ty else { return None };
    let seg = p.path.segments.last()?;
    if seg.ident != "Result" {
        // A local alias with another name, e.g. `type ParseResult<T> = Result<T, ParseError>`.
        let alias = model.aliases.get(&seg.ident.to_string())?;
        return result_err(alias, model);
    }
    let args = generic_args(ty);
    if args.len() >= 2 {
        return Some(classify_err(args[1], model));
    }
    let qualified = p.path.segments.len() > 1;
    if !qualified && let Some(alias) = model.aliases.get("Result") {
        let a = generic_args(alias);
        if a.len() >= 2 {
            return Some(classify_err(a[1], model));
        }
    }
    // `io::Result<T>`, `fmt::Result` and friends.
    let path = p.path.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>();
    Some(ErrTy::Other(format!("{}::Error", path[..path.len().saturating_sub(1)].join("::"))))
}

pub fn classify_err(ty: &syn::Type, model: &Model) -> ErrTy {
    match ty {
        syn::Type::Tuple(t) if t.elems.is_empty() => ErrTy::Unit,
        syn::Type::Reference(r) if type_name(&r.elem).as_deref() == Some("str") => ErrTy::Text,
        _ => {
            let name = type_name(ty).unwrap_or_default();
            if name == "String" {
                ErrTy::Text
            } else if name == "Box" && generic_args(ty).first().is_some_and(|a| !dyn_traits(a).is_empty()) {
                ErrTy::BoxDyn
            } else if model.type_def(&name).is_some() && path_len(ty) <= 2 {
                ErrTy::Local(name)
            } else {
                ErrTy::Other(show(ty))
            }
        }
    }
}

fn path_len(ty: &syn::Type) -> usize {
    match ty {
        syn::Type::Path(p) => {
            let segs: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
            // `crate::Error` / `self::Error` / `super::Error` count as local.
            segs.iter().filter(|s| !["crate", "self", "super"].contains(&s.as_str())).count()
        }
        _ => 0,
    }
}

/// Bounds on a generic parameter named `ident`, from the parameter list and where clause.
pub fn bounds_of<'a>(generics: &'a syn::Generics, ident: &str) -> Vec<&'a syn::TraitBound> {
    let mut out = Vec::new();
    for p in &generics.params {
        if let syn::GenericParam::Type(tp) = p
            && tp.ident == ident
        {
            out.extend(tp.bounds.iter().filter_map(trait_bound));
        }
    }
    if let Some(w) = &generics.where_clause {
        for pred in &w.predicates {
            if let syn::WherePredicate::Type(pt) = pred
                && type_name(&pt.bounded_ty).as_deref() == Some(ident)
            {
                out.extend(pt.bounds.iter().filter_map(trait_bound));
            }
        }
    }
    out
}

fn trait_bound(b: &syn::TypeParamBound) -> Option<&syn::TraitBound> {
    match b {
        syn::TypeParamBound::Trait(t) => Some(t),
        _ => None,
    }
}

/// The trait bounds a parameter type stands for: `impl A + B` directly, or a generic `T` bounded
/// in the signature's generics.
pub fn param_bounds<'a>(ty: &'a syn::Type, generics: &'a syn::Generics) -> Vec<&'a syn::TraitBound> {
    match ty {
        syn::Type::ImplTrait(it) => it.bounds.iter().filter_map(trait_bound).collect(),
        syn::Type::Reference(r) => param_bounds(&r.elem, generics),
        syn::Type::Path(p) if p.path.segments.len() == 1 && generics.params.iter().any(|g| matches!(g, syn::GenericParam::Type(tp) if tp.ident == p.path.segments[0].ident)) => {
            bounds_of(generics, &p.path.segments[0].ident.to_string())
        }
        _ => Vec::new(),
    }
}

/// For a bound like `AsRef<str>`, returns ("AsRef", Some("str")).
pub fn bound_parts(b: &syn::TraitBound) -> (String, Option<String>) {
    let Some(seg) = b.path.segments.last() else { return (String::new(), None) };
    let arg = match &seg.arguments {
        syn::PathArguments::AngleBracketed(a) => a.args.iter().find_map(|g| match g {
            syn::GenericArgument::Type(t) => Some(show(t)),
            _ => None,
        }),
        _ => None,
    };
    (seg.ident.to_string(), arg)
}

/// True if the type is (a reference to) a closure-like parameter: `impl Fn*`, `F: Fn*`, `&dyn Fn*`.
pub fn is_closure_param(ty: &syn::Type, generics: &syn::Generics) -> bool {
    let fn_traits = ["Fn", "FnMut", "FnOnce"];
    param_bounds(ty, generics).iter().any(|b| fn_traits.contains(&bound_parts(b).0.as_str()))
        || dyn_traits(ty).iter().any(|t| fn_traits.contains(&t.as_str()))
}

/// Does the type syntactically name the type parameter `Self` / the given name?
pub fn is_self_like(ty: &syn::Type, self_name: &str) -> bool {
    match ty {
        syn::Type::Reference(r) => is_self_like(&r.elem, self_name),
        _ => matches!(type_name(ty).as_deref(), Some(n) if n == "Self" || n == self_name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ty(s: &str) -> syn::Type {
        syn::parse_str(s).expect("type")
    }

    #[test]
    fn finds_dyn_traits_and_mentions() {
        assert_eq!(dyn_traits(&ty("Box<dyn Store + Send>")), vec!["Store", "Send"]);
        assert_eq!(mentions(&ty("Arc<Mutex<Inner>>"), &["Arc", "Rc"]), vec!["Arc"]);
        assert!(mentions(&ty("Vec<u8>"), &["Arc"]).is_empty());
    }

    #[test]
    fn classifies_result_errors() {
        let model = Model::from_sources(vec![("src/lib.rs".into(), "pub struct MyError; type Result<T> = std::result::Result<T, MyError>;".into())]).expect("model");
        assert_eq!(result_err(&ty("Result<u8, MyError>"), &model), Some(ErrTy::Local("MyError".into())));
        assert_eq!(result_err(&ty("Result<u8>"), &model), Some(ErrTy::Local("MyError".into())));
        assert_eq!(result_err(&ty("Result<u8, ()>"), &model), Some(ErrTy::Unit));
        assert_eq!(result_err(&ty("Result<u8, String>"), &model), Some(ErrTy::Text));
        assert_eq!(result_err(&ty("Result<u8, Box<dyn std::error::Error>>"), &model), Some(ErrTy::BoxDyn));
        assert_eq!(result_err(&ty("io::Result<u8>"), &model), Some(ErrTy::Other("io::Error".into())));
        assert_eq!(result_err(&ty("Option<u8>"), &model), None);
    }
}
