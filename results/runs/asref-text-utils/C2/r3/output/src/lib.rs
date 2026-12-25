//! Small text helpers.
//!
//! All functions accept any `impl AsRef<str>`, so string literals, owned
//! [`String`]s, borrowed `&String` fields, and other string-like types can be
//! passed directly without conversion.
//!
//! ```
//! assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
//! assert_eq!(textkit::word_count("one two  three"), 3);
//! assert!(textkit::contains_word("the Cat sat", "cat"));
//! assert_eq!(textkit::initials("ada lovelace"), "AL");
//! ```

/// Converts text into a URL-friendly slug.
///
/// ASCII letters and digits are kept, with uppercase ASCII letters lowercased.
/// Every run of any other characters (including whitespace, punctuation, and
/// all non-ASCII characters) is replaced by a single `-`. Leading and trailing
/// `-` are removed, so the result never starts or ends with `-`.
///
/// Returns an empty string if `text` contains no ASCII letters or digits.
///
/// # Examples
///
/// ```
/// use textkit::slugify;
///
/// assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
/// assert_eq!(slugify("  --Rust__Is   Fun--  "), "rust-is-fun");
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

/// Counts the whitespace-separated words in `text`.
///
/// Words are separated by one or more Unicode whitespace characters, as
/// defined by [`str::split_whitespace`]. Leading and trailing whitespace is
/// ignored.
///
/// # Examples
///
/// ```
/// use textkit::word_count;
///
/// assert_eq!(word_count("the quick  brown\tfox\n"), 4);
/// assert_eq!(word_count("   "), 0);
/// ```
#[must_use]
pub fn word_count(text: impl AsRef<str>) -> usize {
    text.as_ref().split_whitespace().count()
}

/// Returns `true` if `word` appears in `text` as a whole word, ignoring ASCII case.
///
/// Words in `text` are maximal runs of alphanumeric characters (as defined by
/// [`char::is_alphanumeric`]); everything else is a separator. A match must
/// cover an entire word, so `"cat"` matches in `"the Cat sat"` but not in
/// `"concatenate"`.
///
/// Because words never contain separators, this returns `false` if `word` is
/// empty or contains any non-alphanumeric character.
///
/// # Examples
///
/// ```
/// use textkit::contains_word;
///
/// assert!(contains_word("the Cat sat", "cat"));
/// assert!(!contains_word("concatenate", "cat"));
/// assert!(!contains_word("the cat sat", ""));
/// ```
#[must_use]
pub fn contains_word(text: impl AsRef<str>, word: impl AsRef<str>) -> bool {
    let word = word.as_ref();
    text.as_ref()
        .split(|c: char| !c.is_alphanumeric())
        .any(|candidate| !candidate.is_empty() && candidate.eq_ignore_ascii_case(word))
}

/// Returns the uppercased first character of each whitespace-separated part of `name`.
///
/// Parts are separated as in [`str::split_whitespace`]. Each first character
/// is uppercased with [`char::to_uppercase`], which may yield more than one
/// character for some non-ASCII letters (for example `'ß'` becomes `"SS"`).
///
/// Returns an empty string if `name` is empty or contains only whitespace.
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

    struct Person {
        name: String,
        bio: String,
    }

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
    }

    #[test]
    fn slugify_collapses_and_trims_separators() {
        assert_eq!(slugify("  --Rust__Is   Fun--  "), "rust-is-fun");
        assert_eq!(slugify("a---b"), "a-b");
    }

    #[test]
    fn slugify_empty_and_separator_only() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("!@# $%^"), "");
    }

    #[test]
    fn slugify_non_ascii_is_separator() {
        assert_eq!(slugify("Crème Brûlée"), "cr-me-br-l-e");
        assert_eq!(slugify("日本 v2"), "v2");
    }

    #[test]
    fn slugify_already_slug() {
        assert_eq!(slugify("already-a-slug"), "already-a-slug");
    }

    #[test]
    fn word_count_cases() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("   \t\n"), 0);
        assert_eq!(word_count("one"), 1);
        assert_eq!(word_count("  one  two\tthree\nfour "), 4);
        assert_eq!(word_count("hello, world!"), 2);
    }

    #[test]
    fn contains_word_whole_word_case_insensitive() {
        assert!(contains_word("the Cat sat", "cat"));
        assert!(contains_word("the cat sat", "CAT"));
        assert!(contains_word("cat", "cat"));
        assert!(contains_word("(cat), dog.", "cat"));
    }

    #[test]
    fn contains_word_rejects_substrings() {
        assert!(!contains_word("concatenate", "cat"));
        assert!(!contains_word("cats", "cat"));
        assert!(!contains_word("bobcat", "cat"));
    }

    #[test]
    fn contains_word_digits_are_word_characters() {
        assert!(contains_word("route 66 north", "66"));
        assert!(!contains_word("cat2", "cat"));
    }

    #[test]
    fn contains_word_unicode_letters_are_word_characters() {
        assert!(!contains_word("caté", "cat"));
        assert!(contains_word("un café noir", "café"));
    }

    #[test]
    fn contains_word_empty_or_non_word_needle() {
        assert!(!contains_word("the cat sat", ""));
        assert!(!contains_word("", ""));
        assert!(!contains_word("the cat sat", "cat sat"));
    }

    #[test]
    fn initials_cases() {
        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials("  grace   brewster hopper "), "GBH");
        assert_eq!(initials("Plato"), "P");
        assert_eq!(initials(""), "");
        assert_eq!(initials("   "), "");
        assert_eq!(initials("émile zola"), "ÉZ");
        assert_eq!(initials("ß x"), "SSX");
    }

    #[test]
    fn accepts_many_string_sources() {
        let owned = String::from("Hello World");
        let person = Person {
            name: "ada lovelace".to_owned(),
            bio: "Wrote the first program".to_owned(),
        };

        // Literals, owned strings (by value and by reference), and struct fields.
        assert_eq!(slugify("Hello World"), "hello-world");
        assert_eq!(slugify(&owned), "hello-world");
        assert_eq!(slugify(owned.clone()), "hello-world");
        assert_eq!(word_count(&person.bio), 4);
        assert!(contains_word(&person.bio, "first"));
        assert!(contains_word(person.bio.as_str(), String::from("PROGRAM")));
        assert_eq!(initials(&person.name), "AL");

        // Fields remain usable after borrowing.
        assert_eq!(person.name, "ada lovelace");
    }
}
