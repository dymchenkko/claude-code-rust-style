//! The catalog of books the store sells.

use std::collections::HashMap;
use std::fmt;

use crate::isbn::Isbn;

/// A book in the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    isbn: Isbn,
    title: String,
    author: String,
    price_cents: u64,
}

impl Book {
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn author(&self) -> &str {
        &self.author
    }

    /// Price in cents.
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }
}

/// Why a book could not be added to the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AddBookError {
    /// A book with this ISBN is already in the catalog.
    DuplicateIsbn(Isbn),
}

impl fmt::Display for AddBookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AddBookError::DuplicateIsbn(isbn) => {
                write!(f, "ISBN {isbn} is already in the catalog")
            }
        }
    }
}

impl std::error::Error for AddBookError {}

/// A collection of books, keyed by ISBN.
///
/// Books are kept in the order they were added; [`Catalog::books_by`]
/// returns them in that order.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    books: Vec<Book>,
    index: HashMap<Isbn, usize>,
}

impl Catalog {
    pub fn new() -> Catalog {
        Catalog::default()
    }

    /// Adds a book. Fails, leaving the catalog unchanged, if a book with the
    /// same ISBN is already present.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), AddBookError> {
        if self.index.contains_key(&isbn) {
            return Err(AddBookError::DuplicateIsbn(isbn));
        }
        self.index.insert(isbn.clone(), self.books.len());
        self.books.push(Book {
            isbn,
            title: title.into(),
            author: author.into(),
            price_cents,
        });
        Ok(())
    }

    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.index.contains_key(isbn)
    }

    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.index.get(isbn).map(|&i| &self.books[i])
    }

    /// All books whose author exactly matches `author` (case-sensitive), in
    /// the order they were added.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books.iter().filter(|b| b.author == author).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    const A: &str = "9780306406157";
    const B: &str = "9781861972712";
    const C: &str = "9780000000002";

    #[test]
    fn new_catalog_is_empty() {
        let catalog = Catalog::new();
        assert!(!catalog.contains(&isbn(A)));
        assert!(catalog.get(&isbn(A)).is_none());
        assert!(catalog.books_by("Anyone").is_empty());
    }

    #[test]
    fn add_and_get() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Dune", "Frank Herbert", 1299).unwrap();
        assert!(catalog.contains(&isbn(A)));
        assert!(!catalog.contains(&isbn(B)));

        let book = catalog.get(&isbn("978-0-306-40615-7")).unwrap();
        assert_eq!(book.isbn(), &isbn(A));
        assert_eq!(book.title(), "Dune");
        assert_eq!(book.author(), "Frank Herbert");
        assert_eq!(book.price_cents(), 1299);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut catalog = Catalog::new();
        let title = String::from("Dune");
        catalog
            .add(isbn(A), title, String::from("Frank Herbert"), 0)
            .unwrap();
        assert_eq!(catalog.get(&isbn(A)).unwrap().price_cents(), 0);
    }

    #[test]
    fn duplicate_isbn_is_rejected_and_original_kept() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Dune", "Frank Herbert", 1299).unwrap();
        let err = catalog
            .add(isbn("978-0-306-40615-7"), "Other", "Someone", 1)
            .unwrap_err();
        assert_eq!(err, AddBookError::DuplicateIsbn(isbn(A)));
        assert_eq!(
            err.to_string(),
            "ISBN 9780306406157 is already in the catalog"
        );

        let book = catalog.get(&isbn(A)).unwrap();
        assert_eq!(book.title(), "Dune");
        assert!(catalog.books_by("Someone").is_empty());
    }

    #[test]
    fn books_by_author_in_insertion_order() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(B), "Children of Dune", "Frank Herbert", 999)
            .unwrap();
        catalog.add(isbn(C), "Emma", "Jane Austen", 500).unwrap();
        catalog.add(isbn(A), "Dune", "Frank Herbert", 1299).unwrap();

        let titles: Vec<&str> = catalog
            .books_by("Frank Herbert")
            .iter()
            .map(|b| b.title())
            .collect();
        assert_eq!(titles, ["Children of Dune", "Dune"]);
        assert_eq!(catalog.books_by("Jane Austen").len(), 1);
        assert!(catalog.books_by("frank herbert").is_empty());
        assert!(catalog.books_by("Nobody").is_empty());
    }
}
