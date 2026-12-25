#[macro_use]
mod support;

use urltools::{join, normalize, same_origin};

#[test]
fn normalizes() {
    assert_eq!(v!(normalize("HTTP://Example.COM:80/a/./b/../c")), "http://example.com/a/c");
    assert_eq!(v!(normalize("https://example.com:443")), "https://example.com/");
    let owned = String::from("https://example.com:8443/x");
    assert_eq!(v!(normalize(&owned)), "https://example.com:8443/x");
}

#[test]
fn joins() {
    assert_eq!(v!(join("https://a.com/x/y", "../z")), "https://a.com/z");
    assert_eq!(v!(join("https://a.com/x/y", "q?k=1")), "https://a.com/x/q?k=1");
    assert_eq!(v!(join("https://a.com/x", "https://b.org/")), "https://b.org/");
}

#[test]
fn origins() {
    let same: bool = v!(same_origin("https://a.com/x", "https://a.com:443/y"));
    assert!(same);
    let other_port: bool = v!(same_origin("https://a.com/", "https://a.com:8443/"));
    assert!(!other_port);
    let other_scheme: bool = v!(same_origin("http://a.com/", "https://a.com/"));
    assert!(!other_scheme);
}

#[test]
fn reports_invalid_urls() {
    assert!(failed!(normalize("not a url")));
    assert!(failed!(normalize("/relative/only")));
    assert!(failed!(join("not a base", "x")));
}
