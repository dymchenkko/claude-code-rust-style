//! Construction detectors: M-INIT-BUILDER and G-SETTER-NAMING.

use syn::visit::Visit;

use crate::config::TaskConfig;
use crate::model::{FnDef, Model};
use crate::report::{ev, RuleResult, Verdict};
use crate::types::{is_closure_param, is_self_like};

fn has_prefix(name: &str) -> bool {
    name.starts_with("set_") || name.starts_with("with_")
}

pub fn builder_shape(model: &Model, cfg: &TaskConfig) -> RuleResult {
    let Some(target) = cfg.str("builder_target") else {
        return RuleResult::na("no builder_target configured");
    };
    let Some(target_def) = model.type_def(target) else {
        return RuleResult::na("builder target type not found");
    };
    let expected = format!("{target}Builder");
    let builder = model.type_def(&expected).or_else(|| model.types.iter().find(|t| t.name.ends_with("Builder") && t.reachable));
    let Some(b) = builder else {
        return RuleResult::new(Verdict::Fail)
            .with_evidence(vec![ev(&target_def.file, target_def.line, format!("{target} has no builder type"))])
            .metric("has_builder", false);
    };
    let methods: Vec<&FnDef> = model.inherent_fns(&b.name).filter(|f| f.is_pub && f.has_receiver()).collect();
    let setters: Vec<&FnDef> = methods.iter().copied().filter(|f| f.name != "build").collect();
    let prefixed: Vec<&FnDef> = setters.iter().copied().filter(|f| has_prefix(&f.name)).collect();
    let chainable = setters.iter().all(|f| f.return_type().is_some_and(|t| is_self_like(t, &b.name)));
    let has_build = methods.iter().any(|f| f.name == "build");
    let shortcut = model.inherent_fns(target).any(|f| f.name == "builder" && !f.has_receiver());
    let public_new = model.inherent_fns(&b.name).any(|f| f.name == "new" && f.is_pub);

    let checks = [
        (b.name == expected, format!("named {}", b.name)),
        (shortcut, format!("{target}::builder() exists")),
        (!public_new, format!("{} has no public new()", b.name)),
        (prefixed.is_empty(), format!("{} of {} setter methods use set_/with_", prefixed.len(), setters.len())),
        (chainable, "setter methods chain".to_string()),
        (has_build, "has build()".to_string()),
    ];
    let mut evidence = vec![ev(&b.file, b.line, format!("builder {}", b.name))];
    for (ok, what) in &checks {
        evidence.push(ev(&b.file, b.line, format!("{} {what}", if *ok { "ok:" } else { "not ok:" })));
    }
    for f in &prefixed {
        evidence.push(ev(&f.file, f.line, format!("prefixed builder method {}", f.name)));
    }
    let verdict = if checks.iter().all(|(ok, _)| *ok) { Verdict::Pass } else { Verdict::Partial };
    let share = if setters.is_empty() { serde_json::Value::Null } else { serde_json::Value::from(prefixed.len() as f64 / setters.len() as f64) };
    RuleResult::new(verdict)
        .with_evidence(evidence)
        .metric("has_builder", true)
        .metric("setter_methods", setters.len())
        .metric("prefixed_methods", prefixed.len())
        .metric("prefixed_share", share)
}

/// Does the body assign to a field of `self`?
fn assigns_self_field(f: &FnDef) -> bool {
    struct V(bool);
    impl<'a> Visit<'a> for V {
        fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
            if let syn::Expr::Field(field) = &*a.left
                && let syn::Expr::Path(p) = &*field.base
                && p.path.is_ident("self")
            {
                self.0 = true;
            }
            syn::visit::visit_expr_assign(self, a);
        }
    }
    let mut v = V(false);
    if let Some(body) = &f.body {
        v.visit_block(body);
    }
    v.0
}

fn takes_mut_self(f: &FnDef) -> bool {
    matches!(f.sig.inputs.first(), Some(syn::FnArg::Receiver(r)) if r.reference.is_some() && r.mutability.is_some())
}

pub fn setter_naming(model: &Model) -> RuleResult {
    let mut checked = 0;
    let mut evidence = Vec::new();
    for t in model.types.iter().filter(|t| !t.name.ends_with("Builder")) {
        for f in model.inherent_fns(&t.name).filter(|f| f.is_pub && f.has_receiver()) {
            let is_setter = takes_mut_self(f) && f.params().len() == 1 && f.return_type().is_none() && assigns_self_field(f);
            if is_setter {
                checked += 1;
                if !f.name.starts_with("set_") {
                    evidence.push(ev(&f.file, f.line, format!("setter {}::{} not named set_*", t.name, f.name)));
                }
            } else if f.name.starts_with("with_") {
                checked += 1;
                if !f.params().iter().any(|(_, ty)| is_closure_param(ty, &f.sig.generics)) {
                    evidence.push(ev(&f.file, f.line, format!("{}::{} is with_* but takes no closure", t.name, f.name)));
                }
            }
        }
    }
    if checked == 0 {
        return RuleResult::na("no setters or with_* accessors");
    }
    let n = evidence.len();
    RuleResult::new(if n == 0 { Verdict::Pass } else { Verdict::Fail }).with_evidence(evidence).metric("checked", checked).metric("violations", n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detectors::model;

    const MS_BUILDER: &str = r#"
        pub struct Config { timeout: u32 }
        impl Config { pub fn builder() -> ConfigBuilder { ConfigBuilder { timeout: 1 } } }
        pub struct ConfigBuilder { timeout: u32 }
        impl ConfigBuilder {
            pub fn timeout(mut self, t: u32) -> Self { self.timeout = t; self }
            pub fn build(self) -> Result<Config, ()> { Ok(Config { timeout: self.timeout }) }
        }
    "#;

    const SET_BUILDER: &str = r#"
        pub struct Config { timeout: u32 }
        pub struct ConfigBuilder { timeout: u32 }
        impl ConfigBuilder {
            pub fn new() -> Self { Self { timeout: 1 } }
            pub fn set_timeout(&mut self, t: u32) -> &mut Self { self.timeout = t; self }
            pub fn build(&self) -> Config { Config { timeout: self.timeout } }
        }
    "#;

    const OPTIONS_STRUCT: &str = r#"
        #[derive(Default)] pub struct Options { pub timeout: u32 }
        pub struct Config { options: Options }
        impl Config {
            pub fn new(options: Options) -> Self { Self { options } }
            pub fn set_timeout(&mut self, t: u32) { self.options.timeout = t; }
            pub fn with_options<R>(&self, f: impl FnOnce(&Options) -> R) -> R { f(&self.options) }
        }
    "#;

    #[test]
    fn builder() {
        let cfg = TaskConfig::library("builder_target: Config");
        assert_eq!(builder_shape(&model(MS_BUILDER), &cfg).verdict, Verdict::Pass);
        let r = builder_shape(&model(SET_BUILDER), &cfg);
        assert_eq!(r.verdict, Verdict::Partial);
        assert_eq!(r.metrics["prefixed_methods"], serde_json::json!(1));
        let none = builder_shape(&model(OPTIONS_STRUCT), &cfg);
        assert_eq!(none.verdict, Verdict::Fail);
        assert_eq!(builder_shape(&model("pub struct Other;"), &cfg).verdict, Verdict::Na);
    }

    #[test]
    fn setters() {
        assert_eq!(setter_naming(&model(OPTIONS_STRUCT)).verdict, Verdict::Pass);
        let bad = "pub struct S { t: u32 } impl S { pub fn timeout(&mut self, t: u32) { self.t = t; } pub fn with_t(&self, t: u32) -> Self { S { t } } }";
        let r = setter_naming(&model(bad));
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.evidence.len(), 2);
        // Builder types are excluded: Google has no builder rule.
        assert_eq!(setter_naming(&model(MS_BUILDER)).verdict, Verdict::Na);
    }
}
