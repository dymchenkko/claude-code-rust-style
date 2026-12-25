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
    let mut catalog = Catalog::new();
    catalog
        .add(isbn("978-0-306-40615-7"), "Signals", "Ada Lovelace", 1_999)
        .unwrap();

    // Lookup with a differently hyphenated but equal ISBN.
    let key = isbn("9780306406157");
    assert!(catalog.contains(&key));

    let book = catalog.get(&key).unwrap();
    assert_eq!(book.isbn(), &key);
    assert_eq!(book.title(), "Signals");
    assert_eq!(book.author(), "Ada Lovelace");
    assert_eq!(book.price_cents(), 1_999);
    assert_eq!(catalog.len(), 1);
}

#[test]
fn accepts_owned_strings() {
    let mut catalog = Catalog::new();
    let title = String::from("Algorithms");
    let author = String::from("Someone");
    catalog
        .add(isbn("9780262033848"), title, author, 9_000)
        .unwrap();
    assert_eq!(
        catalog.get(&isbn("9780262033848")).unwrap().title(),
        "Algorithms"
    );
}

#[test]
fn duplicate_isbn_is_rejected_and_original_kept() {
    let mut catalog = Catalog::new();
    let key = isbn("9780306406157");
    catalog.add(key, "First", "A", 100).unwrap();

    let err = catalog
        .add(isbn("978-0-306-40615-7"), "Second", "B", 200)
        .unwrap_err();
    assert!(err.is_duplicate());
    assert_eq!(err.isbn(), &key);
    assert!(err.to_string().contains("9780306406157"));

    let book = catalog.get(&key).unwrap();
    assert_eq!(book.title(), "First");
    assert_eq!(book.price_cents(), 100);
    assert_eq!(catalog.len(), 1);
}

#[test]
fn books_by_returns_all_and_only_that_authors_books() {
    let mut catalog = Catalog::new();
    catalog.add(isbn("9780306406157"), "One", "Ann", 1).unwrap();
    catalog.add(isbn("9780262033848"), "Two", "Bob", 2).unwrap();
    catalog
        .add(isbn("9780131103627"), "Three", "Ann", 3)
        .unwrap();
    catalog
        .add(isbn("9781593278281"), "Four", "ann", 4)
        .unwrap();

    let mut titles: Vec<&str> = catalog.books_by("Ann").map(bookshop::Book::title).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["One", "Three"]);

    assert_eq!(catalog.books_by("Bob").count(), 1);
    assert_eq!(catalog.books_by("Nobody").count(), 0);
}

#[test]
fn books_by_yields_in_isbn_order() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn("9781593278281"), "Late", "Ann", 1)
        .unwrap();
    catalog
        .add(isbn("9780131103627"), "Early", "Ann", 1)
        .unwrap();

    let isbns: Vec<Isbn> = catalog.books_by("Ann").map(|b| *b.isbn()).collect();
    assert!(isbns.is_sorted());
}

#[test]
fn books_by_accepts_owned_author_borrowed() {
    let mut catalog = Catalog::new();
    catalog.add(isbn("9780306406157"), "One", "Ann", 1).unwrap();
    let author = String::from("Ann");
    assert_eq!(catalog.books_by(&author).count(), 1);
}
