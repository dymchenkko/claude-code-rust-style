//! Shows how users of this crate create default and customized configs.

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
fn builder_sets_every_option() {
    let config = ClientConfig::builder("https://api.example.com")
        .timeout(Duration::from_millis(1500))
        .max_retries(10)
        .user_agent("billing-service/2.3")
        .proxy("http://proxy.internal:3128")
        .follow_redirects(false)
        .header("Accept", "application/json")
        .header("X-Team", "billing")
        .pool_size(32)
        .build()
        .unwrap();

    assert_eq!(config.timeout(), Duration::from_millis(1500));
    assert_eq!(config.max_retries(), 10);
    assert_eq!(config.user_agent(), "billing-service/2.3");
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert!(!config.follow_redirects());
    assert_eq!(
        config.headers(),
        [
            ("Accept".to_owned(), "application/json".to_owned()),
            ("X-Team".to_owned(), "billing".to_owned()),
        ]
    );
    assert_eq!(config.pool_size(), 32);
}

#[test]
fn builder_changes_only_selected_options() {
    let config = ClientConfig::builder("https://api.example.com")
        .max_retries(0)
        .proxy("http://proxy.internal:3128")
        .build()
        .unwrap();

    assert_eq!(config.max_retries(), 0);
    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    // Everything else keeps its default.
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.user_agent(), "httpconf/0.1");
    assert!(config.follow_redirects());
    assert!(config.headers().is_empty());
    assert_eq!(config.pool_size(), 10);
}

#[test]
fn builder_can_be_reused_as_a_template() {
    let base =
        ClientConfig::builder("https://api.example.com").header("Accept", "application/json");

    let fast = base
        .clone()
        .timeout(Duration::from_secs(1))
        .build()
        .unwrap();
    let patient = base.timeout(Duration::from_secs(120)).build().unwrap();

    assert_eq!(fast.timeout(), Duration::from_secs(1));
    assert_eq!(patient.timeout(), Duration::from_secs(120));
    assert_eq!(fast.headers(), patient.headers());
}

#[test]
fn rejects_base_url_without_http_scheme() {
    for url in [
        "api.example.com",
        "ftp://example.com",
        "",
        " https://example.com",
    ] {
        assert_eq!(
            ClientConfig::new(url),
            Err(ConfigError::InvalidBaseUrl(url.to_owned())),
            "url: {url:?}"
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
fn errors_have_readable_messages() {
    let err = ClientConfig::builder("https://api.example.com")
        .max_retries(42)
        .build()
        .unwrap_err();

    assert_eq!(
        err.to_string(),
        "max retries is 42, but at most 10 are allowed"
    );
}
