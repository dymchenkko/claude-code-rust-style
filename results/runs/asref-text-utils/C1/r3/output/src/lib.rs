//! Small text helpers.
//!
//! Every function takes `&str`. String literals are already `&str`, and
//! `&String` (including `&my_struct.field`) coerces to `&str` automatically,
//! so callers can pass text from any source without converting it.

/// Converts `text` into a URL-friendly slug.
///
/// ASCII letters and digits are kept, with uppercase letters lowercased.
/// Every run of other characters becomes a single `-`, and leading and
/// trailing `-` are removed.
///
/// # Examples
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
/// Words are maximal runs of alphanumeric characters. An empty `word` never
/// matches, and neither does a `word` containing non-alphanumeric characters,
/// since such a string cannot be a single word.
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
        assert_eq!(slugify("  --Rust__is   FUN!!  "), "rust-is-fun");
    }

    #[test]
    fn slugify_treats_non_ascii_as_separator() {
        assert_eq!(slugify("café au lait"), "caf-au-lait");
    }

    #[test]
    fn slugify_empty_and_separator_only() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("!!! ???"), "");
    }

    #[test]
    fn word_count_counts_whitespace_separated_words() {
        assert_eq!(word_count("one two three"), 3);
        assert_eq!(word_count("  spaced\t\nout  "), 2);
        assert_eq!(word_count("hello, world!"), 2);
    }

    #[test]
    fn word_count_empty() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("   \t\n"), 0);
    }

    #[test]
    fn contains_word_ignores_ascii_case() {
        assert!(contains_word("the Cat sat", "cat"));
        assert!(contains_word("the cat sat", "CAT"));
    }

    #[test]
    fn contains_word_requires_whole_word() {
        assert!(!contains_word("concatenate", "cat"));
        assert!(!contains_word("cats", "cat"));
        assert!(contains_word("cat-like", "cat"));
        assert!(contains_word("(cat)", "cat"));
        assert!(contains_word("cat", "cat"));
    }

    #[test]
    fn contains_word_digits_are_word_characters() {
        assert!(!contains_word("cat9", "cat"));
        assert!(contains_word("route 66", "66"));
    }

    #[test]
    fn contains_word_empty_or_invalid_word() {
        assert!(!contains_word("the cat sat", ""));
        assert!(!contains_word("", ""));
        assert!(!contains_word("the cat sat", "cat sat"));
    }

    #[test]
    fn initials_basic() {
        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials("  Grace   brewster murray hopper "), "GBMH");
    }

    #[test]
    fn initials_empty_and_unicode() {
        assert_eq!(initials(""), "");
        assert_eq!(initials("émile zola"), "ÉZ");
    }

    #[test]
    fn accepts_literals_owned_strings_and_struct_fields() {
        let owned = String::from("Ada Lovelace");
        let person = Person {
            name: format!("{} {}", "grace", "hopper"),
            bio: String::from("Wrote the first compiler."),
        };

        assert_eq!(initials("ada lovelace"), "AL");
        assert_eq!(initials(&owned), "AL");
        assert_eq!(initials(&person.name), "GH");

        assert_eq!(slugify(&owned), "ada-lovelace");
        assert_eq!(word_count(&person.bio), 4);
        assert!(contains_word(&person.bio, "COMPILER"));
        let query = String::from("ada");
        assert!(contains_word(&owned, &query));
    }
}
