//! Shows how users create default and customized configs, and what is rejected.

use std::time::Duration;

use httpconf::{ClientConfig, ConfigError};

const BASE: &str = "https://api.example.com";

#[test]
fn new_uses_documented_defaults() -> Result<(), ConfigError> {
    let config = ClientConfig::new(BASE)?;

    assert_eq!(config.base_url(), BASE);
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.max_retries(), 3);
    assert_eq!(config.user_agent(), "httpconf/0.1");
    assert_eq!(config.proxy(), None);
    assert!(config.follow_redirects());
    assert!(config.headers().is_empty());
    assert_eq!(config.pool_size(), 10);
    Ok(())
}

#[test]
fn builder_without_changes_equals_new() -> Result<(), ConfigError> {
    assert_eq!(
        ClientConfig::builder(BASE).build()?,
        ClientConfig::new(BASE)?
    );
    Ok(())
}

#[test]
fn customize_every_setting() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("http://localhost:8080")
        .timeout(Duration::from_millis(1500))
        .max_retries(0)
        .user_agent("billing-service/2.1")
        .proxy("http://proxy.internal:3128")
        .follow_redirects(false)
        .header("Accept", "application/json")
        .headers([("X-Tenant", "contoso"), ("X-Region", "eu")])
        .pool_size(1)
        .build()?;

    assert_eq!(config.base_url(), "http://localhost:8080");
    assert_eq!(config.timeout(), Duration::from_millis(1500));
    assert_eq!(config.max_retries(), 0);
    assert_eq!(config.user_agent(), "billing-service/2.1");
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert!(!config.follow_redirects());
    assert_eq!(
        config.headers(),
        [
            ("Accept".to_owned(), "application/json".to_owned()),
            ("X-Tenant".to_owned(), "contoso".to_owned()),
            ("X-Region".to_owned(), "eu".to_owned()),
        ]
    );
    assert_eq!(config.pool_size(), 1);
    Ok(())
}

#[test]
fn changing_one_setting_leaves_the_rest_at_defaults() -> Result<(), ConfigError> {
    let config = ClientConfig::builder(BASE).max_retries(7).build()?;
    let defaults = ClientConfig::new(BASE)?;

    assert_eq!(config.max_retries(), 7);
    assert_eq!(config.timeout(), defaults.timeout());
    assert_eq!(config.user_agent(), defaults.user_agent());
    assert_eq!(config.pool_size(), defaults.pool_size());
    Ok(())
}

#[test]
fn later_setter_calls_override_earlier_ones() -> Result<(), ConfigError> {
    let config = ClientConfig::builder(BASE)
        .max_retries(50)
        .max_retries(2)
        .build()?;
    assert_eq!(config.max_retries(), 2);
    Ok(())
}

#[test]
fn boundary_values_are_accepted() -> Result<(), ConfigError> {
    let config = ClientConfig::builder(BASE)
        .timeout(Duration::from_nanos(1))
        .max_retries(10)
        .pool_size(1)
        .build()?;
    assert_eq!(config.max_retries(), 10);
    Ok(())
}

#[test]
fn base_url_needs_http_scheme() {
    for url in [
        "ftp://example.com",
        "example.com",
        "",
        "HTTPS//x",
        "httpx://a",
    ] {
        let err = ClientConfig::new(url).expect_err(url);
        assert!(err.is_invalid_base_url(), "{url}");
        assert!(err.to_string().contains("base URL"), "{err}");
    }
}

#[test]
fn zero_timeout_is_rejected() {
    let err = ClientConfig::builder(BASE)
        .timeout(Duration::ZERO)
        .build()
        .unwrap_err();
    assert!(err.is_zero_timeout());
    assert!(!err.is_invalid_base_url());
}

#[test]
fn more_than_ten_retries_is_rejected() {
    let err = ClientConfig::builder(BASE)
        .max_retries(11)
        .build()
        .unwrap_err();
    assert!(err.is_too_many_retries());
    assert!(err.to_string().contains("11"), "{err}");
}

#[test]
fn zero_pool_size_is_rejected() {
    let err = ClientConfig::builder(BASE)
        .pool_size(0)
        .build()
        .unwrap_err();
    assert!(err.is_zero_pool_size());
}

#[test]
fn debug_hides_secrets() -> Result<(), ConfigError> {
    let token = "Bearer 552d3454-d0d5-445d-ab9f";
    let config = ClientConfig::builder(BASE)
        .proxy("http://alice:hunter2@proxy.internal:3128")
        .header("Authorization", token)
        .build()?;

    let rendered = format!("{config:?}");
    assert!(rendered.contains("Authorization"), "{rendered}");
    assert!(rendered.contains("proxy.internal"), "{rendered}");
    assert!(!rendered.contains(token), "{rendered}");
    assert!(!rendered.contains("hunter2"), "{rendered}");
    assert!(!rendered.contains("alice"), "{rendered}");

    let builder = format!(
        "{:?}",
        ClientConfig::builder(BASE).header("Authorization", token)
    );
    assert!(!builder.contains(token), "{builder}");
    Ok(())
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ClientConfig>();
    assert_send_sync::<httpconf::ClientConfigBuilder>();
    assert_send_sync::<ConfigError>();
}
