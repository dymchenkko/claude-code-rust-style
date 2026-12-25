use std::error::Error as _;

use urltools::{join, normalize, same_origin};

#[test]
fn normalize_canonicalizes() {
    assert_eq!(
        normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
        "http://example.com/a/c"
    );
    assert_eq!(normalize("https://a.com:443").unwrap(), "https://a.com/");
    assert_eq!(normalize("https://a.com:8443/").unwrap(), "https://a.com:8443/");
    assert_eq!(normalize("http://a.com/../../x").unwrap(), "http://a.com/x");
    assert_eq!(normalize("http://a.com/a b").unwrap(), "http://a.com/a%20b");
    assert_eq!(normalize("http://bücher.de/").unwrap(), "http://xn--bcher-kva.de/");
}

#[test]
fn normalize_is_idempotent() {
    let once = normalize("HTTP://Example.COM:80/a/./b/../c?q=1#f").unwrap();
    assert_eq!(normalize(&once).unwrap(), once);
}

#[test]
fn normalize_rejects_relative() {
    let err = normalize("/just/a/path").unwrap_err();
    assert!(err.is_relative());
    assert_eq!(err.input(), "/just/a/path");
    assert!(err.to_string().contains("/just/a/path"));
    assert!(err.source().is_some());
}

#[test]
fn normalize_rejects_invalid() {
    for bad in ["http://", "http://a.com:99999/", "http://[::1/"] {
        let err = normalize(bad).unwrap_err();
        assert_eq!(err.input(), bad);
    }
}

#[test]
fn join_resolves_like_browser() {
    let base = "https://a.com/x/y?q#f";
    assert_eq!(join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
    assert_eq!(join(base, "z").unwrap(), "https://a.com/x/z");
    assert_eq!(join(base, "/z").unwrap(), "https://a.com/z");
    assert_eq!(join(base, "?r").unwrap(), "https://a.com/x/y?r");
    assert_eq!(join(base, "#g").unwrap(), "https://a.com/x/y?q#g");
    assert_eq!(join(base, "").unwrap(), "https://a.com/x/y?q");
    assert_eq!(join(base, "//b.com/p").unwrap(), "https://b.com/p");
    assert_eq!(join(base, "HTTP://C.com:80/").unwrap(), "http://c.com/");
}

#[test]
fn join_reports_bad_base() {
    let err = join("not a url", "x").unwrap_err();
    assert_eq!(err.input(), "not a url");
    assert!(err.is_relative());
}

#[test]
fn join_reports_bad_reference() {
    let err = join("https://a.com/", "//b.com:99999/").unwrap_err();
    assert_eq!(err.input(), "//b.com:99999/");

    let err = join("mailto:x@y.com", "z").unwrap_err();
    assert_eq!(err.input(), "z");
}

#[test]
fn same_origin_counts_default_ports() {
    assert!(same_origin("https://a.com/x", "https://a.com:443/y?z").unwrap());
    assert!(same_origin("http://A.COM/", "http://a.com:80").unwrap());
    assert!(same_origin("http://u:p@a.com/", "http://a.com/").unwrap());
}

#[test]
fn same_origin_detects_differences() {
    assert!(!same_origin("http://a.com", "https://a.com").unwrap());
    assert!(!same_origin("https://a.com", "https://b.a.com").unwrap());
    assert!(!same_origin("https://a.com", "https://a.com:8443").unwrap());
}

#[test]
fn same_origin_reports_invalid() {
    assert_eq!(same_origin("https://a.com", "nope").unwrap_err().input(), "nope");
    assert_eq!(same_origin("http://", "https://a.com").unwrap_err().input(), "http://");
}
