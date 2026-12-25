//! Shows how users of the crate create configs, using only the public API.

use std::error::Error;
use std::time::Duration;

use httpconf::{ClientConfig, ConfigError};

#[test]
fn create_default_config() -> Result<(), ConfigError> {
    let config = ClientConfig::new("https://api.example.com")?;

    assert_eq!(config.base_url(), "https://api.example.com");
    assert_eq!(config.timeout(), Duration::from_secs(30));
    Ok(())
}

#[test]
fn create_config_with_every_setting_customized() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("http://internal.example.com:8080")
        .timeout(Duration::from_millis(1500))
        .max_retries(0)
        .user_agent("billing-service/2.3")
        .proxy("http://proxy.example.com:3128")
        .follow_redirects(false)
        .header("Accept", "application/json")
        .header("X-Request-Source", "billing")
        .pool_size(64)
        .build()?;

    assert_eq!(config.base_url(), "http://internal.example.com:8080");
    assert_eq!(config.timeout(), Duration::from_millis(1500));
    assert_eq!(config.max_retries(), 0);
    assert_eq!(config.user_agent(), "billing-service/2.3");
    assert_eq!(config.proxy(), Some("http://proxy.example.com:3128"));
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
fn create_config_with_a_few_settings_customized() -> Result<(), ConfigError> {
    let config = ClientConfig::builder("https://api.example.com")
        .proxy("http://proxy.example.com:3128")
        .pool_size(4)
        .build()?;

    assert_eq!(config.proxy(), Some("http://proxy.example.com:3128"));
    assert_eq!(config.pool_size(), 4);
    // Everything else keeps its default.
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.max_retries(), 3);
    assert_eq!(config.user_agent(), "httpconf/0.1");
    assert!(config.follow_redirects());
    assert!(config.headers().is_empty());
    Ok(())
}

#[test]
fn builder_can_be_configured_conditionally() -> Result<(), ConfigError> {
    let use_proxy = true;
    let mut builder = ClientConfig::builder("https://api.example.com");
    if use_proxy {
        builder = builder.proxy("http://proxy.example.com:3128");
    }
    for (name, value) in [("Accept", "application/json"), ("X-Team", "search")] {
        builder = builder.header(name, value);
    }
    let config = builder.build()?;

    assert_eq!(config.proxy(), Some("http://proxy.example.com:3128"));
    assert_eq!(config.headers().len(), 2);
    Ok(())
}

#[test]
fn invalid_settings_are_rejected_at_creation() {
    let result = ClientConfig::builder("https://api.example.com")
        .max_retries(50)
        .build();

    match result {
        Err(ConfigError::TooManyRetries(50)) => {}
        other => panic!("expected TooManyRetries(50), got {other:?}"),
    }
}

#[test]
fn config_error_works_with_question_mark_in_boxed_errors() {
    fn load() -> Result<ClientConfig, Box<dyn Error + Send + Sync>> {
        Ok(ClientConfig::new("api.example.com")?)
    }

    let error = load().unwrap_err();
    assert!(error.to_string().contains("api.example.com"));
}
