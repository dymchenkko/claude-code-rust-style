//! Small text helpers.
//!
//! Every function accepts `impl AsRef<str>`, so callers can pass string
//! literals, owned [`String`]s, or references to string fields of their own
//! types without converting first.
//!
//! ```
//! assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
//! assert_eq!(textkit::word_count(String::from("one two  three")), 3);
//! assert!(textkit::contains_word("the Cat sat", "cat"));
//! assert_eq!(textkit::initials("ada lovelace"), "AL");
//! ```

/// Converts text into a URL-friendly slug.
///
/// ASCII letters and digits are kept (uppercase letters are lowercased), and
/// every run of any other characters, including non-ASCII ones, is replaced by
/// a single `-`. Leading and trailing `-` are removed, so the result may be
/// empty if the input has no ASCII alphanumerics.
///
/// # Examples
///
/// ```
/// use textkit::slugify;
///
/// assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
/// assert_eq!(slugify("  --Rust & Go--  "), "rust-go");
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
/// Words are separated by any Unicode whitespace, as defined by
/// [`str::split_whitespace`]. Runs of whitespace count as a single separator.
///
/// # Examples
///
/// ```
/// use textkit::word_count;
///
/// assert_eq!(word_count("  one two\tthree\n"), 3);
/// assert_eq!(word_count(""), 0);
/// ```
#[must_use]
pub fn word_count(text: impl AsRef<str>) -> usize {
    text.as_ref().split_whitespace().count()
}

/// Returns `true` if `word` appears in `text` as a whole word, ignoring ASCII case.
///
/// Words in `text` are maximal runs of alphanumeric characters (see
/// [`char::is_alphanumeric`]); everything else separates them. Because of
/// that, a `word` that is empty or contains non-alphanumeric characters never
/// matches.
///
/// # Examples
///
/// ```
/// use textkit::contains_word;
///
/// assert!(contains_word("the Cat sat", "cat"));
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
/// Uppercasing uses full Unicode rules ([`char::to_uppercase`]), so a single
/// character may expand to several (for example `ß` becomes `SS`).
///
/// # Examples
///
/// ```
/// use textkit::initials;
///
/// assert_eq!(initials("ada lovelace"), "AL");
/// assert_eq!(initials("  grace   brewster hopper "), "GBH");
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

#[cfg(test)]
mod tests {
    use super::*;

    struct User {
        name: String,
        bio: String,
    }

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
    }

    #[test]
    fn slugify_trims_and_collapses_separators() {
        assert_eq!(slugify("--a__b  c--"), "a-b-c");
        assert_eq!(slugify("   "), "");
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("already-a-slug"), "already-a-slug");
    }

    #[test]
    fn slugify_treats_non_ascii_as_separator() {
        assert_eq!(slugify("Café Déjà vu"), "caf-d-j-vu");
        assert_eq!(slugify("日本"), "");
    }

    #[test]
    fn word_count_cases() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count(" \t\n "), 0);
        assert_eq!(word_count("one"), 1);
        assert_eq!(word_count("  one  two\tthree\nfour "), 4);
        assert_eq!(word_count("don't stop-me now"), 3);
    }

    #[test]
    fn contains_word_matches_whole_words_ignoring_case() {
        assert!(contains_word("the Cat sat", "cat"));
        assert!(contains_word("the cat sat", "CAT"));
        assert!(contains_word("cat", "cat"));
        assert!(contains_word("(cat), dog", "cat"));
        assert!(contains_word("hello,world", "world"));
    }

    #[test]
    fn contains_word_rejects_partial_and_degenerate() {
        assert!(!contains_word("concatenate", "cat"));
        assert!(!contains_word("cats", "cat"));
        assert!(!contains_word("cat2", "cat"));
        assert!(!contains_word("", "cat"));
        assert!(!contains_word("a b", ""));
        assert!(!contains_word("a b", "a b"));
    }

    #[test]
    fn contains_word_unicode_letters_are_word_characters() {
        assert!(!contains_word("caté", "cat"));
        assert!(contains_word("über cat", "über"));
    }

    #[test]
    fn initials_cases() {
        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials("Ada"), "A");
        assert_eq!(initials("  alan   mathison turing "), "AMT");
        assert_eq!(initials(""), "");
        assert_eq!(initials("émile zola"), "ÉZ");
        assert_eq!(initials("ßa b"), "SSB");
    }

    #[test]
    fn accepts_various_string_sources() {
        let owned = String::from("Hello World");
        let user = User {
            name: "ada lovelace".to_owned(),
            bio: "Wrote the first program".to_owned(),
        };

        // Literals.
        assert_eq!(slugify("Hello World"), "hello-world");
        // Owned strings, by reference and by value.
        assert_eq!(slugify(&owned), "hello-world");
        assert_eq!(word_count(&owned), 2);
        assert_eq!(slugify(owned.clone()), "hello-world");
        // Struct fields.
        assert_eq!(initials(&user.name), "AL");
        assert_eq!(word_count(&user.bio), 4);
        assert!(contains_word(&user.bio, "first"));
        assert!(contains_word(&user.bio, String::from("PROGRAM")));
        // The struct is still usable after borrowing its fields.
        assert_eq!(user.name, "ada lovelace");
    }
}
