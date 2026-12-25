//! The book catalog.

use std::backtrace::Backtrace;
use std::collections::BTreeMap;
use std::fmt;

use crate::Isbn;

/// A book in the [`Catalog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    isbn: Isbn,
    title: String,
    author: String,
    price_cents: u64,
}

impl Book {
    /// Returns the book's ISBN.
    #[must_use]
    pub const fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the book's title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Returns the book's author.
    #[must_use]
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the book's price in cents.
    #[must_use]
    pub const fn price_cents(&self) -> u64 {
        self.price_cents
    }
}

/// A collection of books, each identified by a unique ISBN.
///
/// Iteration-style queries such as [`books_by`](Self::books_by) yield books
/// in ascending ISBN order.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    books: BTreeMap<Isbn, Book>,
}

impl Catalog {
    /// Creates an empty catalog.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            books: BTreeMap::new(),
        }
    }

    /// Adds a book to the catalog.
    ///
    /// # Errors
    ///
    /// Returns a [`DuplicateIsbnError`] if a book with this ISBN is already in
    /// the catalog. The existing book is left unchanged.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), DuplicateIsbnError> {
        use std::collections::btree_map::Entry;

        match self.books.entry(isbn) {
            Entry::Occupied(entry) => Err(DuplicateIsbnError::new(entry.key().clone())),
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

    /// Returns `true` if a book with this ISBN is in the catalog.
    #[must_use]
    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.books.contains_key(isbn)
    }

    /// Returns the book with this ISBN, if any.
    #[must_use]
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// Returns all books whose author is exactly `author`.
    ///
    /// Matching is case-sensitive and exact. Books are yielded in ascending
    /// ISBN order.
    pub fn books_by<'a>(&'a self, author: &'a str) -> impl Iterator<Item = &'a Book> + 'a {
        self.books
            .values()
            .filter(move |book| book.author == author)
    }

    /// Returns the number of books in the catalog.
    #[must_use]
    pub fn len(&self) -> usize {
        self.books.len()
    }

    /// Returns `true` if the catalog has no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }
}

/// A book could not be added because its ISBN is already in the catalog.
#[derive(Debug)]
pub struct DuplicateIsbnError {
    isbn: Isbn,
    backtrace: Backtrace,
}

impl DuplicateIsbnError {
    fn new(isbn: Isbn) -> Self {
        Self {
            isbn,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN that was already present.
    #[must_use]
    pub const fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub const fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for DuplicateIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a book with ISBN {} is already in the catalog",
            self.isbn
        )
    }
}

impl std::error::Error for DuplicateIsbnError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780000000002";

    #[test]
    fn new_catalog_is_empty() {
        let catalog = Catalog::new();
        assert!(catalog.is_empty());
        assert_eq!(catalog.len(), 0);
        assert!(!catalog.contains(&isbn(A)));
        assert!(catalog.get(&isbn(A)).is_none());
        assert_eq!(catalog.books_by("Anyone").count(), 0);
    }

    #[test]
    fn add_then_get() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Title", "Author", 1_999).unwrap();

        assert!(catalog.contains(&isbn(A)));
        assert!(!catalog.contains(&isbn(B)));
        assert_eq!(catalog.len(), 1);

        let book = catalog.get(&isbn(A)).unwrap();
        assert_eq!(book.isbn(), &isbn(A));
        assert_eq!(book.title(), "Title");
        assert_eq!(book.author(), "Author");
        assert_eq!(book.price_cents(), 1_999);
    }

    #[test]
    fn add_accepts_owned_strings() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(A), String::from("T"), String::from("Au"), 0)
            .unwrap();
        assert_eq!(catalog.get(&isbn(A)).unwrap().title(), "T");
    }

    #[test]
    fn duplicate_isbn_is_rejected_and_original_kept() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "First", "X", 100).unwrap();

        // The same ISBN written differently is still a duplicate.
        let err = catalog
            .add(isbn("978-0-306-40615-7"), "Second", "Y", 200)
            .unwrap_err();
        assert_eq!(err.isbn(), &isbn(A));
        assert_eq!(
            err.to_string(),
            "a book with ISBN 9780306406157 is already in the catalog"
        );

        assert_eq!(catalog.len(), 1);
        let book = catalog.get(&isbn(A)).unwrap();
        assert_eq!(book.title(), "First");
        assert_eq!(book.price_cents(), 100);
    }

    #[test]
    fn books_by_returns_all_books_by_author() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(B), "Two", "Ann", 2).unwrap();
        catalog.add(isbn(A), "One", "Ann", 1).unwrap();
        catalog.add(isbn(C), "Other", "Bob", 3).unwrap();

        let titles: Vec<&str> = catalog.books_by("Ann").map(Book::title).collect();
        assert_eq!(titles, ["One", "Two"]);

        let titles: Vec<&str> = catalog.books_by("Bob").map(Book::title).collect();
        assert_eq!(titles, ["Other"]);

        assert_eq!(catalog.books_by("ann").count(), 0);
        assert_eq!(catalog.books_by("Nobody").count(), 0);
    }

    #[test]
    fn books_by_accepts_temporary_string() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "One", "Ann", 1).unwrap();
        let author = String::from("Ann");
        assert_eq!(catalog.books_by(&author).count(), 1);
    }

    #[test]
    fn types_are_send_and_sync() {
        const fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Book>();
        assert_send_sync::<Catalog>();
        assert_send_sync::<DuplicateIsbnError>();
    }
}
