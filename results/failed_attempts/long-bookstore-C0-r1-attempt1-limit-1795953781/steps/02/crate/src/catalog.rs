//! The catalog of books the store sells.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use crate::isbn::Isbn;

/// A book in the catalog.
///
/// Fields are read through accessors so the catalog stays the single owner of
/// what a book's details are.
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

    /// Price in cents (e.g. `1299` is 12.99).
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }
}

/// Why a book could not be added to the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AddBookError {
    /// A book with this ISBN is already in the catalog. The catalog is unchanged.
    DuplicateIsbn(Isbn),
}

impl fmt::Display for AddBookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AddBookError::DuplicateIsbn(isbn) => {
                write!(f, "a book with ISBN {isbn} is already in the catalog")
            }
        }
    }
}

impl Error for AddBookError {}

/// A collection of books, keyed by ISBN.
///
/// Books are kept in the order they were added; `books_by` returns them in that order.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    books: Vec<Book>,
    index: HashMap<Isbn, usize>,
}

impl Catalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a book. Fails, leaving the catalog unchanged, if the ISBN is already present.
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
        self.index.insert(isbn, self.books.len());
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

    /// All books whose author is exactly `author` (case-sensitive), in the order added.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books.iter().filter(|b| b.author == author).collect()
    }

    /// Number of books in the catalog.
    pub fn len(&self) -> usize {
        self.books.len()
    }

    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    #[test]
    fn new_catalog_is_empty() {
        let catalog = Catalog::new();
        assert!(catalog.is_empty());
        assert!(!catalog.contains(&isbn("9780306406157")));
        assert!(catalog.get(&isbn("9780306406157")).is_none());
        assert!(catalog.books_by("Anyone").is_empty());
    }

    #[test]
    fn add_and_get() {
        let mut catalog = Catalog::new();
        catalog
            .add(
                isbn("978-0-306-40615-7"),
                "Signal Processing",
                "Ann Author",
                2599,
            )
            .unwrap();

        // Lookup works regardless of how the ISBN was hyphenated.
        let key = isbn("9780306406157");
        assert!(catalog.contains(&key));
        let book = catalog.get(&key).unwrap();
        assert_eq!(book.isbn(), &key);
        assert_eq!(book.title(), "Signal Processing");
        assert_eq!(book.author(), "Ann Author");
        assert_eq!(book.price_cents(), 2599);
        assert_eq!(catalog.len(), 1);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut catalog = Catalog::new();
        let title = String::from("Owned");
        catalog
            .add(isbn("9780262033848"), title, String::from("B"), 0)
            .unwrap();
        assert_eq!(
            catalog.get(&isbn("9780262033848")).unwrap().price_cents(),
            0
        );
    }

    #[test]
    fn duplicate_isbn_rejected_and_original_kept() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn("9780306406157"), "First", "A", 100)
            .unwrap();
        let err = catalog
            .add(isbn("978-0-306-40615-7"), "Second", "B", 200)
            .unwrap_err();
        assert_eq!(err, AddBookError::DuplicateIsbn(isbn("9780306406157")));
        assert_eq!(
            err.to_string(),
            "a book with ISBN 9780306406157 is already in the catalog"
        );

        let book = catalog.get(&isbn("9780306406157")).unwrap();
        assert_eq!(book.title(), "First");
        assert_eq!(book.price_cents(), 100);
        assert_eq!(catalog.len(), 1);
        assert!(catalog.books_by("B").is_empty());
    }

    #[test]
    fn books_by_author() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn("9780306406157"), "One", "Ann", 100)
            .unwrap();
        catalog
            .add(isbn("9783161484100"), "Two", "Bob", 200)
            .unwrap();
        catalog
            .add(isbn("9780262033848"), "Three", "Ann", 300)
            .unwrap();

        let titles: Vec<&str> = catalog.books_by("Ann").iter().map(|b| b.title()).collect();
        assert_eq!(titles, ["One", "Three"]);
        assert_eq!(catalog.books_by("Bob").len(), 1);
        assert!(catalog.books_by("ann").is_empty());
        assert!(catalog.books_by("Nobody").is_empty());
    }
}
