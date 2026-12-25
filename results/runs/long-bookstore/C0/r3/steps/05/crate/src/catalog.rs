//! The book catalog.

use std::collections::HashMap;
use std::fmt;

use crate::Isbn;

/// A book in the catalog.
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

    /// Price in cents.
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }
}

/// Why a catalog operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CatalogError {
    /// A book with this ISBN is already in the catalog.
    DuplicateIsbn(Isbn),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatalogError::DuplicateIsbn(isbn) => {
                write!(f, "ISBN {isbn} is already in the catalog")
            }
        }
    }
}

impl std::error::Error for CatalogError {}

/// A collection of books, at most one per ISBN.
///
/// Iteration-style queries such as [`Catalog::books_by`] return books in the
/// order they were added.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    books: Vec<Book>,
    index: HashMap<Isbn, usize>,
}

impl Catalog {
    pub fn new() -> Catalog {
        Catalog::default()
    }

    /// Adds a book. Fails with [`CatalogError::DuplicateIsbn`] if a book with
    /// the same ISBN is already present; the catalog is unchanged in that case.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), CatalogError> {
        if self.index.contains_key(&isbn) {
            return Err(CatalogError::DuplicateIsbn(isbn));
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

    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.index.contains_key(isbn)
    }

    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.index.get(isbn).map(|&i| &self.books[i])
    }

    /// All books whose author is exactly `author` (case-sensitive), in the
    /// order they were added. Empty if there are none.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books.iter().filter(|b| b.author == author).collect()
    }
}
