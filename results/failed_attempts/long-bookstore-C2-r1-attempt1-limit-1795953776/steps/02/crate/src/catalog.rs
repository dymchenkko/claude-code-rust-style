//! The book catalog.

use std::backtrace::Backtrace;
use std::collections::BTreeMap;
use std::fmt;

use crate::Isbn;

/// A book listed in a [`Catalog`].
///
/// Books are created by [`Catalog::add`] and read through
/// [`Catalog::get`] or [`Catalog::books_by`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Book {
    isbn: Isbn,
    title: String,
    author: String,
    price_cents: u64,
}

impl Book {
    /// Returns the book's ISBN.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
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
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }
}

/// A collection of books, each identified by a unique [`Isbn`].
///
/// Iteration-style queries such as [`books_by`](Self::books_by) yield books
/// in ascending ISBN order.
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let mut catalog = Catalog::new();
/// let isbn = Isbn::parse("9780306406157")?;
/// catalog.add(isbn.clone(), "Title", "Author", 1_250)?;
///
/// assert!(catalog.contains(&isbn));
/// assert!(catalog.add(isbn, "Other", "Someone", 1).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    books: BTreeMap<Isbn, Book>,
}

impl Catalog {
    /// Creates an empty catalog.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a book to the catalog.
    ///
    /// # Errors
    ///
    /// Returns a [`DuplicateIsbnError`] if a book with the same ISBN is
    /// already in the catalog. The catalog is left unchanged.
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

    /// Returns the book with this ISBN, or `None` if it is not in the catalog.
    #[must_use]
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// Returns all books whose author exactly matches `author`, in ascending
    /// ISBN order.
    ///
    /// Matching is case-sensitive and does not normalize whitespace.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Catalog, Isbn};
    ///
    /// let mut catalog = Catalog::new();
    /// catalog.add(Isbn::parse("9780306406157")?, "First", "Ann", 100)?;
    /// catalog.add(Isbn::parse("9781861972712")?, "Second", "Bob", 200)?;
    ///
    /// let titles: Vec<&str> = catalog.books_by("Ann").map(|b| b.title()).collect();
    /// assert_eq!(titles, ["First"]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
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

    /// Returns `true` if the catalog contains no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }
}

/// The error returned by [`Catalog::add`] when the ISBN is already in the
/// catalog.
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

    /// Returns the ISBN that was already in the catalog.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for DuplicateIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ISBN {} is already in the catalog", self.isbn)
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
    const B: &str = "9781861972712";
    const C: &str = "9783161484100";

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
        catalog
            .add(
                isbn(A),
                "Signal Processing",
                String::from("Jane Doe"),
                4_999,
            )
            .unwrap();

        assert!(catalog.contains(&isbn(A)));
        assert_eq!(catalog.len(), 1);

        let book = catalog.get(&isbn(A)).unwrap();
        assert_eq!(book.isbn(), &isbn(A));
        assert_eq!(book.title(), "Signal Processing");
        assert_eq!(book.author(), "Jane Doe");
        assert_eq!(book.price_cents(), 4_999);
    }

    #[test]
    fn lookup_ignores_hyphenation() {
        let mut catalog = Catalog::new();
        catalog.add(isbn("978-0-306-40615-7"), "T", "A", 1).unwrap();
        assert!(catalog.contains(&isbn(A)));
    }

    #[test]
    fn add_duplicate_fails_and_keeps_original() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Original", "Ann", 100).unwrap();

        let err = catalog
            .add(isbn("978-0306-40615-7"), "Replacement", "Bob", 200)
            .unwrap_err();
        assert_eq!(err.isbn(), &isbn(A));
        assert_eq!(
            err.to_string(),
            "ISBN 9780306406157 is already in the catalog"
        );

        assert_eq!(catalog.len(), 1);
        let book = catalog.get(&isbn(A)).unwrap();
        assert_eq!(book.title(), "Original");
        assert_eq!(book.author(), "Ann");
        assert_eq!(book.price_cents(), 100);
    }

    #[test]
    fn books_by_returns_all_matching_in_isbn_order() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(C), "Third", "Ann", 3).unwrap();
        catalog.add(isbn(B), "Other", "Bob", 2).unwrap();
        catalog.add(isbn(A), "First", "Ann", 1).unwrap();

        let titles: Vec<&str> = catalog.books_by("Ann").map(Book::title).collect();
        assert_eq!(titles, ["First", "Third"]);

        let titles: Vec<&str> = catalog.books_by("Bob").map(Book::title).collect();
        assert_eq!(titles, ["Other"]);
    }

    #[test]
    fn books_by_is_exact_match() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "T", "Ann", 1).unwrap();
        assert_eq!(catalog.books_by("ann").count(), 0);
        assert_eq!(catalog.books_by("An").count(), 0);
        assert_eq!(catalog.books_by("Ann ").count(), 0);
        assert_eq!(catalog.books_by("").count(), 0);
    }

    #[test]
    fn books_by_accepts_temporary_author() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "T", "Ann", 1).unwrap();
        let author = String::from("Ann");
        let found: Vec<Book> = catalog.books_by(&author).cloned().collect();
        drop(author);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn zero_price_and_empty_strings_allowed() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "", "", 0).unwrap();
        let book = catalog.get(&isbn(A)).unwrap();
        assert_eq!(book.price_cents(), 0);
        assert_eq!(catalog.books_by("").count(), 1);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Catalog>();
        assert_send_sync::<Book>();
        assert_send_sync::<DuplicateIsbnError>();
    }
}
