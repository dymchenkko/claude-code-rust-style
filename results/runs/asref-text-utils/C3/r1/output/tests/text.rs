use textkit::{contains_word, initials, slugify, word_count};

struct Person {
    name: String,
    bio: String,
}

fn ada() -> Person {
    Person {
        name: "ada lovelace".to_owned(),
        bio: "Wrote the first published Algorithm.".to_owned(),
    }
}

#[test]
fn accepts_literals_owned_strings_and_struct_fields() {
    let person = ada();
    let owned = format!("{} {}", "Hello,", "World!");

    assert_eq!(slugify("Hello, World!"), "hello-world");
    assert_eq!(slugify(owned.clone()), "hello-world");
    assert_eq!(slugify(&owned), "hello-world");
    assert_eq!(slugify(&person.bio), "wrote-the-first-published-algorithm");

    assert_eq!(word_count(&person.bio), 5);
    assert_eq!(initials(&person.name), "AL");
    assert!(contains_word(&person.bio, String::from("algorithm")));

    // Borrowing fields must not consume the struct.
    assert_eq!(person.name, "ada lovelace");
}

#[test]
fn slugify_examples() {
    assert_eq!(slugify("Hello, World! 2024"), "hello-world-2024");
    assert_eq!(slugify("already-a-slug"), "already-a-slug");
    assert_eq!(slugify("  ...Leading and trailing...  "), "leading-and-trailing");
    assert_eq!(slugify("a___b   c"), "a-b-c");
    assert_eq!(slugify("Crème Brûlée"), "cr-me-br-l-e");
    assert_eq!(slugify(""), "");
    assert_eq!(slugify("¡¿!?"), "");
}

#[test]
fn slugify_output_is_well_formed() {
    let inputs = ["Hello, World! 2024", "--x--", "  A  B  ", "ÄÖÜ abc ß 9", "a--b"];
    for input in inputs {
        let slug = slugify(input);
        assert!(
            slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{slug:?}"
        );
        assert!(!slug.starts_with('-') && !slug.ends_with('-'), "{slug:?}");
        assert!(!slug.contains("--"), "{slug:?}");
        assert_eq!(slugify(&slug), slug, "slugify should be idempotent");
    }
}

#[test]
fn word_count_examples() {
    assert_eq!(word_count("one"), 1);
    assert_eq!(word_count("one two three"), 3);
    assert_eq!(word_count("  spaced\t\tout\nwords  "), 3);
    assert_eq!(word_count("well-known fact, really."), 3);
    assert_eq!(word_count(""), 0);
    assert_eq!(word_count(" \t\n "), 0);
}

#[test]
fn contains_word_matches_whole_words_case_insensitively() {
    assert!(contains_word("the Cat sat", "cat"));
    assert!(contains_word("the cat sat", "CAT"));
    assert!(contains_word("cat", "cat"));
    assert!(contains_word("(cat)", "cat"));
    assert!(contains_word("dog,cat;bird", "cat"));
    assert!(contains_word("route 66 is long", "66"));
}

#[test]
fn contains_word_rejects_partial_and_invalid_words() {
    assert!(!contains_word("concatenate", "cat"));
    assert!(!contains_word("cats", "cat"));
    assert!(!contains_word("bobcat", "cat"));
    assert!(!contains_word("the cat sat", ""));
    assert!(!contains_word("", "cat"));
    assert!(!contains_word("the cat sat", "cat sat"));
}

#[test]
fn contains_word_treats_unicode_letters_as_word_characters() {
    // `é` is alphanumeric, so "café" is one word and does not contain "caf".
    assert!(!contains_word("un café noir", "caf"));
    assert!(contains_word("un café noir", "CAFé"));
}

#[test]
fn initials_examples() {
    assert_eq!(initials("ada lovelace"), "AL");
    assert_eq!(initials("Alan Mathison Turing"), "AMT");
    assert_eq!(initials("  grace\thopper  "), "GH");
    assert_eq!(initials("émile zola"), "ÉZ");
    assert_eq!(initials("cher"), "C");
    assert_eq!(initials(""), "");
    assert_eq!(initials("   "), "");
}
