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
fn builder_with_no_changes_equals_new() {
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
        &[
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
    // Untouched settings stay at their defaults.
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.user_agent(), "httpconf/0.1");
    assert!(config.follow_redirects());
    assert_eq!(config.pool_size(), 10);
}

#[test]
fn builder_can_be_assembled_conditionally() {
    let use_proxy = false;
    let extra_headers = [("Accept", "text/plain"), ("X-Trace", "1")];

    let mut builder = ClientConfig::builder("https://api.example.com");
    if use_proxy {
        builder = builder.proxy("http://proxy.internal:3128");
    }
    for (name, value) in extra_headers {
        builder = builder.header(name, value);
    }
    let config = builder.build().unwrap();

    assert_eq!(config.proxy(), None);
    assert_eq!(config.headers().len(), 2);
}

#[test]
fn later_setter_wins_and_no_proxy_clears() {
    let config = ClientConfig::builder("https://api.example.com")
        .pool_size(1)
        .pool_size(5)
        .proxy("http://proxy.internal:3128")
        .no_proxy()
        .build()
        .unwrap();

    assert_eq!(config.pool_size(), 5);
    assert_eq!(config.proxy(), None);
}

#[test]
fn rejects_base_url_without_http_scheme() {
    for url in [
        "ftp://example.com",
        "example.com",
        "",
        "httpx://example.com",
    ] {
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
fn retry_limit_is_ten() {
    let build = |n| {
        ClientConfig::builder("https://api.example.com")
            .max_retries(n)
            .build()
    };
    assert!(build(10).is_ok());
    assert_eq!(build(11), Err(ConfigError::TooManyRetries(11)));
    assert_eq!(build(u32::MAX), Err(ConfigError::TooManyRetries(u32::MAX)));
}

#[test]
fn rejects_zero_pool_size() {
    let result = ClientConfig::builder("https://api.example.com")
        .pool_size(0)
        .build();
    assert_eq!(result, Err(ConfigError::ZeroPoolSize));
}

#[test]
fn errors_are_displayable_std_errors() {
    let err: Box<dyn std::error::Error> = Box::new(
        ClientConfig::builder("https://api.example.com")
            .max_retries(11)
            .build()
            .unwrap_err(),
    );
    assert_eq!(
        err.to_string(),
        "max retries is 11, but at most 10 are allowed"
    );
}
