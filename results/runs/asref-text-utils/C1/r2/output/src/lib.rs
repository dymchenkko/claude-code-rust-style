//! Small text helpers.
//!
//! Every function takes `&str`, so callers can pass string literals, owned
//! `String`s (via `&s`, which deref-coerces to `&str`), or borrowed fields of
//! their own structs (`&person.name`) without allocating.

/// Converts `text` into a URL-friendly slug.
///
/// ASCII letters and digits are kept, with uppercase letters lowercased. Every
/// run of any other characters (including non-ASCII characters) becomes a
/// single `-`. Leading and trailing `-` are removed.
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
/// ```
pub fn slugify(text: &str) -> String {
    let mut slug = String::with_capacity(text.len());
    let mut pending_separator = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            if pending_separator && !slug.is_empty() {
                slug.push('-');
            }
            pending_separator = false;
            slug.push(c.to_ascii_lowercase());
        } else {
            pending_separator = true;
        }
    }
    slug
}

/// Returns the number of whitespace-separated words in `text`.
///
/// # Examples
///
/// ```
/// assert_eq!(textkit::word_count("  the quick\tbrown\nfox "), 4);
/// ```
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Returns whether `word` appears in `text` as a whole word, ignoring ASCII
/// case.
///
/// Words in `text` are maximal runs of alphanumeric characters. As a result,
/// an empty `word`, or one containing non-alphanumeric characters, never
/// matches.
///
/// # Examples
///
/// ```
/// assert!(textkit::contains_word("the Cat sat", "cat"));
/// assert!(!textkit::contains_word("concatenate", "cat"));
/// ```
pub fn contains_word(text: &str, word: &str) -> bool {
    !word.is_empty()
        && text
            .split(|c: char| !c.is_alphanumeric())
            .any(|candidate| candidate.eq_ignore_ascii_case(word))
}

/// Returns the uppercased first character of each whitespace-separated part
/// of `name`.
///
/// Uppercasing follows Unicode rules, so a single character may expand to
/// several (for example `'ß'` becomes `"SS"`).
///
/// # Examples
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
    }

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
    }

    #[test]
    fn slugify_trims_and_collapses_separators() {
        assert_eq!(slugify("  --Rust__is   FUN!!  "), "rust-is-fun");
    }

    #[test]
    fn slugify_treats_non_ascii_as_separator() {
        assert_eq!(slugify("café au lait"), "caf-au-lait");
    }

    #[test]
    fn slugify_empty_and_separator_only() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("!@#$ %^"), "");
    }

    #[test]
    fn word_count_counts_whitespace_separated_words() {
        assert_eq!(word_count("one two  three"), 3);
        assert_eq!(word_count(" \t\n "), 0);
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("hello, world!"), 2);
    }

    #[test]
    fn contains_word_matches_whole_words_ignoring_case() {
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
    }

    #[test]
    fn contains_word_empty_or_non_word_input() {
        assert!(!contains_word("the cat", ""));
        assert!(!contains_word("", ""));
        assert!(!contains_word("", "cat"));
        assert!(!contains_word("the cat sat", "cat sat"));
    }

    #[test]
    fn initials_basic() {
        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials("  grace   brewster  hopper "), "GBH");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn initials_non_ascii() {
        assert_eq!(initials("élodie ßmith"), "ÉSS");
    }

    #[test]
    fn accepts_literals_owned_strings_and_struct_fields() {
        let owned = String::from("Ada Lovelace");
        let person = Person {
            name: format!("{} {}", "grace", "hopper"),
        };

        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials(&owned), "AL");
        assert_eq!(initials(&person.name), "GH");

        assert_eq!(slugify(&owned), "ada-lovelace");
        assert_eq!(slugify(&person.name), "grace-hopper");
        assert_eq!(word_count(&person.name), 2);
        assert!(contains_word(&owned, "lovelace"));
        assert!(contains_word(&person.name, &String::from("Hopper")));
    }
}
