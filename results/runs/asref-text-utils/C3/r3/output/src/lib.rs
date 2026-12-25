//! Small text helpers.
//!
//! All functions accept any `impl AsRef<str>`, so string literals, owned
//! [`String`]s, and borrowed fields (`&my_struct.name`) all work directly.
//!
//! # Examples
//!
//! ```
//! assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
//! assert_eq!(textkit::word_count("one two  three"), 3);
//! assert!(textkit::contains_word("the Cat sat", "cat"));
//! assert_eq!(textkit::initials("ada lovelace"), "AL");
//! ```

/// Converts `text` into a lowercase, dash-separated URL slug.
///
/// ASCII letters and digits are kept, with uppercase letters lowercased. Every
/// run of other characters (including all non-ASCII characters) becomes a
/// single `-`, and leading and trailing dashes are removed.
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
/// assert_eq!(textkit::slugify("  --Rust--  "), "rust");
/// ```
pub fn slugify(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    let mut slug = String::with_capacity(text.len());
    let mut pending_dash = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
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
/// Words are split on Unicode whitespace, so repeated or surrounding
/// whitespace does not produce empty words.
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::word_count("  one two\tthree\n"), 3);
/// assert_eq!(textkit::word_count(""), 0);
/// ```
pub fn word_count(text: impl AsRef<str>) -> usize {
    text.as_ref().split_whitespace().count()
}

/// Returns `true` if `word` occurs in `text` as a whole word, ignoring ASCII case.
///
/// Words in `text` are maximal runs of alphanumeric characters, so `"cat"`
/// matches in `"the Cat sat"` but not in `"concatenate"`. An empty `word`, or
/// one containing non-alphanumeric characters, never matches.
///
/// # Examples
///
/// ```
/// assert!(textkit::contains_word("the Cat sat", "cat"));
/// assert!(!textkit::contains_word("concatenate", "cat"));
/// ```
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
/// Uppercasing follows Unicode rules, so a single character may expand to
/// several (for example `ß` becomes `SS`).
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::initials("ada lovelace"), "AL");
/// assert_eq!(textkit::initials("  grace   brewster hopper "), "GBH");
/// ```
pub fn initials(name: impl AsRef<str>) -> String {
    name.as_ref()
        .split_whitespace()
        .filter_map(|part| part.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}
