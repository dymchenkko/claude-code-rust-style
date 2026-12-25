//! The book catalog.

use std::backtrace::Backtrace;
use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};

use crate::Isbn;
use crate::error::write_backtrace;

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
/// Iteration-style queries such as [`books_by`](Self::books_by) yield books
/// in ascending ISBN order.
///
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signal Processing", "A. Author", 4_999)?;
///
/// let book = catalog.get(&isbn).expect("just added");
/// assert_eq!(book.title(), "Signal Processing");
/// assert_eq!(book.price_cents(), 4_999);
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
            Entry::Occupied(_) => Err(AddError::new(isbn, AddErrorKind::Duplicate)),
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

    /// Returns the book with `isbn`, if it is in the catalog.
    #[must_use]
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// Returns all books whose author exactly matches `author`, in ISBN order.
    ///
    /// Matching is case-sensitive and does not normalize whitespace.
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
}

/// Why a book could not be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddErrorKind {
    Duplicate,
}

/// An error returned when a book cannot be added to a [`Catalog`].
#[derive(Debug)]
pub struct AddError {
    isbn: Isbn,
    kind: AddErrorKind,
    backtrace: Backtrace,
}

impl AddError {
    fn new(isbn: Isbn, kind: AddErrorKind) -> Self {
        Self {
            isbn,
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the ISBN of the book that could not be added.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns `true` if a book with the same ISBN was already in the catalog.
    #[must_use]
    pub fn is_duplicate(&self) -> bool {
        matches!(self.kind, AddErrorKind::Duplicate)
    }
}

impl Display for AddError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.kind {
            AddErrorKind::Duplicate => {
                write!(
                    f,
                    "a book with ISBN {} is already in the catalog",
                    self.isbn
                )?;
            }
        }
        write_backtrace(f, &self.backtrace)
    }
}

impl std::error::Error for AddError {}
