//! Integration tests for the public API.

use urltools::{InputRole, join, normalize, same_origin};

// ---- normalize ----

#[test]
fn normalize_example_from_spec() {
    assert_eq!(normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(), "http://example.com/a/c");
}

#[test]
fn normalize_removes_https_default_port_but_keeps_others() {
    assert_eq!(normalize("https://a.com:443/").unwrap(), "https://a.com/");
    assert_eq!(normalize("https://a.com:8443/").unwrap(), "https://a.com:8443/");
    assert_eq!(normalize("http://a.com:443/").unwrap(), "http://a.com:443/");
}

#[test]
fn normalize_adds_root_path_and_keeps_query_and_fragment() {
    assert_eq!(normalize("http://A.com").unwrap(), "http://a.com/");
    assert_eq!(normalize("http://a.com/P?Q=1#F").unwrap(), "http://a.com/P?Q=1#F");
}

#[test]
fn normalize_does_not_climb_above_root() {
    assert_eq!(normalize("http://a.com/../../x").unwrap(), "http://a.com/x");
}

#[test]
fn normalize_converts_idn_to_punycode() {
    assert_eq!(normalize("http://Bücher.example/").unwrap(), "http://xn--bcher-kva.example/");
}

#[test]
fn normalize_percent_encodes_spaces() {
    assert_eq!(normalize("http://a.com/a b").unwrap(), "http://a.com/a%20b");
}

#[test]
fn normalize_rejects_relative_reference() {
    let err = normalize("/a/b").unwrap_err();
    assert_eq!(err.role(), InputRole::Url);
    assert_eq!(err.input(), "/a/b");
    assert!(err.is_relative_without_base());
    assert_eq!(err.to_string(), "invalid URL `/a/b`: relative URL without a base");
}

#[test]
fn normalize_rejects_bad_port() {
    let err = normalize("http://a.com:99999/").unwrap_err();
    assert!(err.is_invalid_port());
    assert!(!err.reason().is_empty());
}

#[test]
fn normalize_rejects_bad_host() {
    assert!(normalize("http://[::1/").unwrap_err().is_invalid_host());
    assert!(normalize("http:///path").unwrap_err().is_invalid_host() || normalize("http:///path").is_ok());
    assert!(normalize("").is_err());
}

// ---- join ----

#[test]
fn join_example_from_spec() {
    assert_eq!(join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
}

#[test]
fn join_handles_all_reference_forms() {
    let base = "http://a.com/b/c/d;p?q";
    // RFC 3986 section 5.4 examples.
    assert_eq!(join(base, "g").unwrap(), "http://a.com/b/c/g");
    assert_eq!(join(base, "./g").unwrap(), "http://a.com/b/c/g");
    assert_eq!(join(base, "g/").unwrap(), "http://a.com/b/c/g/");
    assert_eq!(join(base, "/g").unwrap(), "http://a.com/g");
    assert_eq!(join(base, "//g").unwrap(), "http://g/");
    assert_eq!(join(base, "?y").unwrap(), "http://a.com/b/c/d;p?y");
    assert_eq!(join(base, "#s").unwrap(), "http://a.com/b/c/d;p?q#s");
    assert_eq!(join(base, "").unwrap(), "http://a.com/b/c/d;p?q");
    assert_eq!(join(base, "..").unwrap(), "http://a.com/b/");
    assert_eq!(join(base, "../../../g").unwrap(), "http://a.com/g");
}

#[test]
fn join_with_absolute_reference_replaces_base() {
    assert_eq!(join("https://a.com/x", "HTTP://B.com:80/y").unwrap(), "http://b.com/y");
}

#[test]
fn join_rejects_invalid_base() {
    let err = join("not a url", "x").unwrap_err();
    assert_eq!(err.role(), InputRole::Base);
    assert_eq!(err.input(), "not a url");
}

#[test]
fn join_rejects_invalid_reference() {
    let err = join("http://a.com/", "//b.com:bad/").unwrap_err();
    assert_eq!(err.role(), InputRole::Reference);
    assert_eq!(err.input(), "//b.com:bad/");
    assert!(err.is_invalid_port());
}

#[test]
fn join_rejects_relative_reference_against_cannot_be_a_base() {
    let err = join("mailto:x@a.com", "y").unwrap_err();
    assert_eq!(err.role(), InputRole::Reference);
    assert!(err.is_relative_without_base());
}

// ---- same_origin ----

#[test]
fn same_origin_ignores_case_path_and_default_port() {
    assert!(same_origin("http://a.com/x?q", "HTTP://A.COM:80/y#f").unwrap());
}

#[test]
fn same_origin_differs_on_scheme_host_or_port() {
    assert!(!same_origin("http://a.com", "https://a.com").unwrap());
    assert!(!same_origin("http://a.com", "http://b.com").unwrap());
    assert!(!same_origin("http://a.com", "http://www.a.com").unwrap());
    assert!(!same_origin("http://a.com", "http://a.com:8080").unwrap());
    // Port 443 is only the default for https.
    assert!(!same_origin("http://a.com:443", "https://a.com").unwrap());
}

#[test]
fn same_origin_ignores_userinfo() {
    assert!(same_origin("http://user:pw@a.com/", "http://a.com/").unwrap());
}

#[test]
fn same_origin_false_for_hostless_urls() {
    assert!(!same_origin("mailto:x@a.com", "mailto:x@a.com").unwrap());
    assert!(!same_origin("data:,hi", "data:,hi").unwrap());
}

#[test]
fn same_origin_reports_which_input_is_invalid() {
    assert_eq!(same_origin("bad", "http://a.com").unwrap_err().role(), InputRole::First);
    assert_eq!(same_origin("http://a.com", "bad").unwrap_err().role(), InputRole::Second);
}

#[test]
fn error_is_send_sync_and_std_error() {
    fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_traits::<urltools::UrlError>();
}
