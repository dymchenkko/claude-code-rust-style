use bookshop::{Catalog, CatalogError, Isbn};

fn isbn(s: &str) -> Isbn {
    Isbn::parse(s).unwrap()
}

const ODYSSEY: &str = "9780140449136";
const MATHS: &str = "9780306406157";
const RUST: &str = "9781492052593";

#[test]
fn empty_catalog() {
    let catalog = Catalog::new();
    assert!(!catalog.contains(&isbn(MATHS)));
    assert!(catalog.get(&isbn(MATHS)).is_none());
    assert!(catalog.books_by("Anyone").is_empty());
}

#[test]
fn add_and_get() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(ODYSSEY), "The Odyssey", "Homer", 1299)
        .unwrap();
    assert!(catalog.contains(&isbn(ODYSSEY)));
    assert!(!catalog.contains(&isbn(MATHS)));

    let book = catalog.get(&isbn("978-0-14-044913-6")).unwrap();
    assert_eq!(book.isbn(), &isbn(ODYSSEY));
    assert_eq!(book.title(), "The Odyssey");
    assert_eq!(book.author(), "Homer");
    assert_eq!(book.price_cents(), 1299);
}

#[test]
fn add_accepts_owned_strings() {
    let mut catalog = Catalog::new();
    let title = String::from("Programming Rust");
    catalog
        .add(isbn(RUST), title, String::from("Jim Blandy"), 0)
        .unwrap();
    assert_eq!(catalog.get(&isbn(RUST)).unwrap().price_cents(), 0);
}

#[test]
fn duplicate_isbn_is_rejected_and_original_kept() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(ODYSSEY), "The Odyssey", "Homer", 1299)
        .unwrap();
    let err = catalog
        .add(isbn("978-0-14-044913-6"), "Other", "Someone", 1)
        .unwrap_err();
    assert_eq!(err, CatalogError::DuplicateIsbn(isbn(ODYSSEY)));
    assert!(err.to_string().contains(ODYSSEY));

    let book = catalog.get(&isbn(ODYSSEY)).unwrap();
    assert_eq!(book.title(), "The Odyssey");
    assert_eq!(catalog.books_by("Someone").len(), 0);
}

#[test]
fn books_by_author() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(ODYSSEY), "The Odyssey", "Homer", 1299)
        .unwrap();
    catalog.add(isbn(MATHS), "Iliad", "Homer", 1499).unwrap();
    catalog
        .add(isbn(RUST), "Programming Rust", "Jim Blandy", 4999)
        .unwrap();

    let homer: Vec<&str> = catalog
        .books_by("Homer")
        .iter()
        .map(|b| b.title())
        .collect();
    assert_eq!(homer, ["The Odyssey", "Iliad"]);

    let blandy = catalog.books_by("Jim Blandy");
    assert_eq!(blandy.len(), 1);
    assert_eq!(blandy[0].isbn(), &isbn(RUST));

    assert!(catalog.books_by("homer").is_empty());
    assert!(catalog.books_by("Nobody").is_empty());
}
