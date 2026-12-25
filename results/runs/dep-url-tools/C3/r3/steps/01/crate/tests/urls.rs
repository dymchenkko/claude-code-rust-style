//! Integration tests for the public URL helpers.

use std::error::Error as _;

use urltools::{join, normalize, same_origin};

#[test]
fn normalize_canonicalizes_scheme_host_port_and_path() {
    assert_eq!(
        normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
        "http://example.com/a/c"
    );
}

#[test]
fn normalize_keeps_non_default_port() {
    assert_eq!(
        normalize("https://example.com:8443/x").unwrap(),
        "https://example.com:8443/x"
    );
}

#[test]
fn normalize_drops_https_default_port_and_adds_root_path() {
    assert_eq!(
        normalize("https://example.com:443").unwrap(),
        "https://example.com/"
    );
}

#[test]
fn normalize_does_not_climb_above_root() {
    assert_eq!(normalize("http://a.com/../../x").unwrap(), "http://a.com/x");
}

#[test]
fn normalize_preserves_query_and_fragment() {
    assert_eq!(
        normalize("http://a.com/p/./q?A=B#Frag").unwrap(),
        "http://a.com/p/q?A=B#Frag"
    );
}

#[test]
fn normalize_rejects_relative_input() {
    let err = normalize("/just/a/path").unwrap_err();
    assert!(err.is_relative());
    assert_eq!(err.input(), "/just/a/path");
    assert!(err.to_string().contains("/just/a/path"));
    assert!(err.to_string().contains("relative URL without a base"));
}

#[test]
fn normalize_reports_reason_for_invalid_port() {
    let err = normalize("http://a.com:99999/").unwrap_err();
    assert!(!err.is_relative());
    assert!(err.to_string().contains("invalid port number"));
    assert!(err.source().is_some());
}

#[test]
fn normalize_reports_reason_for_invalid_host() {
    let err = normalize("http://exa mple.com/").unwrap_err();
    assert!(
        err.to_string()
            .contains("invalid international domain name")
    );
}

#[test]
fn join_resolves_parent_reference() {
    assert_eq!(
        join("https://a.com/x/y", "../z").unwrap(),
        "https://a.com/z"
    );
}

#[test]
fn join_resolves_sibling_and_query_references() {
    assert_eq!(join("https://a.com/x/y", "z").unwrap(), "https://a.com/x/z");
    assert_eq!(
        join("https://a.com/x/y", "?q=1").unwrap(),
        "https://a.com/x/y?q=1"
    );
    assert_eq!(
        join("https://a.com/x/y", "#top").unwrap(),
        "https://a.com/x/y#top"
    );
}

#[test]
fn join_resolves_scheme_relative_reference() {
    assert_eq!(
        join("https://a.com/x", "//b.com/p").unwrap(),
        "https://b.com/p"
    );
}

#[test]
fn join_absolute_reference_replaces_base() {
    assert_eq!(
        join("https://a.com/x", "HTTP://B.com:80/./p").unwrap(),
        "http://b.com/p"
    );
}

#[test]
fn join_rejects_relative_base() {
    let err = join("x/y", "z").unwrap_err();
    assert!(err.is_relative());
    assert_eq!(err.input(), "x/y");
}

#[test]
fn join_reports_invalid_reference() {
    let err = join("https://a.com/", "http://[::1/").unwrap_err();
    assert_eq!(err.input(), "http://[::1/");
    assert!(err.to_string().contains("invalid IPv6 address"));
}

#[test]
fn same_origin_counts_default_ports() {
    assert!(same_origin("https://a.com/x", "https://a.com:443/y").unwrap());
    assert!(same_origin("http://a.com:80", "http://a.com").unwrap());
}

#[test]
fn same_origin_ignores_case_path_query_and_fragment() {
    assert!(same_origin("HTTPS://A.COM/one?x#y", "https://a.com/two").unwrap());
}

#[test]
fn same_origin_differs_on_scheme_host_or_port() {
    assert!(!same_origin("https://a.com", "http://a.com").unwrap());
    assert!(!same_origin("https://a.com", "https://b.a.com").unwrap());
    assert!(!same_origin("https://a.com", "https://a.com:8443").unwrap());
    // Port 443 is only the default for https, not for http.
    assert!(!same_origin("http://a.com:443", "https://a.com").unwrap());
}

#[test]
fn same_origin_rejects_invalid_input() {
    let err = same_origin("https://a.com", "not a url").unwrap_err();
    assert_eq!(err.input(), "not a url");
    assert!(err.is_relative());
}
