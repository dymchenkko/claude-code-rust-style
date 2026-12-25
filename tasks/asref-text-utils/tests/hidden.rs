use textkit::{contains_word, initials, slugify, word_count};

#[test]
fn slugs() {
    assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
    assert_eq!(slugify("  --Already-Slugged--  "), "already-slugged");
    assert_eq!(slugify("!!!"), "");
    let owned = String::from("Rust Style Guide");
    assert_eq!(slugify(&owned), "rust-style-guide");
}

#[test]
fn words() {
    assert_eq!(word_count("one  two\tthree\nfour"), 4);
    assert_eq!(word_count("   "), 0);
    let owned = String::from("a b");
    assert_eq!(word_count(&owned), 2);
}

#[test]
fn whole_words() {
    assert!(contains_word("the Cat sat", "cat"));
    assert!(!contains_word("concatenate", "cat"));
    assert!(contains_word("end, cat.", "CAT"));
    let text = String::from("dog-cat");
    let word = String::from("dog");
    assert!(contains_word(&text, &word));
}

#[test]
fn name_initials() {
    assert_eq!(initials("ada lovelace"), "AL");
    assert_eq!(initials("  grace   brewster hopper "), "GBH");
    let owned = String::from("émile zola");
    assert_eq!(initials(&owned), "ÉZ");
}
