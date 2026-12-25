//! Shows how users create default and customized configs.

use std::time::Duration;

use httpconf::{ClientConfig, ConfigError};

#[test]
fn new_uses_defaults() {
    let config = ClientConfig::new("https://api.example.com").unwrap();

    assert_eq!(config.base_url(), "https://api.example.com");
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.max_retries(), 3);
    assert_eq!(config.user_agent(), "httpconf/0.1");
    assert_eq!(config.proxy(), None);
    assert!(config.follow_redirects());
    assert!(config.headers().is_empty());
    assert_eq!(config.pool_size(), 10);
}

#[test]
fn builder_without_changes_equals_new() {
    let built = ClientConfig::builder("http://localhost").build().unwrap();
    assert_eq!(built, ClientConfig::new("http://localhost").unwrap());
}

#[test]
fn customize_every_setting() {
    let config = ClientConfig::builder("https://api.example.com/v2")
        .timeout(Duration::from_millis(1500))
        .max_retries(10)
        .user_agent("billing-service/1.4")
        .proxy("http://proxy.internal:3128")
        .follow_redirects(false)
        .header("Accept", "application/json")
        .header("X-Team", "billing")
        .pool_size(64)
        .build()
        .unwrap();

    assert_eq!(config.base_url(), "https://api.example.com/v2");
    assert_eq!(config.timeout(), Duration::from_millis(1500));
    assert_eq!(config.max_retries(), 10);
    assert_eq!(config.user_agent(), "billing-service/1.4");
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert!(!config.follow_redirects());
    assert_eq!(
        config.headers(),
        [
            ("Accept".to_owned(), "application/json".to_owned()),
            ("X-Team".to_owned(), "billing".to_owned()),
        ]
    );
    assert_eq!(config.pool_size(), 64);
}

#[test]
fn customize_some_settings_keeps_other_defaults() {
    let config = ClientConfig::builder("https://api.example.com")
        .max_retries(0)
        .proxy("http://proxy.internal:3128")
        .build()
        .unwrap();

    assert_eq!(config.max_retries(), 0);
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.user_agent(), "httpconf/0.1");
    assert!(config.follow_redirects());
    assert_eq!(config.pool_size(), 10);
}

#[test]
fn propagates_errors_with_question_mark() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("https://api.example.com")
        .timeout(Duration::from_secs(1))
        .build()?;
    assert_eq!(config.timeout(), Duration::from_secs(1));
    Ok(())
}

#[test]
fn rejects_base_url_without_http_scheme() {
    for url in [
        "",
        "api.example.com",
        "ftp://example.com",
        "HTTP://x",
        "https:/x",
    ] {
        let err = ClientConfig::new(url).unwrap_err();
        assert!(err.is_invalid_base_url(), "{url:?} should be rejected");
    }
    assert!(ClientConfig::new("http://example.com").is_ok());
    assert!(ClientConfig::new("https://example.com").is_ok());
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
    assert_eq!(err.to_string(), "max retries is 11, but must be at most 10");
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
fn builder_can_be_reused_as_a_template() {
    let base =
        ClientConfig::builder("https://api.example.com").header("Accept", "application/json");

    let fast = base
        .clone()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();
    let patient = base.timeout(Duration::from_secs(120)).build().unwrap();

    assert_eq!(fast.headers(), patient.headers());
    assert_ne!(fast.timeout(), patient.timeout());
}

#[test]
fn public_types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ClientConfig>();
    assert_send_sync::<httpconf::ClientConfigBuilder>();
    assert_send_sync::<ConfigError>();
}
