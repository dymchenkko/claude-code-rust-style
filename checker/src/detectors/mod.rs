//! One function per detector named in rules.yaml.

mod api;
mod builders;
mod errors;
mod misc;
mod ownership;
mod panics;

use crate::config::TaskConfig;
use crate::model::Model;
use crate::report::RuleResult;

/// Runs the detector for `rule_id`. Unknown detector names are an error.
pub fn run(rule_id: &str, detector: &str, model: &Model, cfg: &TaskConfig) -> Result<RuleResult, String> {
    Ok(match detector {
        "err_derives_copy" => errors::err_derives_copy(model, cfg),
        "err_canonical_struct" => errors::err_canonical_struct(model),
        "error_impls_std_error" => errors::error_impls_std_error(model),
        "rc_arc_usage" => ownership::rc_arc_usage(model),
        "service_arc_inner" => ownership::service_arc_inner(model, cfg),
        "wrappers_in_public_api" => ownership::wrappers_in_public_api(model),
        "borrowed_param_style" => api::borrowed_param_style(model, rule_id),
        "impl_into_params" => api::impl_into_params(model),
        "getter_no_get_prefix" => api::getter_no_get_prefix(model),
        "public_types_debug" => api::public_types_debug(model),
        "dyn_in_public_params" => api::dyn_in_public_params(model),
        "std_trait_over_method" => api::std_trait_over_method(model),
        "public_enums_non_exhaustive" => api::public_enums_non_exhaustive(model, cfg),
        "external_types_in_public_api" => api::external_types_in_public_api(model, cfg),
        "builder_shape" => builders::builder_shape(model, cfg),
        "setter_naming" => builders::setter_naming(model),
        "contract_violation_panics" => panics::contract_violation_panics(model, cfg),
        "unwrap_outside_tests" => panics::unwrap_outside_tests(model),
        "no_prelude" => misc::no_prelude(model),
        "macro_definitions" => misc::macro_definitions(model),
        "unsafe_safety_comment" => misc::unsafe_safety_comment(model),
        "unsafe_sites" => misc::unsafe_sites(model),
        "async_fn_over_impl_future" => misc::async_fn_over_impl_future(model),
        "yield_candidates" => misc::yield_candidates(model),
        other => return Err(format!("unknown detector {other:?} for rule {rule_id}")),
    })
}

#[cfg(test)]
pub(crate) fn model(src: &str) -> Model {
    Model::from_sources(vec![("src/lib.rs".into(), src.into())]).expect("test source parses")
}
