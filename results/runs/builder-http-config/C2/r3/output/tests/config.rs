//! Shows how users create default and customized configs.

use std::time::Duration;

use httpconf::{ClientConfig, ConfigError};

#[test]
fn new_uses_defaults() -> Result<(), ConfigError> {
    let config = ClientConfig::new("https://api.example.com")?;

    assert_eq!(config.base_url(), "https://api.example.com");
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
fn builder_with_no_changes_matches_new() -> Result<(), ConfigError> {
    let built = ClientConfig::builder("http://localhost:8080").build()?;
    assert_eq!(built, ClientConfig::new("http://localhost:8080")?);
    Ok(())
}

#[test]
fn customize_a_single_setting() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("https://api.example.com")
        .max_retries(0)
        .build()?;

    assert_eq!(config.max_retries(), 0);
    // Everything else keeps its default.
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.pool_size(), 10);
    Ok(())
}

#[test]
fn customize_every_setting() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("https://api.example.com/v2")
        .timeout(Duration::from_millis(1500))
        .max_retries(10)
        .user_agent("billing-service/4.2")
        .proxy("http://proxy.internal:3128")
        .follow_redirects(false)
        .header("Accept", "application/json")
        .headers([("X-Team", "billing"), ("X-Env", "prod")])
        .pool_size(64)
        .build()?;

    assert_eq!(config.base_url(), "https://api.example.com/v2");
    assert_eq!(config.timeout(), Duration::from_millis(1500));
    assert_eq!(config.max_retries(), 10);
    assert_eq!(config.user_agent(), "billing-service/4.2");
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert!(!config.follow_redirects());
    assert_eq!(
        config.headers(),
        [
            ("Accept".to_owned(), "application/json".to_owned()),
            ("X-Team".to_owned(), "billing".to_owned()),
            ("X-Env".to_owned(), "prod".to_owned()),
        ]
    );
    assert_eq!(config.pool_size(), 64);
    Ok(())
}

#[test]
fn builder_can_be_assembled_conditionally() -> Result<(), ConfigError> {
    let use_proxy = true;
    let mut builder = ClientConfig::builder("https://api.example.com");
    if use_proxy {
        builder = builder.proxy("http://proxy.internal:3128");
    }
    let config = builder.build()?;
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    Ok(())
}

#[test]
fn rejects_bad_base_url() {
    for url in ["api.example.com", "ftp://example.com", "", "HTTP:/x"] {
        let err = ClientConfig::new(url).unwrap_err();
        assert!(err.is_invalid_base_url(), "{url:?} should be rejected");
    }
}

#[test]
fn rejects_zero_timeout() {
    let err = ClientConfig::builder("https://api.example.com")
        .timeout(Duration::ZERO)
        .build()
        .unwrap_err();
    assert!(err.is_zero_timeout());
}

#[test]
fn rejects_more_than_ten_retries() {
    let err = ClientConfig::builder("https://api.example.com")
        .max_retries(11)
        .build()
        .unwrap_err();
    assert!(err.is_too_many_retries());
    assert_eq!(err.to_string(), "max retries must be at most 10, got 11");
}

#[test]
fn rejects_zero_pool_size() {
    let err = ClientConfig::builder("https://api.example.com")
        .pool_size(0)
        .build()
        .unwrap_err();
    assert!(err.is_zero_pool_size());
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ClientConfig>();
    assert_send_sync::<httpconf::ClientConfigBuilder>();
    assert_send_sync::<ConfigError>();
}
