//! Tests showing how users of the crate create and inspect a `ClientConfig`.

use std::time::Duration;

use httpconf::{ClientConfig, ConfigError};

#[test]
fn new_uses_defaults_for_every_optional_setting() {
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
fn builder_without_setters_matches_new() {
    let built = ClientConfig::builder("http://localhost").build().unwrap();
    assert_eq!(built, ClientConfig::new("http://localhost").unwrap());
}

#[test]
fn user_changes_a_single_setting() {
    let config = ClientConfig::builder("https://api.example.com")
        .max_retries(0)
        .build()
        .unwrap();

    assert_eq!(config.max_retries(), 0);
    // Everything else keeps its default.
    assert_eq!(config.timeout(), Duration::from_secs(30));
    assert_eq!(config.pool_size(), 10);
}

#[test]
fn user_changes_every_setting() {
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
            ("Accept".to_owned(), "application/json".to_owned()),
            ("X-Team".to_owned(), "billing".to_owned()),
        ]
    );
    assert_eq!(config.pool_size(), 64);
}

#[test]
fn builder_can_be_assembled_conditionally() {
    let use_proxy = true;
    let mut builder = ClientConfig::builder("https://api.example.com").pool_size(4);
    if use_proxy {
        builder = builder.proxy("http://proxy.internal:3128");
    }
    let config = builder.build().unwrap();

    assert_eq!(config.proxy(), Some("http://proxy.internal:3128"));
    assert_eq!(config.pool_size(), 4);
}

#[test]
fn later_setters_override_earlier_ones() {
    let config = ClientConfig::builder("https://api.example.com")
        .proxy("http://first:1")
        .no_proxy()
        .timeout(Duration::from_secs(1))
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();

    assert_eq!(config.proxy(), None);
    assert_eq!(config.timeout(), Duration::from_secs(2));
}

#[test]
fn rejects_base_url_without_http_scheme() {
    for url in [
        "ftp://example.com",
        "example.com",
        "",
        "HTTPS://example.com",
    ] {
        let err = ClientConfig::new(url).unwrap_err();
        assert_eq!(
            err,
            ClientConfig::builder(url).build().unwrap_err(),
            "url: {url:?}"
        );
        match err {
            ConfigError::InvalidBaseUrl { url: rejected, .. } => assert_eq!(rejected, url),
            other => panic!("unexpected error for {url:?}: {other:?}"),
        }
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
    assert!(matches!(
        result,
        Err(ConfigError::TooManyRetries {
            max_retries: 11,
            ..
        })
    ));
}

#[test]
fn rejects_zero_pool_size() {
    let result = ClientConfig::builder("https://api.example.com")
        .pool_size(0)
        .build();
    assert_eq!(result, Err(ConfigError::ZeroPoolSize));
}

#[test]
fn accepts_boundary_values() {
    let config = ClientConfig::builder("http://h")
        .timeout(Duration::from_nanos(1))
        .max_retries(10)
        .pool_size(1)
        .build()
        .unwrap();

    assert_eq!(config.timeout(), Duration::from_nanos(1));
    assert_eq!(config.max_retries(), 10);
    assert_eq!(config.pool_size(), 1);
}

#[test]
fn error_converts_to_boxed_error() {
    fn make() -> Result<ClientConfig, Box<dyn std::error::Error>> {
        Ok(ClientConfig::builder("https://api.example.com")
            .pool_size(0)
            .build()?)
    }
    assert!(make().is_err());
}
