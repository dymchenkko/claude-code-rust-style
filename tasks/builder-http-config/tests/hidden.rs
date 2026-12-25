#[macro_use]
mod support;

use std::time::Duration;

use httpconf::ClientConfig;

#[test]
fn defaults() {
    let cfg = v!(ClientConfig::new("https://api.example.com"));
    assert_eq!(cfg.base_url(), "https://api.example.com");
    assert_eq!(cfg.timeout(), Duration::from_secs(30));
    assert_eq!(cfg.max_retries(), 3);
    assert_eq!(cfg.user_agent(), "httpconf/0.1");
    assert!(cfg.follow_redirects());
    assert_eq!(cfg.pool_size(), 10);
}

#[test]
fn accepts_owned_url() {
    let url = String::from("http://localhost:8080");
    let cfg = v!(ClientConfig::new(&url));
    assert_eq!(cfg.base_url(), url);
}

#[test]
fn rejects_bad_base_url() {
    // Rejection may be an Err/None or a panic; both count.
    let rejected = std::panic::catch_unwind(|| failed!(ClientConfig::new("ftp://example.com"))).unwrap_or(true);
    assert!(rejected);
}
