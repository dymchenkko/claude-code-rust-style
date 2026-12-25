//! An in-memory catalog of books keyed by ISBN.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use crate::Isbn;

/// A book listed in a [`Catalog`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    isbn: Isbn,
    title: String,
    author: String,
    price_cents: u64,
}

impl Book {
    /// Returns the book's ISBN.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the book's title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Returns the book's author.
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the book's price in cents.
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }
}

/// A collection of books with unique ISBNs.
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "A Title", "An Author", 1999).unwrap();
///
/// let book = catalog.get(&isbn).unwrap();
/// assert_eq!(book.title(), "A Title");
/// assert_eq!(book.price_cents(), 1999);
/// ```
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    // A `BTreeMap` keeps iteration order (and so `books_by`) deterministic.
    books: BTreeMap<Isbn, Book>,
}

impl Catalog {
    /// Creates an empty catalog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a book to the catalog.
    ///
    /// # Errors
    ///
    /// Returns [`DuplicateIsbnError`] if a book with `isbn` is already in the
    /// catalog. The catalog is left unchanged in that case.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), DuplicateIsbnError> {
        if self.books.contains_key(&isbn) {
            return Err(DuplicateIsbnError { isbn });
        }
        let book = Book {
            isbn: isbn.clone(),
            title: title.into(),
            author: author.into(),
            price_cents,
        };
        self.books.insert(isbn, book);
        Ok(())
    }

    /// Returns whether a book with `isbn` is in the catalog.
    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.books.contains_key(isbn)
    }

    /// Returns the book with `isbn`, or `None` if it is not in the catalog.
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// Returns all books whose author is exactly `author`, ordered by ISBN.
    ///
    /// The comparison is case-sensitive. Returns an empty vector if there are
    /// no matches.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books
            .values()
            .filter(|book| book.author == author)
            .collect()
    }
}

/// Error returned by [`Catalog::add`] when the ISBN is already present.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateIsbnError {
    isbn: Isbn,
}

impl DuplicateIsbnError {
    /// Returns the ISBN that was already in the catalog.
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }
}

impl fmt::Display for DuplicateIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ISBN {} is already in the catalog", self.isbn)
    }
}

impl Error for DuplicateIsbnError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    #[test]
    fn new_catalog_is_empty() {
        let catalog = Catalog::new();
        assert!(!catalog.contains(&isbn("9780306406157")));
        assert!(catalog.get(&isbn("9780306406157")).is_none());
        assert!(catalog.books_by("Anyone").is_empty());
    }

    #[test]
    fn add_then_get() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn("978-0-306-40615-7"), "Title", "Author", 1250)
            .unwrap();

        let key = isbn("9780306406157");
        assert!(catalog.contains(&key));
        let book = catalog.get(&key).unwrap();
        assert_eq!(book.isbn(), &key);
        assert_eq!(book.title(), "Title");
        assert_eq!(book.author(), "Author");
        assert_eq!(book.price_cents(), 1250);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut catalog = Catalog::new();
        let title = String::from("Owned");
        catalog
            .add(isbn("9780306406157"), title, String::from("Me"), 0)
            .unwrap();
        assert_eq!(
            catalog.get(&isbn("9780306406157")).unwrap().title(),
            "Owned"
        );
    }

    #[test]
    fn add_rejects_duplicate_and_keeps_original() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn("9780306406157"), "First", "A", 100)
            .unwrap();

        let err = catalog
            .add(isbn("978-0-306-40615-7"), "Second", "B", 200)
            .unwrap_err();
        assert_eq!(err.isbn(), &isbn("9780306406157"));
        assert_eq!(
            err.to_string(),
            "ISBN 9780306406157 is already in the catalog"
        );

        let book = catalog.get(&isbn("9780306406157")).unwrap();
        assert_eq!(book.title(), "First");
        assert_eq!(book.price_cents(), 100);
    }

    #[test]
    fn books_by_returns_only_matching_author() {
        let mut catalog = Catalog::new();
        catalog.add(isbn("9783161484100"), "B1", "Bob", 1).unwrap();
        catalog
            .add(isbn("9780306406157"), "A1", "Alice", 2)
            .unwrap();
        catalog
            .add(isbn("9781861972712"), "A2", "Alice", 3)
            .unwrap();

        let titles: Vec<&str> = catalog
            .books_by("Alice")
            .iter()
            .map(|b| b.title())
            .collect();
        assert_eq!(titles, ["A1", "A2"]);
        assert_eq!(catalog.books_by("Bob").len(), 1);
        assert!(catalog.books_by("alice").is_empty());
        assert!(catalog.books_by("Carol").is_empty());
    }
}
