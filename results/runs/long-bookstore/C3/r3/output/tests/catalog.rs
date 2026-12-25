//! Tests for the book catalog.

use bookshop::{Catalog, Isbn};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

#[test]
fn new_catalog_is_empty() {
    let catalog = Catalog::new();
    assert!(catalog.is_empty());
    assert!(!catalog.contains(&isbn("9780306406157")));
    assert!(catalog.get(&isbn("9780306406157")).is_none());
}

#[test]
fn added_book_can_be_read_back() {
    let id = isbn("978-0-306-40615-7");
    let mut catalog = Catalog::new();
    catalog.add(id, "Signals", "Ada Author", 2_550).unwrap();

    assert!(catalog.contains(&id));
    let book = catalog.get(&id).unwrap();
    assert_eq!(book.isbn(), &id);
    assert_eq!(book.title(), "Signals");
    assert_eq!(book.author(), "Ada Author");
    assert_eq!(book.price_cents(), 2_550);
}

#[test]
fn accepts_owned_strings() {
    let mut catalog = Catalog::new();
    catalog
        .add(
            isbn("9780306406157"),
            String::from("T"),
            String::from("A"),
            0,
        )
        .unwrap();
    assert_eq!(catalog.len(), 1);
}

#[test]
fn duplicate_isbn_is_rejected_and_original_kept() {
    let id = isbn("9780306406157");
    let mut catalog = Catalog::new();
    catalog.add(id, "First", "A", 100).unwrap();

    // Same ISBN written differently is still a duplicate.
    let err = catalog
        .add(isbn("978-0-306-40615-7"), "Second", "B", 200)
        .unwrap_err();
    assert!(err.is_duplicate());
    assert_eq!(err.isbn(), &id);
    assert!(err.to_string().contains("9780306406157"));

    assert_eq!(catalog.len(), 1);
    let book = catalog.get(&id).unwrap();
    assert_eq!(book.title(), "First");
    assert_eq!(book.price_cents(), 100);
}

#[test]
fn books_by_returns_only_that_authors_books() {
    let a = isbn("9780306406157");
    let b = isbn("9780131103627");
    let c = isbn("9781593278281");
    let mut catalog = Catalog::new();
    catalog.add(a, "One", "Kernighan", 1).unwrap();
    catalog.add(b, "Two", "Klabnik", 2).unwrap();
    catalog.add(c, "Three", "Kernighan", 3).unwrap();

    let mut found: Vec<_> = catalog.books_by("Kernighan").map(|b| *b.isbn()).collect();
    found.sort();
    let mut expected = vec![a, c];
    expected.sort();
    assert_eq!(found, expected);

    assert_eq!(catalog.books_by("Klabnik").count(), 1);
    assert_eq!(catalog.books_by("Nobody").count(), 0);
}

#[test]
fn books_by_matches_author_exactly() {
    let mut catalog = Catalog::new();
    catalog.add(isbn("9780306406157"), "T", "Ada", 1).unwrap();
    assert_eq!(catalog.books_by("ada").count(), 0);
    assert_eq!(catalog.books_by("Ada ").count(), 0);
    assert_eq!(catalog.books_by("Ad").count(), 0);
}
