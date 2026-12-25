//! Shows how a user of the crate creates default and customized configs.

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
fn builder_without_changes_matches_new() {
    let built = ClientConfig::builder("http://localhost:8080")
        .build()
        .unwrap();
    assert_eq!(built, ClientConfig::new("http://localhost:8080").unwrap());
}

#[test]
fn customize_every_setting() {
    let config = ClientConfig::builder("https://api.example.com/v2")
        .timeout(Duration::from_millis(1500))
        .max_retries(10)
        .user_agent("billing-service/4.2")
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
    assert_eq!(config.user_agent(), "billing-service/4.2");
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert!(!config.follow_redirects());
    assert_eq!(
        config.headers(),
        [
            ("Accept".to_string(), "application/json".to_string()),
            ("X-Team".to_string(), "billing".to_string()),
        ]
    );
    assert_eq!(config.pool_size(), 64);
}

#[test]
fn customize_a_few_settings_keeps_other_defaults() {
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
    assert!(config.headers().is_empty());
    assert_eq!(config.pool_size(), 10);
}

#[test]
fn derive_a_modified_copy() {
    let base = ClientConfig::builder("https://api.example.com")
        .header("Accept", "application/json")
        .proxy("http://proxy.internal:3128")
        .build()
        .unwrap();

    let variant = base
        .to_builder()
        .no_proxy()
        .clear_headers()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();

    assert_eq!(variant.proxy(), None);
    assert!(variant.headers().is_empty());
    assert_eq!(variant.timeout(), Duration::from_secs(2));
    // The original is unchanged.
    assert_eq!(base.proxy(), Some("http://proxy.internal:3128"));
    assert_eq!(base.headers().len(), 1);
}

#[test]
fn rejects_bad_base_url() {
    for url in ["ftp://example.com", "example.com", "", "HTTPS//x"] {
        assert_eq!(
            ClientConfig::new(url),
            Err(ConfigError::InvalidBaseUrl(url.to_string())),
            "{url:?} should be rejected"
        );
    }
}

#[test]
fn rejects_zero_timeout() {
    let result = ClientConfig::builder("https://api.example.com")
        .timeout(Duration::ZERO)
        .build();
    assert_eq!(result, Err(ConfigError::ZeroTimeout));
}

#[test]
fn rejects_more_than_ten_retries() {
    let result = ClientConfig::builder("https://api.example.com")
        .max_retries(11)
        .build();
    assert_eq!(result, Err(ConfigError::TooManyRetries(11)));
}

#[test]
fn rejects_zero_pool_size() {
    let result = ClientConfig::builder("https://api.example.com")
        .pool_size(0)
        .build();
    assert_eq!(result, Err(ConfigError::ZeroPoolSize));
}

#[test]
fn modified_copy_is_validated_too() {
    let base = ClientConfig::new("https://api.example.com").unwrap();
    assert_eq!(
        base.to_builder().pool_size(0).build(),
        Err(ConfigError::ZeroPoolSize)
    );
}

#[test]
fn errors_have_readable_messages() {
    let err = ClientConfig::new("example.com").unwrap_err();
    assert_eq!(
        err.to_string(),
        "invalid base URL \"example.com\": must start with http:// or https://"
    );

    // ConfigError works with `?` in functions returning Box<dyn Error>.
    fn load() -> Result<ClientConfig, Box<dyn std::error::Error>> {
        Ok(ClientConfig::builder("https://x").max_retries(99).build()?)
    }
    assert_eq!(
        load().unwrap_err().to_string(),
        "max retries must be at most 10, got 99"
    );
}
