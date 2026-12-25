//! Integration tests showing how users create and inspect `ClientConfig`s.

use std::time::Duration;

use httpconf::{ClientConfig, ConfigError};

const BASE: &str = "https://api.example.com";

#[test]
fn new_applies_documented_defaults() {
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
fn builder_without_changes_matches_new() {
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
        .user_agent("billing-service/2.4")
        .proxy("http://proxy.internal:3128")
        .follow_redirects(false)
        .header("Accept", "application/json")
        .header("X-Tenant", "contoso")
        .pool_size(64)
        .build()?;

    assert_eq!(config.base_url(), "http://localhost:8080");
    assert_eq!(config.timeout(), Duration::from_millis(1500));
    assert_eq!(config.max_retries(), 10);
    assert_eq!(config.user_agent(), "billing-service/2.4");
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert!(!config.follow_redirects());
    assert_eq!(
        config.headers().collect::<Vec<_>>(),
        [("Accept", "application/json"), ("X-Tenant", "contoso")]
    );
    assert_eq!(config.pool_size(), 64);
    Ok(())
}

#[test]
fn unchanged_settings_keep_defaults_when_others_are_customized() -> Result<(), ConfigError> {
    let config = ClientConfig::builder(BASE).max_retries(0).build()?;
    let defaults = ClientConfig::new(BASE)?;

    assert_eq!(config.max_retries(), 0);
    assert_eq!(config.timeout(), defaults.timeout());
    assert_eq!(config.user_agent(), defaults.user_agent());
    assert_eq!(config.pool_size(), defaults.pool_size());
    Ok(())
}

#[test]
fn repeated_header_names_are_preserved_in_order() -> Result<(), ConfigError> {
    let config = ClientConfig::builder(BASE)
        .header("Accept", "text/html")
        .header("Accept", "application/json")
        .build()?;

    assert_eq!(
        config.headers().collect::<Vec<_>>(),
        [("Accept", "text/html"), ("Accept", "application/json")]
    );
    Ok(())
}

#[test]
fn base_url_requires_http_scheme() {
    for url in [
        "ftp://example.com",
        "example.com",
        "",
        "HTTP:/x",
        "httpx://a",
    ] {
        let err = ClientConfig::new(url).unwrap_err();
        assert!(err.is_base_url(), "{url:?} should be rejected");
        assert!(err.to_string().contains("base URL"));
    }
    assert!(ClientConfig::new("http://example.com").is_ok());
    assert!(ClientConfig::new("https://example.com").is_ok());
}

#[test]
fn zero_timeout_is_rejected() {
    let err = ClientConfig::builder(BASE)
        .timeout(Duration::ZERO)
        .build()
        .unwrap_err();
    assert!(err.is_timeout());

    assert!(
        ClientConfig::builder(BASE)
            .timeout(Duration::from_nanos(1))
            .build()
            .is_ok()
    );
}

#[test]
fn max_retries_above_ten_is_rejected() {
    let err = ClientConfig::builder(BASE)
        .max_retries(11)
        .build()
        .unwrap_err();
    assert!(err.is_max_retries());
    assert!(err.to_string().contains("11"));

    assert!(ClientConfig::builder(BASE).max_retries(10).build().is_ok());
}

#[test]
fn zero_pool_size_is_rejected() {
    let err = ClientConfig::builder(BASE)
        .pool_size(0)
        .build()
        .unwrap_err();
    assert!(err.is_pool_size());

    assert!(ClientConfig::builder(BASE).pool_size(1).build().is_ok());
}

#[test]
fn error_identifies_exactly_one_cause() {
    let err = ClientConfig::builder(BASE)
        .pool_size(0)
        .build()
        .unwrap_err();
    assert!(!err.is_base_url());
    assert!(!err.is_timeout());
    assert!(!err.is_max_retries());
}

#[test]
fn builder_can_be_cloned_to_derive_variants() -> Result<(), ConfigError> {
    let common = ClientConfig::builder(BASE).header("X-Tenant", "contoso");

    let fast = common.clone().timeout(Duration::from_secs(1)).build()?;
    let patient = common.timeout(Duration::from_secs(120)).build()?;

    assert_eq!(fast.headers().len(), 1);
    assert_eq!(patient.headers().len(), 1);
    assert_ne!(fast.timeout(), patient.timeout());
    Ok(())
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ClientConfig>();
    assert_send_sync::<httpconf::ClientConfigBuilder>();
    assert_send_sync::<ConfigError>();
}
