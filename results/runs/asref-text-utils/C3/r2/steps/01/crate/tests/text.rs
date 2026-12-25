//! Integration tests for the public text helpers.

use textkit::{contains_word, initials, slugify, word_count};

/// A caller-defined struct, to check that borrowed fields can be passed in.
struct Article {
    title: String,
    author: String,
}

#[test]
fn slugify_spec_example() {
    assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
}

#[test]
fn slugify_collapses_runs_and_trims_separators() {
    assert_eq!(slugify("  a -- b__c  "), "a-b-c");
    assert_eq!(slugify("---"), "");
    assert_eq!(slugify(""), "");
    assert_eq!(slugify("already-a-slug"), "already-a-slug");
}

#[test]
fn slugify_treats_non_ascii_as_separator() {
    assert_eq!(slugify("Café Ünïcode"), "caf-n-code");
    assert_eq!(slugify("日本語"), "");
}

#[test]
fn slugify_is_idempotent() {
    let once = slugify("Some *Title*  With   Stuff!");
    assert_eq!(slugify(&once), once);
}

#[test]
fn word_count_handles_mixed_whitespace() {
    assert_eq!(word_count("one two three"), 3);
    assert_eq!(word_count("  leading and trailing  "), 3);
    assert_eq!(word_count("tabs\tand\nnewlines"), 3);
    assert_eq!(word_count(""), 0);
    assert_eq!(word_count(" \t\n "), 0);
}

#[test]
fn word_count_keeps_punctuation_attached() {
    assert_eq!(word_count("Hello, world!"), 2);
}

#[test]
fn contains_word_spec_examples() {
    assert!(contains_word("the Cat sat", "cat"));
    assert!(!contains_word("concatenate", "cat"));
}

#[test]
fn contains_word_ignores_ascii_case_both_ways() {
    assert!(contains_word("the cat sat", "CAT"));
    assert!(contains_word("THE CAT SAT", "cAt"));
}

#[test]
fn contains_word_splits_on_punctuation() {
    assert!(contains_word("cat, dog.", "dog"));
    assert!(contains_word("(cat)", "cat"));
    assert!(contains_word("dog-cat", "cat"));
    assert!(!contains_word("cats", "cat"));
    assert!(!contains_word("bobcat", "cat"));
}

#[test]
fn contains_word_digits_are_part_of_words() {
    assert!(!contains_word("cat2", "cat"));
    assert!(contains_word("cat2", "CAT2"));
}

#[test]
fn contains_word_rejects_empty_and_non_word_needles() {
    assert!(!contains_word("the cat", ""));
    assert!(!contains_word("", ""));
    assert!(!contains_word("ice-cream", "ice-cream"));
}

#[test]
fn initials_spec_example() {
    assert_eq!(initials("ada lovelace"), "AL");
}

#[test]
fn initials_ignores_extra_whitespace() {
    assert_eq!(initials("  grace   hopper  "), "GH");
    assert_eq!(initials(""), "");
    assert_eq!(initials("   "), "");
}

#[test]
fn initials_handles_non_ascii() {
    assert_eq!(initials("émile zola"), "ÉZ");
    assert_eq!(initials("ßa"), "SS");
}

#[test]
fn accepts_literals_owned_strings_and_struct_fields() {
    let owned = String::from("Hello World");
    let article = Article {
        title: String::from("Rust: The Book"),
        author: String::from("steve klabnik"),
    };

    // Literals.
    assert_eq!(slugify("Hello World"), "hello-world");
    // Owned strings, by reference and by value.
    assert_eq!(word_count(&owned), 2);
    assert!(contains_word(owned.clone(), "hello"));
    // Fields of a caller's struct, borrowed.
    assert_eq!(slugify(&article.title), "rust-the-book");
    assert_eq!(initials(&article.author), "SK");
    assert!(contains_word(&article.title, &article.title[6..9]));
}
