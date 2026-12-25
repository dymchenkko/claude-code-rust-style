//! Small text helpers shared across services.
//!
//! Every function accepts any string-like input via [`AsRef<str>`], so callers can pass
//! string literals, owned [`String`]s, `&String` fields of their own structs, or anything
//! else that can be viewed as a `&str`.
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

/// Converts text into a URL-friendly slug.
///
/// ASCII letters and digits are kept, with uppercase letters lowercased. Every run of
/// other characters (including non-ASCII characters) becomes a single `-`, and leading
/// and trailing `-` are removed. Text without any ASCII letters or digits yields an
/// empty string.
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
/// assert_eq!(textkit::slugify("  --Rust__Lang--  "), "rust-lang");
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

/// Counts the whitespace-separated words in text.
///
/// Whitespace is determined by Unicode's `White_Space` property, as in
/// [`str::split_whitespace`]. Runs of whitespace count as a single separator.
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

/// Checks whether `word` appears in text as a whole word, ignoring ASCII case.
///
/// Words in `text` are maximal runs of alphanumeric characters (per
/// [`char::is_alphanumeric`]). The comparison ignores ASCII case only; non-ASCII
/// characters must match exactly. Since a word never contains non-alphanumeric
/// characters, an empty `word` or one containing such characters never matches.
///
/// # Examples
///
/// ```
/// assert!(textkit::contains_word("the Cat sat", "cat"));
/// assert!(!textkit::contains_word("concatenate", "cat"));
/// ```
pub fn contains_word(text: impl AsRef<str>, word: impl AsRef<str>) -> bool {
    let word = word.as_ref();
    text.as_ref()
        .split(|c: char| !c.is_alphanumeric())
        .any(|candidate| !candidate.is_empty() && candidate.eq_ignore_ascii_case(word))
}

/// Builds initials from the first character of each whitespace-separated part.
///
/// Each initial is uppercased using full Unicode case mapping, so a single character
/// may expand to several (for example `ß` becomes `SS`).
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Person {
        name: String,
        bio: String,
    }

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
    }

    #[test]
    fn slugify_trims_and_collapses_separators() {
        assert_eq!(slugify("  --Rust__Lang--  "), "rust-lang");
        assert_eq!(slugify("a   b"), "a-b");
    }

    #[test]
    fn slugify_treats_non_ascii_as_separator() {
        assert_eq!(slugify("Crème brûlée"), "cr-me-br-l-e");
        assert_eq!(slugify("日本"), "");
    }

    #[test]
    fn slugify_empty_and_separator_only() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("!!! ---"), "");
    }

    #[test]
    fn word_count_cases() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("   "), 0);
        assert_eq!(word_count("one"), 1);
        assert_eq!(word_count("  one two\tthree\nfour  "), 4);
        assert_eq!(word_count("don't stop"), 2);
    }

    #[test]
    fn contains_word_matches_whole_words_ignoring_case() {
        assert!(contains_word("the Cat sat", "cat"));
        assert!(contains_word("the cat sat", "CAT"));
        assert!(contains_word("cat", "cat"));
        assert!(contains_word("(cat), dog", "cat"));
        assert!(contains_word("foo-cat-bar", "cat"));
    }

    #[test]
    fn contains_word_rejects_partial_matches() {
        assert!(!contains_word("concatenate", "cat"));
        assert!(!contains_word("cats", "cat"));
        assert!(!contains_word("", "cat"));
    }

    #[test]
    fn contains_word_non_word_needles_never_match() {
        assert!(!contains_word("the cat sat", ""));
        assert!(!contains_word("a  b", ""));
        assert!(!contains_word("the cat sat", "cat sat"));
    }

    #[test]
    fn contains_word_unicode_alphanumerics_form_words() {
        assert!(!contains_word("caté", "cat"));
        assert!(contains_word("un café noir", "café"));
    }

    #[test]
    fn initials_cases() {
        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials("  grace   brewster hopper "), "GBH");
        assert_eq!(initials("cher"), "C");
        assert_eq!(initials(""), "");
        assert_eq!(initials("élodie ßmith"), "ÉSS");
    }

    #[test]
    fn accepts_various_string_types() {
        let owned = String::from("Hello World");
        let person = Person {
            name: "ada lovelace".to_owned(),
            bio: "Wrote the first program".to_owned(),
        };

        // Literals, owned strings, borrowed strings, and struct fields.
        assert_eq!(slugify("Hello World"), "hello-world");
        assert_eq!(slugify(owned.clone()), "hello-world");
        assert_eq!(slugify(&owned), "hello-world");
        assert_eq!(slugify(owned.as_str()), "hello-world");

        assert_eq!(initials(&person.name), "AL");
        assert_eq!(word_count(&person.bio), 4);
        assert!(contains_word(&person.bio, "FIRST"));
        assert!(contains_word(&person.bio, String::from("program")));
        assert_eq!(slugify(person.name), "ada-lovelace");
    }
}
