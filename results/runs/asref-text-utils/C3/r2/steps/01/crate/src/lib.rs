//! Small text helpers.
//!
//! This crate offers a handful of allocation-light string utilities:
//!
//! - [`slugify`] turns arbitrary text into a URL-friendly ASCII slug,
//! - [`word_count`] counts whitespace-separated words,
//! - [`contains_word`] checks for a whole-word, ASCII case-insensitive match,
//! - [`initials`] builds uppercased initials from a name.
//!
//! All functions accept `impl AsRef<str>`, so string literals, owned
//! [`String`]s, and borrowed fields of your own types can be passed directly.
//!
//! # Examples
//!
//! ```
//! let title = String::from("Hello, World! 2024");
//! assert_eq!(textkit::slugify(&title), "hello-world-2024");
//! assert_eq!(textkit::word_count(&title), 3);
//! assert!(textkit::contains_word(&title, "world"));
//! assert_eq!(textkit::initials("ada lovelace"), "AL");
//! ```

/// Converts `text` into a lowercase, hyphen-separated ASCII slug.
///
/// ASCII letters and digits are kept, with uppercase letters lowercased.
/// Every run of any other characters (including non-ASCII ones) becomes a
/// single `-`. Leading and trailing `-` are removed, so text without any
/// ASCII alphanumerics yields an empty string.
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
/// assert_eq!(textkit::slugify("  --Rust--  "), "rust");
/// assert_eq!(textkit::slugify("!!!"), "");
/// ```
#[must_use]
pub fn slugify(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    let mut slug = String::with_capacity(text.len());
    let mut pending_dash = false;

    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            // Only emit a separator between two kept runs, never at the start.
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(c.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }

    slug
}

/// Returns the number of whitespace-separated words in `text`.
///
/// Words are delimited by Unicode whitespace, as in [`str::split_whitespace`].
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::word_count("one  two\tthree\n"), 3);
/// assert_eq!(textkit::word_count("   "), 0);
/// ```
#[must_use]
pub fn word_count(text: impl AsRef<str>) -> usize {
    text.as_ref().split_whitespace().count()
}

/// Returns `true` if `word` occurs in `text` as a whole word, ignoring ASCII case.
///
/// Words in `text` are maximal runs of alphanumeric characters (as defined by
/// [`char::is_alphanumeric`]); everything else separates words. Consequently,
/// an empty `word`, or one containing non-alphanumeric characters such as
/// `"ice-cream"`, never matches.
///
/// # Examples
///
/// ```
/// assert!(textkit::contains_word("the Cat sat", "cat"));
/// assert!(!textkit::contains_word("concatenate", "cat"));
/// ```
#[must_use]
pub fn contains_word(text: impl AsRef<str>, word: impl AsRef<str>) -> bool {
    let word = word.as_ref();
    if word.is_empty() {
        return false;
    }
    text.as_ref()
        .split(|c: char| !c.is_alphanumeric())
        .any(|candidate| candidate.eq_ignore_ascii_case(word))
}

/// Returns the uppercased first character of each whitespace-separated part of `name`.
///
/// Uppercasing follows [`char::to_uppercase`], so a single character may
/// expand to several (e.g. `'ß'` becomes `"SS"`).
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::initials("ada lovelace"), "AL");
/// assert_eq!(textkit::initials("  grace   brewster murray hopper "), "GBMH");
/// assert_eq!(textkit::initials(""), "");
/// ```
#[must_use]
pub fn initials(name: impl AsRef<str>) -> String {
    name.as_ref()
        .split_whitespace()
        .filter_map(|part| part.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}
