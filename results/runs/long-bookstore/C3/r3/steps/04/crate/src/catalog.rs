//! An in-memory book catalog keyed by ISBN.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::BTreeMap;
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

/// A collection of books, each identified by a unique ISBN.
///
/// Iteration-based queries such as [`books_by`](Self::books_by) yield books in
/// ascending ISBN order.
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let isbn = Isbn::parse("9780306406157").unwrap();
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Title", "Author", 1_500).unwrap();
///
/// assert!(catalog.contains(&isbn));
/// assert!(catalog.add(isbn, "Other", "Someone", 100).unwrap_err().is_duplicate());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    books: BTreeMap<Isbn, Book>,
}

impl Catalog {
    /// Creates an empty catalog.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a book with the given details to the catalog.
    ///
    /// # Errors
    ///
    /// Returns an [`AddError`] for which [`AddError::is_duplicate`] is `true`
    /// if a book with `isbn` is already in the catalog. The catalog is left
    /// unchanged in that case.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), AddError> {
        use std::collections::btree_map::Entry;

        match self.books.entry(isbn) {
            Entry::Occupied(_) => Err(AddError::new(AddErrorKind::Duplicate, isbn)),
            Entry::Vacant(slot) => {
                slot.insert(Book {
                    isbn,
                    title: title.into(),
                    author: author.into(),
                    price_cents,
                });
                Ok(())
            }
        }
    }

    /// Returns `true` if a book with `isbn` is in the catalog.
    #[must_use]
    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.books.contains_key(isbn)
    }

    /// Returns the book with `isbn`, or `None` if it is not in the catalog.
    #[must_use]
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// Returns all books whose author is exactly `author`, in ISBN order.
    ///
    /// Matching is case-sensitive and does not trim whitespace.
    pub fn books_by<'a>(&'a self, author: &'a str) -> impl Iterator<Item = &'a Book> + 'a {
        self.books.values().filter(move |b| b.author == author)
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

    /// Returns an iterator over all books in ISBN order.
    pub fn iter(&self) -> impl Iterator<Item = &Book> {
        self.books.values()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddErrorKind {
    Duplicate,
}

/// The error returned when a book cannot be added to a [`Catalog`].
#[derive(Debug)]
pub struct AddError {
    kind: AddErrorKind,
    isbn: Isbn,
    backtrace: Backtrace,
}

impl AddError {
    fn new(kind: AddErrorKind, isbn: Isbn) -> Self {
        Self {
            kind,
            isbn,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the book's ISBN was already in the catalog.
    #[must_use]
    pub fn is_duplicate(&self) -> bool {
        matches!(self.kind, AddErrorKind::Duplicate)
    }

    /// Returns the ISBN of the book that could not be added.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }
}

impl fmt::Display for AddError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            AddErrorKind::Duplicate => {
                write!(
                    f,
                    "a book with ISBN {} is already in the catalog",
                    self.isbn
                )?;
            }
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for AddError {}
