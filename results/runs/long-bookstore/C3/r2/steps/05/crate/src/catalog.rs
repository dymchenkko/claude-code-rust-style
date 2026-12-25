//! The book catalog.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::HashMap;
use std::fmt;

use crate::Isbn;

/// A book listed in a [`Catalog`].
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
/// Lookups by ISBN take constant time. Iteration-based queries such as
/// [`books_by`](Self::books_by) yield books in the order they were added.
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let mut catalog = Catalog::new();
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// catalog.add(isbn, "Signals", "A. Writer", 2_499)?;
///
/// let book = catalog.get(&isbn).expect("just added");
/// assert_eq!(book.title(), "Signals");
/// assert_eq!(book.price_cents(), 2_499);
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

    /// Adds a book with the given `isbn`, `title`, `author` and price in cents.
    ///
    /// # Errors
    ///
    /// Returns an [`AddError`] if a book with `isbn` is already in the
    /// catalog. The catalog is left unchanged in that case.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), AddError> {
        if self.index.contains_key(&isbn) {
            return Err(AddError::duplicate(isbn));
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

    /// Returns `true` if a book with `isbn` is in the catalog.
    #[must_use]
    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.index.contains_key(isbn)
    }

    /// Returns the book with `isbn`, or `None` if it is not in the catalog.
    #[must_use]
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.index.get(isbn).map(|&i| &self.books[i])
    }

    /// Returns all books whose author is exactly `author`, in insertion order.
    ///
    /// Matching is case-sensitive and does not trim whitespace. This scans
    /// the whole catalog.
    pub fn books_by(&self, author: &str) -> impl Iterator<Item = &Book> {
        self.books.iter().filter(move |b| b.author == author)
    }

    /// Returns the number of books in the catalog.
    #[must_use]
    pub fn len(&self) -> usize {
        self.books.len()
    }

    /// Returns `true` if the catalog holds no books.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }

    /// Returns an iterator over all books, in insertion order.
    pub fn iter(&self) -> std::slice::Iter<'_, Book> {
        self.books.iter()
    }
}

impl<'a> IntoIterator for &'a Catalog {
    type Item = &'a Book;
    type IntoIter = std::slice::Iter<'a, Book>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Error returned when a book cannot be added to a [`Catalog`].
#[derive(Debug)]
pub struct AddError {
    isbn: Isbn,
    backtrace: Backtrace,
}

impl AddError {
    fn duplicate(isbn: Isbn) -> Self {
        Self {
            isbn,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the ISBN was already in the catalog.
    ///
    /// This is currently the only failure mode of [`Catalog::add`].
    #[must_use]
    pub fn is_duplicate(&self) -> bool {
        true
    }

    /// Returns the ISBN of the book that could not be added.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }
}

impl fmt::Display for AddError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a book with ISBN {} is already in the catalog",
            self.isbn
        )?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for AddError {}
