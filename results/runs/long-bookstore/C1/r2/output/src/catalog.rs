//! A catalog of books keyed by ISBN.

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

/// A collection of books, at most one per ISBN.
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let mut catalog = Catalog::new();
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// catalog.add(isbn.clone(), "Title", "Author", 1999).unwrap();
///
/// assert!(catalog.contains(&isbn));
/// assert_eq!(catalog.get(&isbn).unwrap().price_cents(), 1999);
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
    /// Returns [`AddBookError::DuplicateIsbn`] if a book with `isbn` is
    /// already in the catalog. The catalog is left unchanged.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), AddBookError> {
        if self.books.contains_key(&isbn) {
            return Err(AddBookError::DuplicateIsbn(isbn));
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

    /// Returns all books whose author exactly equals `author`, ordered by
    /// ISBN.
    ///
    /// Matching is case-sensitive and does not normalize whitespace. Returns
    /// an empty vector if there are no such books.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books
            .values()
            .filter(|book| book.author == author)
            .collect()
    }
}

/// The reason a book could not be added to a [`Catalog`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddBookError {
    /// A book with this ISBN is already in the catalog.
    DuplicateIsbn(Isbn),
}

impl fmt::Display for AddBookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateIsbn(isbn) => {
                write!(f, "a book with ISBN {isbn} is already in the catalog")
            }
        }
    }
}

impl Error for AddBookError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    const ISBN_A: &str = "978-0-306-40615-7";
    const ISBN_B: &str = "978-3-16-148410-0";
    const ISBN_C: &str = "979-10-90636-07-1";

    #[test]
    fn new_catalog_is_empty() {
        let catalog = Catalog::new();
        assert!(!catalog.contains(&isbn(ISBN_A)));
        assert!(catalog.get(&isbn(ISBN_A)).is_none());
        assert!(catalog.books_by("Anyone").is_empty());
    }

    #[test]
    fn add_then_get_returns_book_details() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Signals", "Ada Smith", 2599)
            .unwrap();

        assert!(catalog.contains(&isbn(ISBN_A)));
        let book = catalog.get(&isbn(ISBN_A)).unwrap();
        assert_eq!(book.isbn(), &isbn(ISBN_A));
        assert_eq!(book.title(), "Signals");
        assert_eq!(book.author(), "Ada Smith");
        assert_eq!(book.price_cents(), 2599);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut catalog = Catalog::new();
        let title = String::from("Signals");
        let author = String::from("Ada Smith");
        catalog.add(isbn(ISBN_A), title, author, 0).unwrap();
        assert_eq!(catalog.get(&isbn(ISBN_A)).unwrap().price_cents(), 0);
    }

    #[test]
    fn lookup_ignores_original_hyphenation() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn("978-0-306-40615-7"), "Signals", "Ada Smith", 2599)
            .unwrap();
        assert!(catalog.contains(&isbn("9780306406157")));
    }

    #[test]
    fn add_rejects_duplicate_isbn_and_keeps_original() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Signals", "Ada Smith", 2599)
            .unwrap();

        let result = catalog.add(isbn("9780306406157"), "Other", "Bo Jones", 100);
        assert_eq!(result, Err(AddBookError::DuplicateIsbn(isbn(ISBN_A))));

        let book = catalog.get(&isbn(ISBN_A)).unwrap();
        assert_eq!(book.title(), "Signals");
        assert_eq!(book.author(), "Ada Smith");
        assert_eq!(book.price_cents(), 2599);
    }

    #[test]
    fn contains_is_false_for_missing_isbn() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Signals", "Ada Smith", 2599)
            .unwrap();
        assert!(!catalog.contains(&isbn(ISBN_B)));
        assert!(catalog.get(&isbn(ISBN_B)).is_none());
    }

    #[test]
    fn books_by_returns_all_books_by_author() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_C), "Third", "Ada Smith", 300)
            .unwrap();
        catalog
            .add(isbn(ISBN_B), "Second", "Bo Jones", 200)
            .unwrap();
        catalog
            .add(isbn(ISBN_A), "First", "Ada Smith", 100)
            .unwrap();

        let titles: Vec<&str> = catalog
            .books_by("Ada Smith")
            .into_iter()
            .map(Book::title)
            .collect();
        assert_eq!(titles, ["First", "Third"]);

        let titles: Vec<&str> = catalog
            .books_by("Bo Jones")
            .into_iter()
            .map(Book::title)
            .collect();
        assert_eq!(titles, ["Second"]);
    }

    #[test]
    fn books_by_matches_author_exactly() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "Signals", "Ada Smith", 2599)
            .unwrap();
        assert!(catalog.books_by("ada smith").is_empty());
        assert!(catalog.books_by("Ada").is_empty());
        assert!(catalog.books_by("Nobody").is_empty());
    }

    #[test]
    fn duplicate_error_has_readable_message() {
        let error = AddBookError::DuplicateIsbn(isbn(ISBN_A));
        assert_eq!(
            error.to_string(),
            "a book with ISBN 9780306406157 is already in the catalog"
        );
    }
}
