//! Small text helpers.
//!
//! Every function takes `impl AsRef<str>`, so callers can pass string
//! literals, owned `String`s, or borrowed fields (`&person.name`) directly.

/// Converts `text` into a URL-friendly slug.
///
/// ASCII letters and digits are kept (uppercase is lowercased); every run of
/// other characters, including non-ASCII ones, becomes a single `-`. Leading
/// and trailing `-` are removed.
///
/// ```
/// assert_eq!(textkit::slugify("Hello, World! 2024"), "hello-world-2024");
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
/// ```
/// assert_eq!(textkit::word_count("  one two\tthree\n"), 3);
/// ```
pub fn word_count(text: impl AsRef<str>) -> usize {
    text.as_ref().split_whitespace().count()
}

/// Returns `true` if `word` appears in `text` as a whole word, ignoring ASCII case.
///
/// Words are maximal runs of alphanumeric characters. If `word` is empty or is
/// not itself a single such run (e.g. `"ice-cream"`), this returns `false`.
///
/// ```
/// assert!(textkit::contains_word("the Cat sat", "cat"));
/// assert!(!textkit::contains_word("concatenate", "cat"));
/// ```
pub fn contains_word(text: impl AsRef<str>, word: impl AsRef<str>) -> bool {
    let word = word.as_ref();
    if word.is_empty() || !word.chars().all(char::is_alphanumeric) {
        return false;
    }
    text.as_ref()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case(word))
}

/// Returns the uppercased first character of each whitespace-separated part of `name`.
///
/// Uppercasing is Unicode-aware, so a single character may expand
/// (e.g. `'ß'` becomes `"SS"`).
///
/// ```
/// assert_eq!(textkit::initials("ada lovelace"), "AL");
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
        assert_eq!(slugify("already-a-slug"), "already-a-slug");
        assert_eq!(slugify("MiXeD CaSe"), "mixed-case");
    }

    #[test]
    fn slugify_collapses_and_trims() {
        assert_eq!(slugify("  --a   ..b--  "), "a-b");
        assert_eq!(slugify("a___b"), "a-b");
        assert_eq!(slugify("!!!"), "");
        assert_eq!(slugify(""), "");
    }

    #[test]
    fn slugify_non_ascii_is_separator() {
        assert_eq!(slugify("café au lait"), "caf-au-lait");
        assert_eq!(slugify("Ünïcödé"), "n-c-d");
        assert_eq!(slugify("日本 2024"), "2024");
    }

    #[test]
    fn word_count_cases() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("   \t\n "), 0);
        assert_eq!(word_count("one"), 1);
        assert_eq!(word_count("  one  two\tthree\nfour "), 4);
        assert_eq!(word_count("hello, world!"), 2);
    }

    #[test]
    fn contains_word_cases() {
        assert!(contains_word("the Cat sat", "cat"));
        assert!(contains_word("the cat sat", "CAT"));
        assert!(!contains_word("concatenate", "cat"));
        assert!(contains_word("cat", "cat"));
        assert!(contains_word("(cat), dog", "cat"));
        assert!(contains_word("dog-cat", "cat"));
        assert!(!contains_word("cats", "cat"));
        assert!(contains_word("route 66 now", "66"));
        assert!(!contains_word("", "cat"));
    }

    #[test]
    fn contains_word_rejects_non_words() {
        assert!(!contains_word("anything", ""));
        assert!(!contains_word("I like ice-cream", "ice-cream"));
        assert!(!contains_word("a b", "a b"));
    }

    #[test]
    fn contains_word_unicode_word_boundaries() {
        // Non-ASCII letters are alphanumeric, so they are part of words.
        assert!(!contains_word("écat", "cat"));
        assert!(contains_word("le café", "café"));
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
    #[allow(clippy::needless_borrows_for_generic_args)]
    fn accepts_various_string_types() {
        let owned = String::from("Hello World");
        let p = Person {
            name: String::from("ada lovelace"),
            bio: String::from("Wrote the first program"),
        };

        // Literals
        assert_eq!(slugify("Hello World"), "hello-world");
        // Owned String by reference and by value
        assert_eq!(slugify(&owned), "hello-world");
        assert_eq!(word_count(owned.clone()), 2);
        // Struct fields
        assert_eq!(initials(&p.name), "AL");
        assert_eq!(word_count(&p.bio), 4);
        assert!(contains_word(&p.bio, "first"));
        // Mixed argument types
        assert!(contains_word(p.bio.as_str(), String::from("program")));
        // &&str and Box<str>/Cow also work via AsRef<str>
        let s: &str = "x y";
        assert_eq!(word_count(&s), 2);
        assert_eq!(slugify(std::borrow::Cow::Borrowed("A B")), "a-b");
    }
}
