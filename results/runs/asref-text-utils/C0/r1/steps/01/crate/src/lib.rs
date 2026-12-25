//! Small text helpers.
//!
//! All functions take `&str`, so they accept string literals directly, and
//! `String`s or struct fields via a borrow (`&owned`, `&self.name`) thanks to
//! deref coercion. Nothing is consumed or copied on the way in.

/// Converts `text` into a URL-friendly slug.
///
/// ASCII letters and digits are kept (uppercase is lowercased); every run of
/// any other characters becomes a single `-`. Leading and trailing `-` are
/// removed.
///
/// ```
/// assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
/// ```
pub fn slugify(text: &str) -> String {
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
/// ```
/// assert_eq!(textkit::word_count("  one two\tthree\n"), 3);
/// ```
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Returns `true` if `word` appears in `text` as a whole word, ignoring ASCII
/// case.
///
/// Words are maximal runs of alphanumeric characters, so `"cat"` matches in
/// `"the Cat sat"` but not in `"concatenate"`. An empty `word`, or one that
/// contains non-alphanumeric characters, can never match.
///
/// ```
/// assert!(textkit::contains_word("the Cat sat", "cat"));
/// assert!(!textkit::contains_word("concatenate", "cat"));
/// ```
pub fn contains_word(text: &str, word: &str) -> bool {
    !word.is_empty()
        && text
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.eq_ignore_ascii_case(word))
}

/// Returns the uppercased first character of each whitespace-separated part
/// of `name`.
///
/// ```
/// assert_eq!(textkit::initials("ada lovelace"), "AL");
/// ```
pub fn initials(name: &str) -> String {
    name.split_whitespace()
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
        assert_eq!(slugify("already-a-slug"), "already-a-slug");
        assert_eq!(slugify("MiXeD CaSe"), "mixed-case");
    }

    #[test]
    fn slugify_collapses_and_trims() {
        assert_eq!(slugify("  --a__b--  "), "a-b");
        assert_eq!(slugify("a   !!!   b"), "a-b");
        assert_eq!(slugify("!!!"), "");
        assert_eq!(slugify(""), "");
    }

    #[test]
    fn slugify_non_ascii_is_separator() {
        assert_eq!(slugify("café au lait"), "caf-au-lait");
        assert_eq!(slugify("naïve"), "na-ve");
        assert_eq!(slugify("日本"), "");
    }

    #[test]
    fn word_count_cases() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("   \t\n "), 0);
        assert_eq!(word_count("one"), 1);
        assert_eq!(word_count("  one two\tthree\nfour  "), 4);
        assert_eq!(word_count("hello, world!"), 2);
    }

    #[test]
    fn contains_word_whole_words_only() {
        assert!(contains_word("the Cat sat", "cat"));
        assert!(contains_word("the cat sat", "CAT"));
        assert!(contains_word("cat", "cat"));
        assert!(contains_word("a cat, a dog.", "cat"));
        assert!(contains_word("(cat)", "cat"));
        assert!(!contains_word("concatenate", "cat"));
        assert!(!contains_word("cats", "cat"));
        assert!(!contains_word("bobcat", "cat"));
        assert!(!contains_word("", "cat"));
    }

    #[test]
    fn contains_word_digits_and_unicode() {
        assert!(contains_word("version 2 released", "2"));
        assert!(!contains_word("cat2 sat", "cat"));
        // Non-ASCII letters are alphanumeric, so they join words.
        assert!(!contains_word("caté", "cat"));
        assert!(contains_word("le café noir", "café"));
    }

    #[test]
    fn contains_word_degenerate_word() {
        assert!(!contains_word("a b", ""));
        assert!(!contains_word("", ""));
        assert!(!contains_word("a b", "a b"));
    }

    #[test]
    fn initials_cases() {
        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials("  grace   brewster  hopper "), "GBH");
        assert_eq!(initials("Alan"), "A");
        assert_eq!(initials(""), "");
        assert_eq!(initials("émile zola"), "ÉZ");
    }

    #[test]
    fn accepts_literals_owned_strings_and_fields() {
        let owned = String::from("Ada Lovelace");
        let person = Person {
            name: format!("{} {}", "grace", "hopper"),
            bio: "Wrote the first compiler".to_string(),
        };

        assert_eq!(slugify("Ada Lovelace"), "ada-lovelace");
        assert_eq!(slugify(&owned), "ada-lovelace");
        assert_eq!(slugify(&person.name), "grace-hopper");

        assert_eq!(word_count(&owned), 2);
        assert_eq!(word_count(&person.bio), 4);

        assert!(contains_word(&person.bio, "compiler"));
        let needle = String::from("FIRST");
        assert!(contains_word(&person.bio, &needle));

        assert_eq!(initials(&owned), "AL");
        assert_eq!(initials(&person.name), "GH");

        // Inputs are only borrowed and remain usable.
        assert_eq!(owned, "Ada Lovelace");
        assert_eq!(person.name, "grace hopper");
    }
}
