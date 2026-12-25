//! Tests showing how users create and customize a `ClientConfig`.

use std::time::Duration;

use httpconf::{ClientConfig, ConfigError};

const BASE: &str = "https://api.example.com";

#[test]
fn new_uses_defaults() {
    let config = ClientConfig::new(BASE).unwrap();

    assert_eq!(config.base_url(), BASE);
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.max_retries(), 3);
    assert_eq!(config.user_agent(), "httpconf/0.1");
    assert_eq!(config.proxy(), None);
    assert!(config.follow_redirects());
    assert_eq!(config.headers().len(), 0);
    assert_eq!(config.pool_size(), 10);
}

#[test]
fn builder_without_changes_equals_new() {
    assert_eq!(
        ClientConfig::builder(BASE).build().unwrap(),
        ClientConfig::new(BASE).unwrap()
    );
}

#[test]
fn every_optional_setting_can_be_customized() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("http://localhost:8080")
        .timeout(Duration::from_millis(1500))
        .max_retries(10)
        .user_agent("billing-service/2.3")
        .proxy("http://proxy.internal:3128")
        .follow_redirects(false)
        .header("Accept", "application/json")
        .headers([("X-Tenant", "contoso"), ("X-Trace", "on")])
        .pool_size(64)
        .build()?;

    assert_eq!(config.base_url(), "http://localhost:8080");
    assert_eq!(config.timeout(), Duration::from_millis(1500));
    assert_eq!(config.max_retries(), 10);
    assert_eq!(config.user_agent(), "billing-service/2.3");
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert!(!config.follow_redirects());
    assert_eq!(
        config.headers().collect::<Vec<_>>(),
        [
            ("Accept", "application/json"),
            ("X-Tenant", "contoso"),
            ("X-Trace", "on"),
        ]
    );
    assert_eq!(config.pool_size(), 64);
    Ok(())
}

#[test]
fn changing_one_setting_leaves_others_at_default() -> Result<(), ConfigError> {
    let config = ClientConfig::builder(BASE).max_retries(0).build()?;
    let default = ClientConfig::new(BASE)?;

    assert_eq!(config.max_retries(), 0);
    assert_eq!(config.timeout(), default.timeout());
    assert_eq!(config.user_agent(), default.user_agent());
    assert_eq!(config.pool_size(), default.pool_size());
    Ok(())
}

#[test]
fn duplicate_header_names_are_kept_in_order() -> Result<(), ConfigError> {
    let config = ClientConfig::builder(BASE)
        .header("Accept", "text/html")
        .header("Accept", "application/json")
        .build()?;

    let values: Vec<_> = config.headers().map(|(_, v)| v).collect();
    assert_eq!(values, ["text/html", "application/json"]);
    Ok(())
}

#[test]
fn rejects_base_url_without_http_scheme() {
    for url in [
        "",
        "api.example.com",
        "ftp://example.com",
        "HTTPS//x",
        " https://x",
    ] {
        let err = ClientConfig::new(url).unwrap_err();
        assert!(err.is_invalid_base_url(), "{url:?} should be rejected");
    }
}

#[test]
fn rejects_zero_timeout() {
    let err = ClientConfig::builder(BASE)
        .timeout(Duration::ZERO)
        .build()
        .unwrap_err();
    assert!(err.is_zero_timeout());
}

#[test]
fn accepts_smallest_nonzero_timeout() {
    let config = ClientConfig::builder(BASE)
        .timeout(Duration::from_nanos(1))
        .build()
        .unwrap();
    assert_eq!(config.timeout(), Duration::from_nanos(1));
}

#[test]
fn retries_limit_is_inclusive_at_ten() {
    assert!(ClientConfig::builder(BASE).max_retries(10).build().is_ok());

    let err = ClientConfig::builder(BASE)
        .max_retries(11)
        .build()
        .unwrap_err();
    assert!(err.is_too_many_retries());
    assert!(err.to_string().contains("11"));
}

#[test]
fn rejects_zero_pool_size() {
    let err = ClientConfig::builder(BASE)
        .pool_size(0)
        .build()
        .unwrap_err();
    assert!(err.is_zero_pool_size());
    assert!(ClientConfig::builder(BASE).pool_size(1).build().is_ok());
}

#[test]
fn error_reports_only_its_own_kind() {
    let err = ClientConfig::builder(BASE)
        .pool_size(0)
        .build()
        .unwrap_err();
    assert!(!err.is_invalid_base_url());
    assert!(!err.is_zero_timeout());
    assert!(!err.is_too_many_retries());
}

#[test]
fn builder_can_be_reused_as_a_template() -> Result<(), ConfigError> {
    let template = ClientConfig::builder(BASE).user_agent("shared/1.0");

    let fast = template.clone().timeout(Duration::from_secs(1)).build()?;
    let slow = template.timeout(Duration::from_secs(120)).build()?;

    assert_eq!(fast.user_agent(), slow.user_agent());
    assert_ne!(fast.timeout(), slow.timeout());
    Ok(())
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ClientConfig>();
    assert_send_sync::<httpconf::ClientConfigBuilder>();
    assert_send_sync::<ConfigError>();
}
