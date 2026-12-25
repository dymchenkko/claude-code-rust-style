//! The book catalog.

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;

use crate::Isbn;

/// A book listed in a [`Catalog`].
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signal Processing", "A. Author", 4_999)?;
///
/// let book = catalog.get(&isbn).unwrap();
/// assert_eq!(book.isbn(), &isbn);
/// assert_eq!(book.title(), "Signal Processing");
/// assert_eq!(book.author(), "A. Author");
/// assert_eq!(book.price_cents(), 4_999);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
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
/// Books are kept in the order they were added.
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let mut catalog = Catalog::new();
/// let isbn = Isbn::parse("9780306406157")?;
/// catalog.add(isbn.clone(), "Signal Processing", "A. Author", 4_999)?;
///
/// assert!(catalog.contains(&isbn));
/// assert_eq!(catalog.books_by("A. Author").count(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    books: Vec<Book>,
    index: HashMap<Isbn, usize>,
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
    /// Returns a [`DuplicateIsbnError`] if a book with the same ISBN is already
    /// in the catalog. The catalog is left unchanged in that case.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Catalog, Isbn};
    ///
    /// let isbn = Isbn::parse("9780306406157")?;
    /// let mut catalog = Catalog::new();
    /// catalog.add(isbn.clone(), "First", "A. Author", 1_000)?;
    ///
    /// let err = catalog.add(isbn.clone(), "Second", "B. Author", 2_000).unwrap_err();
    /// assert_eq!(err.isbn(), &isbn);
    /// assert_eq!(catalog.get(&isbn).unwrap().title(), "First");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), DuplicateIsbnError> {
        if self.index.contains_key(&isbn) {
            return Err(DuplicateIsbnError::new(isbn));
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

    /// Returns `true` if a book with the given ISBN is in the catalog.
    #[must_use]
    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.index.contains_key(isbn)
    }

    /// Returns the book with the given ISBN, or `None` if there is none.
    #[must_use]
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.index.get(isbn).and_then(|&i| self.books.get(i))
    }

    /// Returns all books whose author is exactly `author`, in the order they
    /// were added.
    ///
    /// Matching is case-sensitive and does not normalize whitespace.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Catalog, Isbn};
    ///
    /// let mut catalog = Catalog::new();
    /// catalog.add(Isbn::parse("9780306406157")?, "One", "A. Author", 1_000)?;
    /// catalog.add(Isbn::parse("9783161484100")?, "Two", "B. Author", 2_000)?;
    ///
    /// let titles: Vec<_> = catalog.books_by("A. Author").map(|b| b.title()).collect();
    /// assert_eq!(titles, ["One"]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn books_by<'a>(&'a self, author: &'a str) -> impl Iterator<Item = &'a Book> + 'a {
        self.books.iter().filter(move |b| b.author == author)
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

    /// Returns an iterator over all books, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = &Book> {
        self.books.iter()
    }
}

/// An error returned by [`Catalog::add`] when the ISBN is already present.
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

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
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
        catalog
            .add(isbn(A), "Signal Processing", "A. Author", 4_999)
            .unwrap();

        assert!(catalog.contains(&isbn(A)));
        assert!(!catalog.contains(&isbn(B)));
        assert_eq!(catalog.len(), 1);

        let book = catalog.get(&isbn(A)).unwrap();
        assert_eq!(book.isbn(), &isbn(A));
        assert_eq!(book.title(), "Signal Processing");
        assert_eq!(book.author(), "A. Author");
        assert_eq!(book.price_cents(), 4_999);
    }

    #[test]
    fn lookup_ignores_hyphenation() {
        let mut catalog = Catalog::new();
        catalog.add(isbn("978-0-306-40615-7"), "T", "A", 1).unwrap();
        assert!(catalog.contains(&isbn("9780306406157")));
    }

    #[test]
    fn accepts_owned_strings() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(A), String::from("Title"), String::from("Author"), 0)
            .unwrap();
        assert_eq!(catalog.get(&isbn(A)).unwrap().price_cents(), 0);
    }

    #[test]
    fn duplicate_isbn_is_rejected_and_catalog_unchanged() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "First", "A. Author", 100).unwrap();

        let err = catalog
            .add(isbn("978-0-306-40615-7"), "Second", "B. Author", 200)
            .unwrap_err();
        assert_eq!(err.isbn(), &isbn(A));
        assert!(err.to_string().contains(A));

        assert_eq!(catalog.len(), 1);
        let book = catalog.get(&isbn(A)).unwrap();
        assert_eq!(book.title(), "First");
        assert_eq!(book.price_cents(), 100);
        assert_eq!(catalog.books_by("B. Author").count(), 0);
    }

    #[test]
    fn books_by_returns_all_matching_in_insertion_order() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "One", "Jane Doe", 1).unwrap();
        catalog.add(isbn(B), "Two", "John Roe", 2).unwrap();
        catalog.add(isbn(C), "Three", "Jane Doe", 3).unwrap();

        let titles: Vec<_> = catalog.books_by("Jane Doe").map(Book::title).collect();
        assert_eq!(titles, ["One", "Three"]);

        let titles: Vec<_> = catalog.books_by("John Roe").map(Book::title).collect();
        assert_eq!(titles, ["Two"]);
    }

    #[test]
    fn books_by_is_exact_match() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "One", "Jane Doe", 1).unwrap();
        assert_eq!(catalog.books_by("jane doe").count(), 0);
        assert_eq!(catalog.books_by("Jane").count(), 0);
        assert_eq!(catalog.books_by("Jane Doe ").count(), 0);
    }

    #[test]
    fn iter_yields_all_books() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(B), "Two", "X", 2).unwrap();
        catalog.add(isbn(A), "One", "Y", 1).unwrap();
        let isbns: Vec<_> = catalog.iter().map(|b| b.isbn().to_string()).collect();
        assert_eq!(isbns, [B, A]);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Catalog>();
        assert_send_sync::<Book>();
        assert_send_sync::<DuplicateIsbnError>();
    }
}
