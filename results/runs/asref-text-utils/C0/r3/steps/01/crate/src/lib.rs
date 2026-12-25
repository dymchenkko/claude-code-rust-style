//! Small text helpers.
//!
//! All functions take `&str`, so they accept string literals, `&String`
//! (via deref coercion), and borrowed struct fields (`&user.name`) alike.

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

/// Returns `true` if `word` appears in `text` as a whole word, ignoring ASCII case.
///
/// Words are maximal runs of alphanumeric characters, so `"cat"` matches in
/// `"the Cat sat"` but not in `"concatenate"`. An empty `word` never matches.
///
/// ```
/// assert!(textkit::contains_word("the Cat sat", "cat"));
/// assert!(!textkit::contains_word("concatenate", "cat"));
/// ```
pub fn contains_word(text: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    text.split(|c: char| !c.is_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case(word))
}

/// Returns the uppercased first character of each whitespace-separated part of `name`.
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
    }

    #[test]
    fn slugify_trims_and_collapses() {
        assert_eq!(slugify("  --Rust   is__FUN!!  "), "rust-is-fun");
        assert_eq!(slugify("a---b"), "a-b");
    }

    #[test]
    fn slugify_non_ascii_is_separator() {
        assert_eq!(slugify("café au lait"), "caf-au-lait");
        assert_eq!(slugify("naïve"), "na-ve");
    }

    #[test]
    fn slugify_empty_and_all_separators() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("!!! ???"), "");
    }

    #[test]
    fn word_count_cases() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("   \t\n"), 0);
        assert_eq!(word_count("one"), 1);
        assert_eq!(word_count("  one two\tthree\nfour  "), 4);
        assert_eq!(word_count("hello, world!"), 2);
    }

    #[test]
    fn contains_word_matches_whole_words_case_insensitively() {
        assert!(contains_word("the Cat sat", "cat"));
        assert!(contains_word("the cat sat", "CAT"));
        assert!(contains_word("cat", "cat"));
        assert!(contains_word("(cat), dog", "cat"));
    }

    #[test]
    fn contains_word_rejects_partial_matches() {
        assert!(!contains_word("concatenate", "cat"));
        assert!(!contains_word("cats", "cat"));
        assert!(!contains_word("cat2", "cat"));
        assert!(!contains_word("", "cat"));
    }

    #[test]
    fn contains_word_empty_or_non_word_needle() {
        assert!(!contains_word("the cat", ""));
        assert!(!contains_word("a  b", ""));
        assert!(!contains_word("the cat sat", "cat sat"));
    }

    #[test]
    fn contains_word_unicode_alphanumerics_are_word_chars() {
        // 'é' is alphanumeric, so "café" is one word and "caf" is not in it.
        assert!(!contains_word("café", "caf"));
        assert!(contains_word("un café noir", "café"));
    }

    #[test]
    fn initials_cases() {
        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials("  Grace   Brewster  hopper "), "GBH");
        assert_eq!(initials(""), "");
        assert_eq!(initials("élodie"), "É");
    }

    #[test]
    fn accepts_various_string_sources() {
        let owned = String::from("Hello, World! 2024");
        assert_eq!(slugify(&owned), "hello-world-2024");
        assert_eq!(word_count(&owned), 3);

        let built = format!("{} {}", "ada", "lovelace");
        assert_eq!(initials(&built), "AL");

        let p = Person {
            name: "Ada Lovelace".to_string(),
            bio: "Wrote the first algorithm for a machine".to_string(),
        };
        assert_eq!(initials(&p.name), "AL");
        assert_eq!(slugify(&p.name), "ada-lovelace");
        assert!(contains_word(&p.bio, "ALGORITHM"));
        let needle = String::from("machine");
        assert!(contains_word(&p.bio, &needle));
        assert_eq!(word_count(&p.bio), 7);
    }
}
