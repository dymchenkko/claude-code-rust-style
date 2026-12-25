//! The book catalog.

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

/// A collection of books, each identified by a unique ISBN.
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "A. Writer", 1999)?;
///
/// let book = catalog.get(&isbn).unwrap();
/// assert_eq!(book.title(), "Signals");
/// assert_eq!(book.price_cents(), 1999);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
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
    /// already in the catalog. The catalog is left unchanged in that case.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), CatalogError> {
        if self.books.contains_key(&isbn) {
            return Err(CatalogError::DuplicateIsbn(isbn));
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

    /// Returns the book with `isbn`, or `None` if there is no such book.
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// Returns all books whose author is exactly `author`, ordered by ISBN.
    ///
    /// Matching is case-sensitive and does not trim whitespace. Returns an
    /// empty vector if there are no matching books.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books
            .values()
            .filter(|book| book.author == author)
            .collect()
    }
}

/// An error returned by [`Catalog`] operations.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CatalogError {
    /// A book with this ISBN is already in the catalog.
    DuplicateIsbn(Isbn),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateIsbn(isbn) => {
                write!(f, "a book with ISBN {isbn} is already in the catalog")
            }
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
    const ISBN_B: &str = "9781566199094";
    const ISBN_C: &str = "9780000000040";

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
        catalog
            .add(isbn(ISBN_A), "Signals", "A. Writer", 1999)
            .unwrap();

        assert!(catalog.contains(&isbn(ISBN_A)));
        let book = catalog.get(&isbn(ISBN_A)).unwrap();
        assert_eq!(book.isbn(), &isbn(ISBN_A));
        assert_eq!(book.title(), "Signals");
        assert_eq!(book.author(), "A. Writer");
        assert_eq!(book.price_cents(), 1999);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut catalog = Catalog::new();
        let title = String::from("Signals");
        let author = String::from("A. Writer");
        catalog.add(isbn(ISBN_A), title, author, 0).unwrap();
        assert_eq!(catalog.get(&isbn(ISBN_A)).unwrap().price_cents(), 0);
    }

    #[test]
    fn lookup_ignores_hyphenation() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn("978-0-306-40615-7"), "Signals", "A. Writer", 1999)
            .unwrap();
        assert!(catalog.contains(&isbn("9780306406157")));
    }

    #[test]
    fn add_rejects_duplicate_isbn_and_keeps_original() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Signals", "A. Writer", 1999)
            .unwrap();

        let result = catalog.add(isbn("978-0-306-40615-7"), "Other", "B. Writer", 500);

        assert_eq!(result, Err(CatalogError::DuplicateIsbn(isbn(ISBN_A))));
        let book = catalog.get(&isbn(ISBN_A)).unwrap();
        assert_eq!(book.title(), "Signals");
        assert_eq!(book.author(), "A. Writer");
        assert_eq!(book.price_cents(), 1999);
    }

    #[test]
    fn contains_and_get_miss_for_unknown_isbn() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Signals", "A. Writer", 1999)
            .unwrap();
        assert!(!catalog.contains(&isbn(ISBN_B)));
        assert_eq!(catalog.get(&isbn(ISBN_B)), None);
    }

    #[test]
    fn books_by_returns_all_books_by_author_in_isbn_order() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_B), "Second", "A. Writer", 100)
            .unwrap();
        catalog
            .add(isbn(ISBN_A), "First", "A. Writer", 200)
            .unwrap();
        catalog
            .add(isbn(ISBN_C), "Other", "B. Writer", 300)
            .unwrap();

        let titles: Vec<&str> = catalog
            .books_by("A. Writer")
            .into_iter()
            .map(Book::title)
            .collect();
        assert_eq!(titles, ["First", "Second"]);

        let others = catalog.books_by("B. Writer");
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].isbn(), &isbn(ISBN_C));
    }

    #[test]
    fn books_by_matches_exactly() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Signals", "A. Writer", 1999)
            .unwrap();
        assert!(catalog.books_by("a. writer").is_empty());
        assert!(catalog.books_by("A. Writer ").is_empty());
        assert!(catalog.books_by("A.").is_empty());
        assert!(catalog.books_by("Nobody").is_empty());
    }

    #[test]
    fn duplicate_error_message_includes_isbn() {
        let error = CatalogError::DuplicateIsbn(isbn("978-0-306-40615-7"));
        assert_eq!(
            error.to_string(),
            "a book with ISBN 9780306406157 is already in the catalog"
        );
    }
}
