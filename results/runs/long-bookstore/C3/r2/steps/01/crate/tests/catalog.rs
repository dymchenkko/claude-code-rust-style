//! Tests for the book catalog.

use bookshop::{Book, Catalog, Isbn};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const A: &str = "9780306406157";
const B: &str = "9781861972712";
const C: &str = "9780140449136";

#[test]
fn new_catalog_is_empty() {
    let catalog = Catalog::new();
    assert!(catalog.is_empty());
    assert!(!catalog.contains(&isbn(A)));
    assert!(catalog.get(&isbn(A)).is_none());
    assert_eq!(catalog.books_by("Anyone").count(), 0);
}

#[test]
fn added_book_can_be_read_back() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(A), "Signals", "Ann Writer", 2_499)
        .unwrap();

    assert!(catalog.contains(&isbn(A)));
    assert!(!catalog.contains(&isbn(B)));
    let book = catalog.get(&isbn(A)).unwrap();
    assert_eq!(book.isbn(), &isbn(A));
    assert_eq!(book.title(), "Signals");
    assert_eq!(book.author(), "Ann Writer");
    assert_eq!(book.price_cents(), 2_499);
}

#[test]
fn lookup_ignores_how_isbn_was_written() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn("978-0-306-40615-7"), "Signals", "Ann", 100)
        .unwrap();
    assert!(catalog.contains(&isbn(A)));
}

#[test]
fn duplicate_isbn_is_rejected_and_original_kept() {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Signals", "Ann", 100).unwrap();

    let err = catalog
        .add(isbn("978-0-306-40615-7"), "Other", "Bob", 200)
        .unwrap_err();
    assert!(err.is_duplicate());
    assert_eq!(err.isbn(), &isbn(A));
    assert!(err.to_string().contains(A));

    assert_eq!(catalog.len(), 1);
    let book = catalog.get(&isbn(A)).unwrap();
    assert_eq!(book.title(), "Signals");
    assert_eq!(book.price_cents(), 100);
}

#[test]
fn books_by_returns_all_and_only_matching_books_in_order() {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "First", "Ann", 100).unwrap();
    catalog.add(isbn(B), "Middle", "Bob", 200).unwrap();
    catalog.add(isbn(C), "Last", "Ann", 300).unwrap();

    let titles: Vec<_> = catalog.books_by("Ann").map(Book::title).collect();
    assert_eq!(titles, ["First", "Last"]);
    let titles: Vec<_> = catalog
        .books_by(&String::from("Bob"))
        .map(Book::title)
        .collect();
    assert_eq!(titles, ["Middle"]);
}

#[test]
fn books_by_matches_author_exactly() {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Signals", "Ann", 100).unwrap();
    assert_eq!(catalog.books_by("ann").count(), 0);
    assert_eq!(catalog.books_by("Ann ").count(), 0);
    assert_eq!(catalog.books_by("An").count(), 0);
}

#[test]
fn iterates_all_books_in_insertion_order() {
    let mut catalog = Catalog::new();
    catalog.add(isbn(B), "Two", "Bob", 2).unwrap();
    catalog.add(isbn(A), "One", "Ann", 1).unwrap();
    let isbns: Vec<_> = catalog.iter().map(|b| b.isbn().to_string()).collect();
    assert_eq!(isbns, [B, A]);
    assert_eq!((&catalog).into_iter().count(), 2);
}

#[test]
fn accepts_owned_and_borrowed_strings() {
    let mut catalog = Catalog::new();
    let title = String::from("Signals");
    catalog.add(isbn(A), title, "Ann", 0).unwrap();
    catalog
        .add(isbn(B), "Noise", String::from("Ann"), u64::MAX)
        .unwrap();
    assert_eq!(catalog.get(&isbn(B)).unwrap().price_cents(), u64::MAX);
}
