//! Tests exercising `ClientConfig` purely through the public API, as a dependent crate would.

use std::time::Duration;

use httpconf::ClientConfig;

#[test]
fn new_uses_all_defaults() {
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
        .user_agent("billing-service/2.3")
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
    assert_eq!(config.pool_size(), 64);
}

#[test]
fn customize_only_some_settings_keeps_other_defaults() {
    let config = ClientConfig::builder("https://api.example.com")
        .max_retries(0)
        .pool_size(1)
        .build()
        .unwrap();

    assert_eq!(config.max_retries(), 0);
    assert_eq!(config.pool_size(), 1);
    // Untouched settings keep their defaults.
    assert_eq!(config.timeout(), ClientConfig::DEFAULT_TIMEOUT);
    assert_eq!(config.user_agent(), ClientConfig::DEFAULT_USER_AGENT);
    assert_eq!(config.proxy(), None);
    assert!(config.follow_redirects());
    assert!(config.headers().is_empty());
}

#[test]
fn headers_can_be_added_in_bulk_and_individually() {
    let config = ClientConfig::builder("https://api.example.com")
        .headers([("Accept", "text/plain"), ("X-A", "1")])
        .header("X-B", "2")
        .build()
        .unwrap();

    let names: Vec<&str> = config.headers().iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["Accept", "X-A", "X-B"]);
}

#[test]
fn builder_can_be_assembled_conditionally() {
    let use_proxy = true;
    let mut builder = ClientConfig::builder("https://api.example.com");
    if use_proxy {
        builder = builder.proxy("http://proxy:8080");
    }
    let config = builder.build().unwrap();
    assert_eq!(config.proxy(), Some("http://proxy:8080"));
}

#[test]
fn rejects_base_url_without_http_scheme() {
    for url in [
        "ftp://example.com",
        "example.com",
        "",
        "HTTP://example.com",
        "httpx://a",
    ] {
        let err = ClientConfig::new(url).unwrap_err();
        assert!(err.is_invalid_base_url(), "{url:?} should be rejected");
    }
}

#[test]
fn accepts_http_and_https() {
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
fn accepts_smallest_nonzero_timeout() {
    let config = ClientConfig::builder("https://api.example.com")
        .timeout(Duration::from_nanos(1))
        .build();
    assert!(config.is_ok());
}

#[test]
fn rejects_more_than_ten_retries() {
    let err = ClientConfig::builder("https://api.example.com")
        .max_retries(11)
        .build()
        .unwrap_err();
    assert!(err.is_too_many_retries());

    let err = ClientConfig::builder("https://api.example.com")
        .max_retries(u32::MAX)
        .build()
        .unwrap_err();
    assert!(err.is_too_many_retries());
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
fn error_is_a_std_error_with_message() {
    let err = ClientConfig::new("ftp://example.com").unwrap_err();
    let boxed: Box<dyn std::error::Error + Send + Sync> = Box::new(err);
    assert!(boxed.to_string().contains("ftp://example.com"));
}
