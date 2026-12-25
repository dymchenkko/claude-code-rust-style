//! Small text helpers for slugs, word counting, word search, and initials.
//!
//! All functions accept any `impl AsRef<str>`, so string literals, owned
//! [`String`]s, and borrowed fields (`&my_struct.name`) can be passed directly.
//!
//! The helpers differ in what they consider a "word":
//!
//! - [`word_count`] and [`initials`] split on Unicode whitespace, so
//!   punctuation stays attached to its word (`"well-known"` is one word).
//! - [`contains_word`] treats words as maximal runs of alphanumeric
//!   characters, so punctuation separates words (`"cat,"` contains `"cat"`).
//!
//! # Examples
//!
//! ```
//! use textkit::{contains_word, initials, slugify, word_count};
//!
//! assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
//! assert_eq!(word_count("one two  three"), 3);
//! assert!(contains_word("the Cat sat", "cat"));
//! assert_eq!(initials("ada lovelace"), "AL");
//! ```

/// Converts `text` into a lowercase, dash-separated, URL-friendly slug.
///
/// ASCII letters and digits are kept, with uppercase letters lowercased. Every
/// run of other characters (including all non-ASCII characters) becomes a
/// single `-`. Leading and trailing dashes are removed, so text without any
/// ASCII alphanumerics yields an empty string.
///
/// # Examples
///
/// ```
/// use textkit::slugify;
///
/// assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
/// assert_eq!(slugify("  --Rust & Café--  "), "rust-caf");
/// assert_eq!(slugify("!!!"), "");
/// ```
#[must_use]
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
/// Words are separated by any amount of Unicode whitespace; leading and
/// trailing whitespace is ignored.
///
/// # Examples
///
/// ```
/// use textkit::word_count;
///
/// assert_eq!(word_count("  the quick\tbrown\nfox "), 4);
/// assert_eq!(word_count(""), 0);
/// ```
#[must_use]
pub fn word_count(text: impl AsRef<str>) -> usize {
    text.as_ref().split_whitespace().count()
}

/// Returns `true` if `word` appears in `text` as a whole word, ignoring ASCII case.
///
/// Words in `text` are maximal runs of alphanumeric characters (as defined by
/// [`char::is_alphanumeric`]); everything else separates words. Consequently,
/// an empty `word`, or one containing non-alphanumeric characters such as
/// spaces or hyphens, never matches.
///
/// Case folding applies to ASCII letters only; non-ASCII letters must match
/// exactly.
///
/// # Examples
///
/// ```
/// use textkit::contains_word;
///
/// assert!(contains_word("the Cat sat", "cat"));
/// assert!(contains_word("cats, dogs, and a CAT.", "Cat"));
/// assert!(!contains_word("concatenate", "cat"));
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
/// Uppercasing follows Unicode rules via [`char::to_uppercase`], so a single
/// character may expand to several (for example `ß` becomes `SS`).
///
/// # Examples
///
/// ```
/// use textkit::initials;
///
/// assert_eq!(initials("ada lovelace"), "AL");
/// assert_eq!(initials("  grace   brewster  hopper "), "GBH");
/// assert_eq!(initials(""), "");
/// ```
#[must_use]
pub fn initials(name: impl AsRef<str>) -> String {
    name.as_ref()
        .split_whitespace()
        .filter_map(|part| part.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}
