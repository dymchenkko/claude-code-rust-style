//! The book catalog.

use std::backtrace::Backtrace;
use std::collections::BTreeMap;
use std::fmt;

use crate::Isbn;

/// A book in a [`Catalog`].
///
/// Books are created by [`Catalog::add`] and read through [`Catalog::get`]
/// and [`Catalog::books_by`].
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
/// # Examples
///
/// ```
/// use bookshop::{Catalog, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut catalog = Catalog::new();
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// catalog.add(isbn.clone(), "Signal Processing", "A. Author", 4_999)?;
///
/// assert!(catalog.contains(&isbn));
/// assert_eq!(catalog.books_by("A. Author").count(), 1);
/// # Ok(())
/// # }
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
    /// Returns an [`AddBookError`] if a book with the same ISBN is already in
    /// the catalog. The existing book is left unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::{Catalog, Isbn};
    ///
    /// let mut catalog = Catalog::new();
    /// let isbn = Isbn::parse("9780306406157").unwrap();
    ///
    /// assert!(catalog.add(isbn.clone(), "First", "Someone", 100).is_ok());
    /// let err = catalog.add(isbn, "Second", "Someone Else", 200).unwrap_err();
    /// assert!(err.is_duplicate_isbn());
    /// ```
    pub fn add(
        &mut self,
        isbn: Isbn,
        title: impl Into<String>,
        author: impl Into<String>,
        price_cents: u64,
    ) -> Result<(), AddBookError> {
        if self.books.contains_key(&isbn) {
            return Err(AddBookError::duplicate(isbn));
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

    /// Returns `true` if a book with the given ISBN is in the catalog.
    #[must_use]
    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.books.contains_key(isbn)
    }

    /// Returns the book with the given ISBN, if it is in the catalog.
    #[must_use]
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// Returns all books whose author exactly matches `author`, ordered by
    /// ISBN.
    ///
    /// The comparison is exact and case-sensitive.
    pub fn books_by(&self, author: impl AsRef<str>) -> impl Iterator<Item = &Book> {
        let author = author.as_ref().to_owned();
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

/// The error returned when a book cannot be added to a [`Catalog`].
#[derive(Debug)]
pub struct AddBookError {
    isbn: Isbn,
    backtrace: Backtrace,
}

impl AddBookError {
    fn duplicate(isbn: Isbn) -> Self {
        Self {
            isbn,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the book was rejected because its ISBN is already in
    /// the catalog.
    ///
    /// This is currently the only reason [`Catalog::add`] can fail.
    #[must_use]
    pub fn is_duplicate_isbn(&self) -> bool {
        true
    }

    /// Returns the ISBN of the book that could not be added.
    #[must_use]
    pub fn isbn(&self) -> &Isbn {
        &self.isbn
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for AddBookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a book with ISBN {} is already in the catalog",
            self.isbn
        )
    }
}

impl std::error::Error for AddBookError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn sample() -> Catalog {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn("978-0-306-40615-7"), "Signals", "Ada", 1_500)
            .unwrap();
        catalog
            .add(isbn("978-3-16-148410-0"), "Systems", "Grace", 2_500)
            .unwrap();
        catalog
            .add(isbn("978-1-86197-271-2"), "Structures", "Ada", 3_500)
            .unwrap();
        catalog
    }

    #[test]
    fn new_catalog_is_empty() {
        let catalog = Catalog::new();
        assert!(catalog.is_empty());
        assert_eq!(catalog.len(), 0);
        assert!(!catalog.contains(&isbn("9780306406157")));
        assert!(catalog.get(&isbn("9780306406157")).is_none());
        assert_eq!(catalog.books_by("Ada").count(), 0);
    }

    #[test]
    fn add_then_get_returns_all_fields() {
        let catalog = sample();
        let book = catalog.get(&isbn("9780306406157")).unwrap();
        assert_eq!(book.isbn(), &isbn("9780306406157"));
        assert_eq!(book.title(), "Signals");
        assert_eq!(book.author(), "Ada");
        assert_eq!(book.price_cents(), 1_500);
        assert_eq!(catalog.len(), 3);
    }

    #[test]
    fn contains_ignores_hyphenation_of_lookup_key() {
        let catalog = sample();
        assert!(catalog.contains(&isbn("9780306406157")));
        assert!(catalog.contains(&isbn("978-0306406157")));
        assert!(!catalog.contains(&isbn("9790000000001")));
    }

    #[test]
    fn add_accepts_owned_and_borrowed_strings() {
        let mut catalog = Catalog::new();
        let title = String::from("Owned");
        catalog
            .add(isbn("9790000000001"), title, "Borrowed", 0)
            .unwrap();
        assert_eq!(
            catalog.get(&isbn("9790000000001")).unwrap().title(),
            "Owned"
        );
    }

    #[test]
    fn duplicate_isbn_is_rejected_and_original_kept() {
        let mut catalog = sample();
        let err = catalog
            .add(isbn("978-0-306-40615-7"), "Other", "Someone", 1)
            .unwrap_err();
        assert!(err.is_duplicate_isbn());
        assert_eq!(err.isbn(), &isbn("9780306406157"));
        assert!(err.to_string().contains("9780306406157"), "{err}");

        let book = catalog.get(&isbn("9780306406157")).unwrap();
        assert_eq!(book.title(), "Signals");
        assert_eq!(catalog.len(), 3);
    }

    #[test]
    fn books_by_returns_all_matching_books() {
        let catalog = sample();
        let titles: Vec<&str> = catalog.books_by("Ada").map(Book::title).collect();
        assert_eq!(titles, ["Signals", "Structures"]);

        let grace: Vec<&Book> = catalog.books_by(String::from("Grace")).collect();
        assert_eq!(grace.len(), 1);
        assert_eq!(grace[0].title(), "Systems");
    }

    #[test]
    fn books_by_is_exact_match() {
        let catalog = sample();
        assert_eq!(catalog.books_by("ada").count(), 0);
        assert_eq!(catalog.books_by("Ad").count(), 0);
        assert_eq!(catalog.books_by("Nobody").count(), 0);
    }

    #[test]
    fn error_is_send_sync_and_std_error() {
        fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
        assert_traits::<AddBookError>();
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_traits<T: Send + Sync>() {}
        assert_traits::<Catalog>();
        assert_traits::<Book>();
        assert_traits::<Isbn>();
    }
}
