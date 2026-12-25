//! Integration tests for the public text helpers.

use textkit::{contains_word, initials, slugify, word_count};

struct Article {
    title: String,
    author: String,
}

#[test]
fn slugify_examples() {
    assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
    assert_eq!(slugify("ALREADY-slug"), "already-slug");
    assert_eq!(slugify("a  &&  b"), "a-b");
    assert_eq!(slugify("--edge--"), "edge");
    assert_eq!(slugify("Café au lait"), "caf-au-lait");
    assert_eq!(slugify(""), "");
    assert_eq!(slugify("!!! ???"), "");
}

#[test]
fn slugify_output_is_well_formed() {
    let inputs = ["  Mixed CASE__and   punct!!", "ünïcödé", "x", "1 2 3"];
    for input in inputs {
        let slug = slugify(input);
        assert!(!slug.starts_with('-') && !slug.ends_with('-'), "{slug:?}");
        assert!(!slug.contains("--"), "{slug:?}");
        assert!(
            slug.chars()
                .all(|c| c == '-' || c.is_ascii_lowercase() || c.is_ascii_digit()),
            "{slug:?}"
        );
        assert_eq!(slugify(&slug), slug, "slugify should be idempotent");
    }
}

#[test]
fn word_count_examples() {
    assert_eq!(word_count("one two three"), 3);
    assert_eq!(word_count("  leading and trailing  "), 3);
    assert_eq!(word_count("tabs\tand\nnewlines"), 3);
    assert_eq!(word_count("hyphen-ated, punct!"), 2);
    assert_eq!(word_count(""), 0);
    assert_eq!(word_count("   "), 0);
}

#[test]
fn contains_word_matches_whole_words_only() {
    assert!(contains_word("the Cat sat", "cat"));
    assert!(contains_word("the cat sat", "CAT"));
    assert!(contains_word("cat", "cat"));
    assert!(contains_word("(cat), dog", "cat"));
    assert!(contains_word("cat_food", "cat"));
    assert!(!contains_word("concatenate", "cat"));
    assert!(!contains_word("cats", "cat"));
    assert!(!contains_word("cat2", "cat"));
    assert!(!contains_word("", "cat"));
}

#[test]
fn contains_word_rejects_non_words() {
    assert!(!contains_word("the cat sat", ""));
    assert!(!contains_word("the cat sat", "cat sat"));
}

#[test]
fn initials_examples() {
    assert_eq!(initials("ada lovelace"), "AL");
    assert_eq!(initials("Grace Brewster Hopper"), "GBH");
    assert_eq!(initials("  spaced   out  "), "SO");
    assert_eq!(initials("élodie"), "É");
    assert_eq!(initials(""), "");
}

#[test]
fn accepts_literals_owned_strings_and_struct_fields() {
    let article = Article {
        title: format!("Release Notes {}", 2024),
        author: String::from("ada lovelace"),
    };

    assert_eq!(slugify(&article.title), "release-notes-2024");
    assert_eq!(slugify(article.title.clone()), "release-notes-2024");
    assert_eq!(word_count(&article.title), 3);
    assert!(contains_word(&article.title, "notes"));
    assert!(contains_word("Release Notes", String::from("release")));
    assert_eq!(initials(&article.author), "AL");
    assert_eq!(initials(article.author.as_str()), "AL");
}
