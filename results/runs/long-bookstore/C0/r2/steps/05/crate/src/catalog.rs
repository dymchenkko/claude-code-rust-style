//! The book catalog.

use std::collections::BTreeMap;
use std::fmt;

use crate::isbn::Isbn;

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

/// Errors from catalog operations.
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
                write!(f, "a book with ISBN {isbn} is already in the catalog")
            }
        }
    }
}

impl std::error::Error for CatalogError {}

/// A collection of books keyed by ISBN.
///
/// Iteration-style results (such as [`Catalog::books_by`]) are ordered by ISBN.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    books: BTreeMap<Isbn, Book>,
}

impl Catalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a book. Fails if a book with the same ISBN is already present,
    /// in which case the catalog is unchanged.
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), CatalogError> {
        use std::collections::btree_map::Entry;
        match self.books.entry(isbn) {
            Entry::Occupied(_) => Err(CatalogError::DuplicateIsbn(isbn)),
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

    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.books.contains_key(isbn)
    }

    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// All books whose author exactly matches `author` (case-sensitive),
    /// ordered by ISBN. Empty if there are none.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books.values().filter(|b| b.author == author).collect()
    }

    pub fn len(&self) -> usize {
        self.books.len()
    }

    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    #[test]
    fn new_catalog_is_empty() {
        let c = Catalog::new();
        assert!(c.is_empty());
        assert!(!c.contains(&isbn("9780306406157")));
        assert!(c.get(&isbn("9780306406157")).is_none());
        assert!(c.books_by("Anyone").is_empty());
    }

    #[test]
    fn add_and_get() {
        let mut c = Catalog::new();
        c.add(isbn("978-0-306-40615-7"), "Signals", "Ann Author", 1999)
            .unwrap();
        let id = isbn("9780306406157");
        assert!(c.contains(&id));
        let book = c.get(&id).unwrap();
        assert_eq!(book.isbn(), &id);
        assert_eq!(book.title(), "Signals");
        assert_eq!(book.author(), "Ann Author");
        assert_eq!(book.price_cents(), 1999);
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn accepts_owned_strings() {
        let mut c = Catalog::new();
        c.add(
            isbn("9780306406157"),
            String::from("T"),
            String::from("A"),
            0,
        )
        .unwrap();
        assert_eq!(c.get(&isbn("9780306406157")).unwrap().title(), "T");
    }

    #[test]
    fn duplicate_isbn_rejected_and_original_kept() {
        let mut c = Catalog::new();
        c.add(isbn("9780306406157"), "First", "A", 100).unwrap();
        let err = c
            .add(isbn("978-0-306-40615-7"), "Second", "B", 200)
            .unwrap_err();
        assert_eq!(err, CatalogError::DuplicateIsbn(isbn("9780306406157")));
        assert_eq!(c.len(), 1);
        let book = c.get(&isbn("9780306406157")).unwrap();
        assert_eq!(book.title(), "First");
        assert_eq!(book.price_cents(), 100);
    }

    #[test]
    fn books_by_author() {
        let mut c = Catalog::new();
        c.add(isbn("9781861972712"), "B2", "Bea", 1).unwrap();
        c.add(isbn("9780306406157"), "B1", "Bea", 2).unwrap();
        c.add(isbn("9783161484100"), "Other", "Carl", 3).unwrap();

        let bea: Vec<&str> = c.books_by("Bea").iter().map(|b| b.title()).collect();
        assert_eq!(bea, ["B1", "B2"]); // ordered by ISBN
        assert_eq!(c.books_by("Carl").len(), 1);
        assert!(c.books_by("bea").is_empty()); // exact match
        assert!(c.books_by("Nobody").is_empty());
    }
}
