//! Small text helpers.
//!
//! All functions take `&str`, so callers can pass string literals, `&String`
//! values, or borrowed struct fields directly (`&owned` or `&item.title`).

/// Converts `text` into a URL-friendly slug.
///
/// ASCII letters and digits are kept, with uppercase letters lowercased. Every
/// run of other characters (including non-ASCII characters) becomes a single
/// `-`, and leading and trailing `-` are removed.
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
/// assert_eq!(textkit::word_count("  one two\tthree\n"), 3);
/// ```
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Returns `true` if `word` appears in `text` as a whole word, ignoring ASCII
/// case.
///
/// Words are maximal runs of alphanumeric characters, so a match inside a
/// longer word does not count. An empty `word` never matches.
///
/// # Examples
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
        .any(|candidate| candidate.eq_ignore_ascii_case(word))
}

/// Returns the uppercased first character of each whitespace-separated part
/// of `name`.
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

    struct Article {
        title: String,
        author: String,
    }

    #[test]
    fn slugify_basic_example() {
        assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
    }

    #[test]
    fn slugify_collapses_runs_and_trims_separators() {
        assert_eq!(slugify("  --Rust   &&  Go--  "), "rust-go");
        assert_eq!(slugify("a___b"), "a-b");
    }

    #[test]
    fn slugify_treats_non_ascii_as_separator() {
        assert_eq!(slugify("Café au lait"), "caf-au-lait");
        assert_eq!(slugify("naïve"), "na-ve");
    }

    #[test]
    fn slugify_empty_and_symbol_only_inputs() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("!!! ???"), "");
    }

    #[test]
    fn word_count_counts_whitespace_separated_words() {
        assert_eq!(word_count("one two three"), 3);
        assert_eq!(word_count("  leading\tand\ntrailing  "), 3);
        assert_eq!(word_count("hello, world!"), 2);
    }

    #[test]
    fn word_count_empty_and_blank() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count(" \t\n "), 0);
    }

    #[test]
    fn contains_word_matches_whole_words_ignoring_case() {
        assert!(contains_word("the Cat sat", "cat"));
        assert!(contains_word("the cat sat", "CAT"));
        assert!(contains_word("cat, dog.", "dog"));
    }

    #[test]
    fn contains_word_rejects_partial_matches() {
        assert!(!contains_word("concatenate", "cat"));
        assert!(!contains_word("cats", "cat"));
        assert!(!contains_word("cat2", "cat"));
    }

    #[test]
    fn contains_word_edge_cases() {
        assert!(!contains_word("", "cat"));
        assert!(!contains_word("the cat", ""));
        assert!(!contains_word("the cat", "the cat"));
    }

    #[test]
    fn initials_basic_example() {
        assert_eq!(initials("ada lovelace"), "AL");
    }

    #[test]
    fn initials_handles_extra_whitespace_and_unicode() {
        assert_eq!(initials("  grace   brewster  hopper "), "GBH");
        assert_eq!(initials("émile zola"), "ÉZ");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn accepts_literals_owned_strings_and_struct_fields() {
        let owned = String::from("Owned String Value");
        assert_eq!(slugify(&owned), "owned-string-value");
        assert_eq!(word_count(&owned), 3);

        let article = Article {
            title: String::from("The Cat Returns"),
            author: String::from("ada lovelace"),
        };
        assert_eq!(slugify(&article.title), "the-cat-returns");
        assert!(contains_word(&article.title, "cat"));
        assert_eq!(initials(&article.author), "AL");

        let needle = String::from("returns");
        assert!(contains_word("the cat returns", &needle));
    }
}
