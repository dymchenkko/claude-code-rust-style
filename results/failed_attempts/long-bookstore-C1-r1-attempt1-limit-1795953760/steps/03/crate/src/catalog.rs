//! The catalog of books offered by the store.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use crate::isbn::Isbn;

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

/// A collection of books, keyed by ISBN.
///
/// Each ISBN appears at most once.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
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
    /// Returns [`CatalogError::DuplicateIsbn`] if a book with `isbn` is
    /// already in the catalog. The catalog is left unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Catalog, Isbn};
    ///
    /// let mut catalog = Catalog::new();
    /// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    /// catalog.add(isbn.clone(), "Title", "Author", 1999).unwrap();
    /// assert_eq!(catalog.get(&isbn).unwrap().price_cents(), 1999);
    /// ```
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), CatalogError> {
        use std::collections::btree_map::Entry;

        match self.books.entry(isbn) {
            Entry::Occupied(entry) => Err(CatalogError::DuplicateIsbn(entry.key().clone())),
            Entry::Vacant(entry) => {
                let isbn = entry.key().clone();
                entry.insert(Book {
                    isbn,
                    title: title.into(),
                    author: author.into(),
                    price_cents,
                });
                Ok(())
            }
        }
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
    /// Matching is case-sensitive and does not trim whitespace. Returns an
    /// empty vector if there are no such books.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books.values().filter(|book| book.author == author).collect()
    }
}

/// An error from modifying a [`Catalog`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CatalogError {
    /// A book with this ISBN is already in the catalog.
    DuplicateIsbn(Isbn),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateIsbn(isbn) => write!(f, "ISBN {isbn} is already in the catalog"),
        }
    }
}

impl Error for CatalogError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9780000000002";
    const ISBN_C: &str = "9791234567896";

    #[test]
    fn new_catalog_is_empty() {
        let catalog = Catalog::new();
        assert!(!catalog.contains(&isbn(ISBN_A)));
        assert_eq!(catalog.get(&isbn(ISBN_A)), None);
        assert!(catalog.books_by("Anyone").is_empty());
    }

    #[test]
    fn add_then_get() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "Dune", "Frank Herbert", 1250).unwrap();

        assert!(catalog.contains(&isbn(ISBN_A)));
        let book = catalog.get(&isbn(ISBN_A)).unwrap();
        assert_eq!(book.isbn(), &isbn(ISBN_A));
        assert_eq!(book.title(), "Dune");
        assert_eq!(book.author(), "Frank Herbert");
        assert_eq!(book.price_cents(), 1250);
    }

    #[test]
    fn lookup_ignores_original_hyphenation() {
        let mut catalog = Catalog::new();
        catalog.add(isbn("978-0-306-40615-7"), "Dune", "Frank Herbert", 1250).unwrap();
        assert!(catalog.contains(&isbn("9780306406157")));
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut catalog = Catalog::new();
        let title = String::from("Dune");
        let author = String::from("Frank Herbert");
        catalog.add(isbn(ISBN_A), title, author, 0).unwrap();
        assert_eq!(catalog.get(&isbn(ISBN_A)).unwrap().price_cents(), 0);
    }

    #[test]
    fn add_rejects_duplicate_isbn_and_keeps_original() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "Dune", "Frank Herbert", 1250).unwrap();

        let result = catalog.add(isbn("978-0-306-40615-7"), "Other", "Someone", 99);
        assert_eq!(result, Err(CatalogError::DuplicateIsbn(isbn(ISBN_A))));

        let book = catalog.get(&isbn(ISBN_A)).unwrap();
        assert_eq!(book.title(), "Dune");
        assert_eq!(book.price_cents(), 1250);
        assert!(catalog.books_by("Someone").is_empty());
    }

    #[test]
    fn get_missing_returns_none() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "Dune", "Frank Herbert", 1250).unwrap();
        assert!(!catalog.contains(&isbn(ISBN_B)));
        assert_eq!(catalog.get(&isbn(ISBN_B)), None);
    }

    #[test]
    fn books_by_returns_all_books_by_author_in_isbn_order() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "Dune", "Frank Herbert", 1250).unwrap();
        catalog.add(isbn(ISBN_B), "Emma", "Jane Austen", 800).unwrap();
        catalog.add(isbn(ISBN_C), "Dune Messiah", "Frank Herbert", 1100).unwrap();

        let titles: Vec<&str> =
            catalog.books_by("Frank Herbert").iter().map(|b| b.title()).collect();
        assert_eq!(titles, ["Dune", "Dune Messiah"]);

        let titles: Vec<&str> = catalog.books_by("Jane Austen").iter().map(|b| b.title()).collect();
        assert_eq!(titles, ["Emma"]);
    }

    #[test]
    fn books_by_matches_author_exactly() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "Dune", "Frank Herbert", 1250).unwrap();
        assert!(catalog.books_by("frank herbert").is_empty());
        assert!(catalog.books_by("Frank").is_empty());
        assert!(catalog.books_by("Frank Herbert ").is_empty());
    }

    #[test]
    fn duplicate_error_has_message() {
        assert_eq!(
            CatalogError::DuplicateIsbn(isbn(ISBN_A)).to_string(),
            "ISBN 9780306406157 is already in the catalog"
        );
    }
}
