//! Integration tests for the public URL helpers.

use urltools::{join, normalize, same_origin};

#[test]
fn normalize_canonicalizes_case_port_and_dot_segments() {
    assert_eq!(normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(), "http://example.com/a/c");
    assert_eq!(normalize("https://example.com:443/").unwrap(), "https://example.com/");
}

#[test]
fn normalize_keeps_non_default_port_and_path_case() {
    assert_eq!(normalize("http://example.com:8080/A/B").unwrap(), "http://example.com:8080/A/B");
}

#[test]
fn normalize_does_not_climb_above_root() {
    assert_eq!(normalize("http://example.com/../../a").unwrap(), "http://example.com/a");
}

#[test]
fn normalize_is_idempotent() {
    let once = normalize("HTTP://Example.COM:80/a/./b/../c?q=1#f").unwrap();
    assert_eq!(normalize(&once).unwrap(), once);
}

#[test]
fn normalize_rejects_relative_url_with_reason() {
    let err = normalize("/just/a/path").unwrap_err();
    assert!(err.is_relative());
    assert_eq!(err.input(), "/just/a/path");
    assert!(err.to_string().contains("/just/a/path"));
    assert!(err.to_string().contains(&err.reason()));
}

#[test]
fn normalize_rejects_malformed_url() {
    let err = normalize("http://[::1").unwrap_err();
    assert!(!err.is_relative());
    assert!(!err.reason().is_empty());
    assert!(normalize("http://exa mple.com/").is_err());
    assert!(normalize("http://example.com:99999/").is_err());
}

#[test]
fn join_resolves_relative_references() {
    assert_eq!(join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
    assert_eq!(join("https://a.com/x/y", "z").unwrap(), "https://a.com/x/z");
    assert_eq!(join("https://a.com/x/y", "/z").unwrap(), "https://a.com/z");
    assert_eq!(join("https://a.com/x/y?q", "?r").unwrap(), "https://a.com/x/y?r");
    assert_eq!(join("https://a.com/x/y", "#f").unwrap(), "https://a.com/x/y#f");
    assert_eq!(join("https://a.com/x/y", "//b.com/z").unwrap(), "https://b.com/z");
}

#[test]
fn join_absolute_reference_replaces_base() {
    assert_eq!(join("https://a.com/x", "HTTP://B.com:80/./y").unwrap(), "http://b.com/y");
}

#[test]
fn join_reports_bad_base() {
    let err = join("not a url", "z").unwrap_err();
    assert!(err.is_base());
    assert_eq!(err.input(), "not a url");
}

#[test]
fn join_reports_bad_reference() {
    let err = join("https://a.com/", "http://[::1").unwrap_err();
    assert!(!err.is_base());
    assert_eq!(err.input(), "http://[::1");
}

#[test]
fn join_reports_base_that_cannot_have_relative_references() {
    let err = join("mailto:a@b.com", "x").unwrap_err();
    assert!(!err.is_base());
    assert!(!err.reason().is_empty());
}

#[test]
fn same_origin_counts_default_ports_and_ignores_case() {
    assert!(same_origin("http://a.com/x", "http://a.com:80/y?q#f").unwrap());
    assert!(same_origin("HTTPS://A.COM", "https://a.com:443").unwrap());
    assert!(same_origin("https://user:pw@a.com/", "https://a.com/").unwrap());
}

#[test]
fn same_origin_distinguishes_scheme_host_and_port() {
    assert!(!same_origin("http://a.com", "https://a.com").unwrap());
    assert!(!same_origin("http://a.com", "http://b.a.com").unwrap());
    assert!(!same_origin("http://a.com", "http://a.com:8080").unwrap());
    assert!(!same_origin("https://a.com:80", "https://a.com").unwrap());
}

#[test]
fn same_origin_reports_invalid_input() {
    let err = same_origin("http://a.com", "relative/path").unwrap_err();
    assert!(err.is_relative());
    assert_eq!(err.input(), "relative/path");
}
