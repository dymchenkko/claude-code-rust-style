//! A simplified model of a crate's source: items, impls, functions, and events
//! (unwrap calls, unsafe blocks, Rc/Arc mentions), with test code excluded.
//!
//! Approximations (documented in checker/README.md):
//! - Only `src/` is read. `tests/`, `examples/`, `benches/` and `build.rs` are ignored.
//! - An item is part of the public API if it is `pub` and every enclosing module is `pub`,
//!   or if its name appears in any `pub use`. Re-export resolution is by name only.
//! - Names are resolved by their last path segment; two local types with the same name in
//!   different modules are treated as one.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

use proc_macro2::Span;
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::Visit;

/// One parsed source file.
#[derive(Debug)]
pub struct SourceFile {
    /// Path relative to the crate root, with `/` separators.
    pub rel: String,
    /// Raw text (needed for comments, which syn drops).
    pub lines: Vec<String>,
    pub ast: syn::File,
    /// Module path of the file (`[]` for the crate root).
    pub module: Vec<String>,
    /// True for binary roots (`src/main.rs`, `src/bin/*`); their items are never public API.
    pub is_bin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeKind {
    Struct,
    Enum,
}

#[derive(Debug, Clone)]
pub struct FieldDef {
    pub name: Option<String>,
    pub ty: syn::Type,
    pub is_pub: bool,
}

#[derive(Debug, Clone)]
pub struct TypeDef {
    pub name: String,
    pub kind: TypeKind,
    pub is_pub: bool,
    /// Public API (pub and reachable), filled in after collection.
    pub reachable: bool,
    pub file: String,
    pub line: usize,
    pub derives: Vec<String>,
    pub non_exhaustive: bool,
    pub cfg_feature: bool,
    pub fields: Vec<FieldDef>,
    /// Enum variants (name, field types).
    pub variants: Vec<(String, Vec<syn::Type>)>,
    pub module: Vec<String>,
    ancestors_pub: bool,
}

#[derive(Debug, Clone)]
pub struct FnDef {
    pub name: String,
    pub sig: syn::Signature,
    pub is_pub: bool,
    pub reachable: bool,
    /// Name of the `Self` type for methods and associated functions.
    pub self_type: Option<String>,
    /// Last segment of the trait for functions inside `impl Trait for T`.
    pub trait_impl: Option<String>,
    pub in_trait_def: bool,
    pub file: String,
    pub line: usize,
    pub body: Option<syn::Block>,
    pub docs: String,
    pub cfg_feature: bool,
    ancestors_pub: bool,
}

impl FnDef {
    pub fn has_receiver(&self) -> bool {
        matches!(self.sig.inputs.first(), Some(syn::FnArg::Receiver(_)))
    }

    /// Non-receiver parameters as (name, type).
    pub fn params(&self) -> Vec<(String, &syn::Type)> {
        self.sig
            .inputs
            .iter()
            .filter_map(|arg| match arg {
                syn::FnArg::Typed(pt) => Some((pt.pat.to_token_stream().to_string(), pt.ty.as_ref())),
                syn::FnArg::Receiver(_) => None,
            })
            .collect()
    }

    pub fn return_type(&self) -> Option<&syn::Type> {
        match &self.sig.output {
            syn::ReturnType::Default => None,
            syn::ReturnType::Type(_, ty) => Some(ty),
        }
    }

    /// Is this an API surface whose signature the author chose (not fixed by a trait)?
    pub fn is_free_signature(&self) -> bool {
        self.trait_impl.is_none() && !self.in_trait_def
    }
}

#[derive(Debug, Clone)]
pub struct ImplDef {
    pub self_name: String,
    pub trait_name: Option<String>,
    pub trait_path: Option<String>,
    pub is_unsafe: bool,
    pub assoc_types: Vec<(String, syn::Type)>,
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct UnsafeSite {
    pub file: String,
    pub line: usize,
    /// "block", "impl" or "fn".
    pub kind: &'static str,
    pub documented: bool,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct Located {
    pub file: String,
    pub line: usize,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct UseDef {
    pub is_pub: bool,
    /// (full path, local name) for every name the use brings in; globs end in "*".
    pub entries: Vec<(Vec<String>, String)>,
    pub file: String,
    pub line: usize,
    pub cfg_feature: bool,
}

#[derive(Debug, Clone)]
pub struct ModDef {
    pub path: Vec<String>,
    pub is_pub: bool,
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Default)]
pub struct Model {
    pub files: Vec<SourceFile>,
    pub types: Vec<TypeDef>,
    pub fns: Vec<FnDef>,
    pub impls: Vec<ImplDef>,
    pub uses: Vec<UseDef>,
    pub mods: Vec<ModDef>,
    pub aliases: HashMap<String, syn::Type>,
    pub macros: Vec<Located>,
    pub unwraps: Vec<Located>,
    pub unsafe_sites: Vec<UnsafeSite>,
    pub rc_arc: Vec<Located>,
    /// Names appearing in any `pub use` (re-exported items).
    pub pub_use_names: HashSet<String>,
}

pub fn line_of(span: Span) -> usize {
    span.start().line
}

// ---------------------------------------------------------------- attribute helpers

fn attr_tokens(attr: &syn::Attribute) -> String {
    attr.meta.to_token_stream().to_string()
}

/// `#[cfg(test)]`, `#[test]`, `#[tokio::test]` and friends.
pub fn is_test_attrs(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        let last = a.path().segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        if last == "test" {
            return true;
        }
        if a.path().is_ident("cfg") {
            let t = attr_tokens(a);
            return t.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "test");
        }
        false
    })
}

fn is_cfg_feature(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| (a.path().is_ident("cfg") || a.path().is_ident("cfg_attr")) && attr_tokens(a).contains("feature"))
}

pub fn derives(attrs: &[syn::Attribute]) -> Vec<String> {
    let mut out = Vec::new();
    for a in attrs.iter().filter(|a| a.path().is_ident("derive")) {
        let _ = a.parse_nested_meta(|meta| {
            if let Some(seg) = meta.path.segments.last() {
                out.push(seg.ident.to_string());
            }
            Ok(())
        });
    }
    out
}

fn has_attr(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|a| a.path().is_ident(name))
}

pub fn docs(attrs: &[syn::Attribute]) -> String {
    let mut out = String::new();
    for a in attrs.iter().filter(|a| a.path().is_ident("doc")) {
        if let syn::Meta::NameValue(nv) = &a.meta
            && let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) = &nv.value
        {
            out.push_str(&s.value());
            out.push('\n');
        }
    }
    out
}

/// Last path segment of a type, e.g. `std::sync::Arc<T>` -> "Arc"; references are looked through.
pub fn type_name(ty: &syn::Type) -> Option<String> {
    match ty {
        syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        syn::Type::Reference(r) => type_name(&r.elem),
        syn::Type::Paren(p) => type_name(&p.elem),
        syn::Type::Group(g) => type_name(&g.elem),
        _ => None,
    }
}

// ---------------------------------------------------------------- loading

impl Model {
    /// Loads `src/` of the crate at `root`, skipping files in `excluded` (relative paths).
    pub fn load(root: &Path, excluded: &[String]) -> Result<Self, String> {
        let src = root.join("src");
        let mut paths = Vec::new();
        collect_rs(&src, &mut paths).map_err(|e| format!("reading {}: {e}", src.display()))?;
        paths.sort();
        let mut sources = Vec::new();
        for p in paths {
            let rel = p.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
            if excluded.iter().any(|x| x.trim_start_matches("./") == rel) {
                continue;
            }
            let text = fs::read_to_string(&p).map_err(|e| format!("reading {rel}: {e}"))?;
            sources.push((rel, text));
        }
        Self::from_sources(sources)
    }

    /// Builds a model from (relative path, text) pairs. Used by unit tests.
    pub fn from_sources(sources: Vec<(String, String)>) -> Result<Self, String> {
        let mut files = Vec::new();
        for (rel, text) in sources {
            let ast = syn::parse_file(&text).map_err(|e| format!("{rel}:{}: parse error: {e}", line_of(e.span())))?;
            let (module, is_bin) = module_of(&rel);
            files.push(SourceFile { lines: text.lines().map(str::to_string).collect(), rel, ast, module, is_bin });
        }

        // Out-of-line `mod x;` declarations: visibility and test-ness of file modules.
        let mut decls: HashMap<Vec<String>, (bool, bool)> = HashMap::new();
        for f in &files {
            collect_mod_decls(&f.ast.items, &f.module, &mut decls);
        }

        let mut model = Model::default();
        for f in &files {
            // A file module inherits test-ness and visibility from its chain of declarations.
            let mut in_test = false;
            let mut ancestors_pub = !f.is_bin;
            for i in 1..=f.module.len() {
                match decls.get(&f.module[..i]) {
                    Some(&(is_pub, is_test)) => {
                        in_test |= is_test;
                        ancestors_pub &= is_pub;
                    }
                    None => ancestors_pub = false,
                }
            }
            if in_test {
                continue;
            }
            let mut c = Collector {
                model: &mut model,
                file: f,
                module: f.module.clone(),
                ancestors_pub,
                impl_ctx: None,
                in_trait_def: false,
            };
            for item in &f.ast.items {
                c.item(item);
            }
        }
        model.files = files;
        model.resolve_reachability();
        Ok(model)
    }

    fn resolve_reachability(&mut self) {
        let mut names = HashSet::new();
        for u in self.uses.iter().filter(|u| u.is_pub) {
            for (path, local) in &u.entries {
                if path.last().map(String::as_str) != Some("*") {
                    names.insert(local.clone());
                }
            }
        }
        self.pub_use_names = names;
        for t in &mut self.types {
            t.reachable = t.is_pub && (t.ancestors_pub || self.pub_use_names.contains(&t.name));
        }
        let reachable_types: HashSet<String> = self.types.iter().filter(|t| t.reachable).map(|t| t.name.clone()).collect();
        for f in &mut self.fns {
            f.reachable = match &f.self_type {
                None => f.is_pub && (f.ancestors_pub || self.pub_use_names.contains(&f.name)),
                // Trait impl methods are as visible as the type; inherent ones need `pub` too.
                Some(t) => reachable_types.contains(t) && (f.is_pub || f.trait_impl.is_some() || f.in_trait_def),
            };
        }
    }

    pub fn type_def(&self, name: &str) -> Option<&TypeDef> {
        self.types.iter().find(|t| t.name == name)
    }

    pub fn has_trait_impl(&self, self_name: &str, trait_name: &str) -> bool {
        self.impls.iter().any(|i| i.self_name == self_name && i.trait_name.as_deref() == Some(trait_name))
    }

    pub fn derives_or_impls(&self, self_name: &str, trait_name: &str) -> bool {
        self.type_def(self_name).is_some_and(|t| t.derives.iter().any(|d| d == trait_name)) || self.has_trait_impl(self_name, trait_name)
    }

    /// Inherent methods and associated functions of `self_name`.
    pub fn inherent_fns<'a>(&'a self, self_name: &'a str) -> impl Iterator<Item = &'a FnDef> + 'a {
        self.fns.iter().filter(move |f| f.self_type.as_deref() == Some(self_name) && f.trait_impl.is_none() && !f.in_trait_def)
    }

    /// Public functions whose signatures the author chose.
    pub fn public_fns(&self) -> impl Iterator<Item = &FnDef> {
        self.fns.iter().filter(|f| f.reachable && f.is_free_signature())
    }

    /// Functions whose signatures the author chose, public or not.
    pub fn authored_fns(&self) -> impl Iterator<Item = &FnDef> {
        self.fns.iter().filter(|f| f.is_free_signature())
    }

    /// True if the crate has any library code (not just binaries).
    pub fn has_library(&self) -> bool {
        self.files.iter().any(|f| !f.is_bin)
    }

    pub fn file_lines(&self, rel: &str) -> &[String] {
        self.files.iter().find(|f| f.rel == rel).map(|f| f.lines.as_slice()).unwrap_or(&[])
    }

    /// Local names brought into scope from the given external crates (`use url::Url;` -> "Url").
    pub fn imported_from(&self, crates: &[String]) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for u in &self.uses {
            for (path, local) in &u.entries {
                if path.first().is_some_and(|c| crates.contains(c)) && local != "*" && local != "self" {
                    out.insert(local.clone(), path.join("::"));
                }
            }
        }
        out
    }

    /// Names of local types whose definitions exist in the model.
    pub fn local_type_names(&self) -> BTreeSet<String> {
        self.types.iter().map(|t| t.name.clone()).collect()
    }
}

fn collect_rs(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let p = entry?.path();
        if p.is_dir() {
            collect_rs(&p, out)?;
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
    Ok(())
}

/// Module path for a file under `src/`, and whether it is a binary root's tree.
fn module_of(rel: &str) -> (Vec<String>, bool) {
    let inner = rel.strip_prefix("src/").unwrap_or(rel);
    if inner == "main.rs" || inner.starts_with("bin/") {
        return (vec![format!("<bin:{inner}>")], true);
    }
    if inner == "lib.rs" {
        return (Vec::new(), false);
    }
    let mut parts: Vec<String> = inner.trim_end_matches(".rs").split('/').map(str::to_string).collect();
    if parts.last().is_some_and(|p| p == "mod") {
        parts.pop();
    }
    (parts, false)
}

fn collect_mod_decls(items: &[syn::Item], module: &[String], out: &mut HashMap<Vec<String>, (bool, bool)>) {
    for item in items {
        if let syn::Item::Mod(m) = item {
            let mut path = module.to_vec();
            path.push(m.ident.to_string());
            let is_pub = matches!(m.vis, syn::Visibility::Public(_));
            let is_test = is_test_attrs(&m.attrs);
            match &m.content {
                None => {
                    out.insert(path, (is_pub, is_test));
                }
                Some((_, inner)) => collect_mod_decls(inner, &path, out),
            }
        }
    }
}

// ---------------------------------------------------------------- collection

struct ImplCtx {
    self_name: String,
    trait_name: Option<String>,
}

struct Collector<'m, 'f> {
    model: &'m mut Model,
    file: &'f SourceFile,
    module: Vec<String>,
    ancestors_pub: bool,
    impl_ctx: Option<ImplCtx>,
    in_trait_def: bool,
}

impl Collector<'_, '_> {
    fn rel(&self) -> String {
        self.file.rel.clone()
    }

    fn item(&mut self, item: &syn::Item) {
        let attrs: &[syn::Attribute] = match item {
            syn::Item::Struct(i) => &i.attrs,
            syn::Item::Enum(i) => &i.attrs,
            syn::Item::Fn(i) => &i.attrs,
            syn::Item::Impl(i) => &i.attrs,
            syn::Item::Mod(i) => &i.attrs,
            syn::Item::Use(i) => &i.attrs,
            syn::Item::Macro(i) => &i.attrs,
            syn::Item::Trait(i) => &i.attrs,
            syn::Item::Type(i) => &i.attrs,
            syn::Item::Const(i) => &i.attrs,
            syn::Item::Static(i) => &i.attrs,
            _ => &[],
        };
        if is_test_attrs(attrs) {
            return;
        }
        let cfg_feature = is_cfg_feature(attrs);
        match item {
            syn::Item::Struct(s) => {
                let fields = s
                    .fields
                    .iter()
                    .map(|f| FieldDef { name: f.ident.as_ref().map(ToString::to_string), ty: f.ty.clone(), is_pub: matches!(f.vis, syn::Visibility::Public(_)) })
                    .collect();
                self.push_type(&s.ident, TypeKind::Struct, &s.vis, &s.attrs, fields, Vec::new(), cfg_feature);
                self.scan(item);
            }
            syn::Item::Enum(e) => {
                let variants = e.variants.iter().map(|v| (v.ident.to_string(), v.fields.iter().map(|f| f.ty.clone()).collect())).collect();
                self.push_type(&e.ident, TypeKind::Enum, &e.vis, &e.attrs, Vec::new(), variants, cfg_feature);
                self.scan(item);
            }
            syn::Item::Fn(f) => {
                self.push_fn(&f.sig, &f.vis, &f.attrs, Some(&f.block), cfg_feature);
                self.scan(item);
            }
            syn::Item::Impl(i) => self.impl_block(i),
            syn::Item::Trait(t) => {
                let old = std::mem::replace(&mut self.in_trait_def, true);
                let old_ctx = self.impl_ctx.replace(ImplCtx { self_name: t.ident.to_string(), trait_name: None });
                for ti in &t.items {
                    if let syn::TraitItem::Fn(f) = ti {
                        if is_test_attrs(&f.attrs) {
                            continue;
                        }
                        self.push_fn(&f.sig, &t.vis, &f.attrs, f.default.as_ref(), cfg_feature);
                    }
                }
                self.impl_ctx = old_ctx;
                self.in_trait_def = old;
                self.scan(item);
            }
            syn::Item::Mod(m) => {
                let mut sub = self.module.clone();
                sub.push(m.ident.to_string());
                let is_pub = matches!(m.vis, syn::Visibility::Public(_));
                self.model.mods.push(ModDef { path: sub.clone(), is_pub, file: self.rel(), line: line_of(m.ident.span()) });
                if let Some((_, items)) = &m.content {
                    let old_module = std::mem::replace(&mut self.module, sub);
                    let old_pub = self.ancestors_pub;
                    self.ancestors_pub &= is_pub;
                    for i in items {
                        self.item(i);
                    }
                    self.module = old_module;
                    self.ancestors_pub = old_pub;
                }
            }
            syn::Item::Use(u) => {
                let mut entries = Vec::new();
                flatten_use(&u.tree, &mut Vec::new(), &mut entries);
                self.model.uses.push(UseDef { is_pub: matches!(u.vis, syn::Visibility::Public(_)), entries, file: self.rel(), line: line_of(u.span()), cfg_feature });
            }
            syn::Item::Macro(m) => {
                if m.mac.path.is_ident("macro_rules") {
                    let name = m.ident.as_ref().map(ToString::to_string).unwrap_or_default();
                    self.model.macros.push(Located { file: self.rel(), line: line_of(m.span()), detail: format!("macro_rules! {name}") });
                } else {
                    self.scan(item);
                }
            }
            syn::Item::Type(t) => {
                self.model.aliases.insert(t.ident.to_string(), (*t.ty).clone());
                self.scan(item);
            }
            other => self.scan(other),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_type(&mut self, ident: &syn::Ident, kind: TypeKind, vis: &syn::Visibility, attrs: &[syn::Attribute], fields: Vec<FieldDef>, variants: Vec<(String, Vec<syn::Type>)>, cfg_feature: bool) {
        self.model.types.push(TypeDef {
            name: ident.to_string(),
            kind,
            is_pub: matches!(vis, syn::Visibility::Public(_)),
            reachable: false,
            file: self.rel(),
            line: line_of(ident.span()),
            derives: derives(attrs),
            non_exhaustive: has_attr(attrs, "non_exhaustive"),
            cfg_feature,
            fields,
            variants,
            module: self.module.clone(),
            ancestors_pub: self.ancestors_pub,
        });
    }

    fn push_fn(&mut self, sig: &syn::Signature, vis: &syn::Visibility, attrs: &[syn::Attribute], body: Option<&syn::Block>, cfg_feature: bool) {
        let is_pub = matches!(vis, syn::Visibility::Public(_));
        if sig.unsafety.is_some() && is_pub && !self.in_trait_def {
            let documented = docs(attrs).contains("# Safety");
            self.model.unsafe_sites.push(UnsafeSite { file: self.rel(), line: line_of(sig.ident.span()), kind: "fn", documented, detail: format!("unsafe fn {}", sig.ident) });
        }
        self.model.fns.push(FnDef {
            name: sig.ident.to_string(),
            sig: sig.clone(),
            is_pub,
            reachable: false,
            self_type: self.impl_ctx.as_ref().map(|c| c.self_name.clone()),
            trait_impl: self.impl_ctx.as_ref().and_then(|c| c.trait_name.clone()),
            in_trait_def: self.in_trait_def,
            file: self.rel(),
            line: line_of(sig.ident.span()),
            body: body.cloned(),
            docs: docs(attrs),
            cfg_feature,
            ancestors_pub: self.ancestors_pub,
        });
    }

    fn impl_block(&mut self, i: &syn::ItemImpl) {
        let Some(self_name) = type_name(&i.self_ty) else {
            self.scan_impl(i);
            return;
        };
        let (trait_name, trait_path) = match &i.trait_ {
            Some((_, path, _)) => (path.segments.last().map(|s| s.ident.to_string()), Some(path.to_token_stream().to_string().replace(' ', ""))),
            None => (None, None),
        };
        let assoc_types = i
            .items
            .iter()
            .filter_map(|it| match it {
                syn::ImplItem::Type(t) => Some((t.ident.to_string(), t.ty.clone())),
                _ => None,
            })
            .collect();
        let line = line_of(i.impl_token.span);
        if i.unsafety.is_some() {
            let documented = self.has_safety_comment(line);
            self.model.unsafe_sites.push(UnsafeSite { file: self.rel(), line, kind: "impl", documented, detail: format!("unsafe impl for {self_name}") });
        }
        self.model.impls.push(ImplDef { self_name: self_name.clone(), trait_name: trait_name.clone(), trait_path, is_unsafe: i.unsafety.is_some(), assoc_types, file: self.rel(), line });
        let old = self.impl_ctx.replace(ImplCtx { self_name, trait_name });
        for it in &i.items {
            if let syn::ImplItem::Fn(f) = it {
                if is_test_attrs(&f.attrs) {
                    continue;
                }
                self.push_fn(&f.sig, &f.vis, &f.attrs, Some(&f.block), is_cfg_feature(&f.attrs));
            }
        }
        self.impl_ctx = old;
        self.scan_impl(i);
    }

    fn scan_impl(&mut self, i: &syn::ItemImpl) {
        // Scan everything except test functions inside the impl.
        let mut copy = i.clone();
        copy.items.retain(|it| match it {
            syn::ImplItem::Fn(f) => !is_test_attrs(&f.attrs),
            _ => true,
        });
        let item = syn::Item::Impl(copy);
        self.scan(&item);
    }

    /// Walks an item for events: unwraps, unsafe blocks, Rc/Arc mentions. Test-only nested
    /// items (cfg(test) modules, #[test] fns) are skipped by the scanner itself.
    fn scan(&mut self, item: &syn::Item) {
        let mut s = Scanner { c: self };
        s.visit_item(item);
    }

    /// A `SAFETY:` comment (any case) on the line, inside the first line of the block, or in
    /// the run of comment/attribute lines directly above (looking through the start of a
    /// multi-line statement).
    fn has_safety_comment(&self, line: usize) -> bool {
        let lines = &self.file.lines;
        let is_safety = |s: &str| s.to_ascii_lowercase().contains("safety:");
        let get = |n: usize| lines.get(n.wrapping_sub(1)).map(String::as_str).unwrap_or("");
        if is_safety(get(line)) || get(line + 1).trim_start().starts_with("//") && is_safety(get(line + 1)) {
            return true;
        }
        let mut n = line;
        let mut code_lines_skipped = 0;
        while n > 1 {
            n -= 1;
            let t = get(n).trim();
            if t.starts_with("//") {
                if is_safety(t) {
                    return true;
                }
                continue;
            }
            if t.starts_with("#[") {
                continue;
            }
            // Allow a few lines of the same statement above the `unsafe` keyword.
            if !t.is_empty() && !t.ends_with(';') && !t.ends_with('}') && !t.ends_with('{') && code_lines_skipped < 3 {
                code_lines_skipped += 1;
                continue;
            }
            return false;
        }
        false
    }
}

struct Scanner<'a, 'm, 'f> {
    c: &'a mut Collector<'m, 'f>,
}

impl<'ast> Visit<'ast> for Scanner<'_, '_, '_> {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !is_test_attrs(&m.attrs) {
            syn::visit::visit_item_mod(self, m);
        }
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if !is_test_attrs(&f.attrs) {
            syn::visit::visit_item_fn(self, f);
        }
    }

    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        if !is_test_attrs(&f.attrs) {
            syn::visit::visit_impl_item_fn(self, f);
        }
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if call.method == "unwrap" && call.args.is_empty() {
            let poison = matches!(&*call.receiver, syn::Expr::MethodCall(inner) if ["lock", "read", "write", "join"].contains(&inner.method.to_string().as_str()));
            let detail = if poison { "unwrap() on a lock/join result" } else { "unwrap()" };
            self.c.model.unwraps.push(Located { file: self.c.rel(), line: line_of(call.method.span()), detail: detail.into() });
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_unsafe(&mut self, u: &'ast syn::ExprUnsafe) {
        let line = line_of(u.unsafe_token.span);
        let documented = self.c.has_safety_comment(line);
        self.c.model.unsafe_sites.push(UnsafeSite { file: self.c.rel(), line, kind: "block", documented, detail: "unsafe block".into() });
        syn::visit::visit_expr_unsafe(self, u);
    }

    fn visit_path(&mut self, p: &'ast syn::Path) {
        // `Arc<T>`, `std::sync::Arc<T>`, `Arc::new(..)`, `Rc::clone(..)`: an Rc/Arc segment whose
        // preceding segments (if any) are std module names.
        for (i, seg) in p.segments.iter().enumerate() {
            let is_rc_arc = seg.ident == "Rc" || seg.ident == "Arc";
            let std_prefix = p.segments.iter().take(i).all(|s| ["std", "alloc", "sync", "rc"].contains(&s.ident.to_string().as_str()));
            if is_rc_arc && std_prefix {
                self.c.model.rc_arc.push(Located { file: self.c.rel(), line: line_of(seg.ident.span()), detail: p.to_token_stream().to_string().replace(' ', "") });
                break;
            }
        }
        syn::visit::visit_path(self, p);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        // Look inside common expression macros (assert!, format!, vec!) for unwraps etc.
        if let Ok(args) = m.parse_body_with(syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated) {
            for e in &args {
                self.visit_expr(e);
            }
        }
        syn::visit::visit_macro(self, m);
    }
}

fn flatten_use(tree: &syn::UseTree, prefix: &mut Vec<String>, out: &mut Vec<(Vec<String>, String)>) {
    match tree {
        syn::UseTree::Path(p) => {
            prefix.push(p.ident.to_string());
            flatten_use(&p.tree, prefix, out);
            prefix.pop();
        }
        syn::UseTree::Name(n) => {
            let mut full = prefix.clone();
            full.push(n.ident.to_string());
            let local = if n.ident == "self" { prefix.last().cloned().unwrap_or_default() } else { n.ident.to_string() };
            out.push((full, local));
        }
        syn::UseTree::Rename(r) => {
            let mut full = prefix.clone();
            full.push(r.ident.to_string());
            out.push((full, r.rename.to_string()));
        }
        syn::UseTree::Glob(_) => {
            let mut full = prefix.clone();
            full.push("*".into());
            out.push((full, "*".into()));
        }
        syn::UseTree::Group(g) => {
            for t in &g.items {
                flatten_use(t, prefix, out);
            }
        }
    }
}
