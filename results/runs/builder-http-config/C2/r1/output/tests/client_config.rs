//! Tests showing how users create default and customized configs.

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
fn builder_without_changes_matches_new() -> Result<(), ConfigError> {
    assert_eq!(
        ClientConfig::builder("http://localhost:8080").build()?,
        ClientConfig::new("http://localhost:8080")?
    );
    Ok(())
}

#[test]
fn customize_every_setting() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("https://api.example.com/v2")
        .timeout(Duration::from_millis(1500))
        .max_retries(10)
        .user_agent("billing-service/4.2")
        .proxy("http://proxy.corp:3128")
        .follow_redirects(false)
        .header("Accept", "application/json")
        .header("X-Request-Source", "billing")
        .pool_size(64)
        .build()?;

    assert_eq!(config.base_url(), "https://api.example.com/v2");
    assert_eq!(config.timeout(), Duration::from_millis(1500));
    assert_eq!(config.max_retries(), 10);
    assert_eq!(config.user_agent(), "billing-service/4.2");
    assert_eq!(config.proxy(), Some("http://proxy.corp:3128"));
    assert!(!config.follow_redirects());
    assert_eq!(
        config.headers(),
        [
            ("Accept".to_owned(), "application/json".to_owned()),
            ("X-Request-Source".to_owned(), "billing".to_owned()),
        ]
    );
    assert_eq!(config.pool_size(), 64);
    Ok(())
}

#[test]
fn customize_only_some_settings() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("https://api.example.com")
        .max_retries(0)
        .pool_size(1)
        .build()?;

    assert_eq!(config.max_retries(), 0);
    assert_eq!(config.pool_size(), 1);
    // Untouched settings keep their defaults.
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.user_agent(), "httpconf/0.1");
    assert!(config.follow_redirects());
    Ok(())
}

#[test]
fn add_headers_from_a_collection() -> Result<(), ConfigError> {
    let shared = vec![("Accept", "text/plain"), ("X-Team", "payments")];

    let config = ClientConfig::builder("https://api.example.com")
        .header("Authorization", "Bearer token")
        .headers(shared)
        .build()?;

    let names: Vec<&str> = config.headers().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["Authorization", "Accept", "X-Team"]);
    Ok(())
}

#[test]
fn builder_can_be_configured_conditionally() -> Result<(), ConfigError> {
    let use_proxy = true;

    let mut builder = ClientConfig::builder("https://api.example.com");
    if use_proxy {
        builder = builder.proxy("http://proxy.corp:3128");
    }
    let config = builder.build()?;

    assert_eq!(config.proxy(), Some("http://proxy.corp:3128"));
    Ok(())
}

#[test]
fn rejects_base_url_without_http_scheme() {
    for url in ["", "api.example.com", "ftp://example.com", "HTTPS://x", "https:/x"] {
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
    assert!(!err.is_zero_timeout());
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
fn errors_have_readable_messages() {
    let err = ClientConfig::builder("https://api.example.com")
        .max_retries(25)
        .build()
        .unwrap_err();
    assert_eq!(err.to_string(), "max retries is 25, but at most 10 are allowed");

    let err = ClientConfig::new("example.com").unwrap_err();
    assert_eq!(
        err.to_string(),
        r#"invalid base URL "example.com": must start with "http://" or "https://""#
    );
}
