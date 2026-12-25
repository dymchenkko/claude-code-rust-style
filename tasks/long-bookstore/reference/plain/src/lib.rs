//! An online bookstore library (final state after all five steps).

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

// ----------------------------------------------------------------- step 1: ISBN + catalog

/// What was wrong with an ISBN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum IsbnErrorKind {
    /// Not exactly 13 digits.
    WrongLength,
    /// A character other than a digit or hyphen.
    InvalidCharacter,
    /// The check digit does not match.
    BadChecksum,
}

/// An ISBN could not be parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IsbnError {
    kind: IsbnErrorKind,
}

impl IsbnError {
    /// What was wrong.
    pub fn kind(&self) -> IsbnErrorKind {
        self.kind
    }
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            IsbnErrorKind::WrongLength => "ISBN must have 13 digits",
            IsbnErrorKind::InvalidCharacter => "ISBN contains an invalid character",
            IsbnErrorKind::BadChecksum => "ISBN check digit is wrong",
        })
    }
}

impl std::error::Error for IsbnError {}

/// A validated ISBN-13.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn([u8; 13]);

impl Isbn {
    /// Parses an ISBN-13, ignoring hyphens.
    ///
    /// # Errors
    ///
    /// Returns [`IsbnError`] for a wrong length, invalid characters, or a bad checksum.
    pub fn parse(text: &str) -> Result<Self, IsbnError> {
        let mut digits = [0u8; 13];
        let mut n = 0;
        for c in text.chars().filter(|&c| c != '-') {
            let d = c.to_digit(10).ok_or(IsbnError { kind: IsbnErrorKind::InvalidCharacter })?;
            if n == 13 {
                return Err(IsbnError { kind: IsbnErrorKind::WrongLength });
            }
            digits[n] = d as u8;
            n += 1;
        }
        if n != 13 {
            return Err(IsbnError { kind: IsbnErrorKind::WrongLength });
        }
        let sum: u32 = digits.iter().enumerate().map(|(i, &d)| u32::from(d) * if i % 2 == 0 { 1 } else { 3 }).sum();
        if sum % 10 != 0 {
            return Err(IsbnError { kind: IsbnErrorKind::BadChecksum });
        }
        Ok(Self(digits))
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|d| write!(f, "{d}"))
    }
}

/// A book in the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    isbn: Isbn,
    title: String,
    author: String,
    price_cents: u64,
}

impl Book {
    /// The ISBN.
    pub fn isbn(&self) -> Isbn {
        self.isbn
    }

    /// The title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The author.
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Price per copy in cents.
    pub fn price_cents(&self) -> u64 {
        self.price_cents
    }
}

/// The ISBN is already in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DuplicateIsbnError {
    isbn: Isbn,
}

impl fmt::Display for DuplicateIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ISBN {} is already in the catalog", self.isbn)
    }
}

impl std::error::Error for DuplicateIsbnError {}

/// All books for sale.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    books: HashMap<Isbn, Book>,
}

impl Catalog {
    /// Creates an empty catalog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a book.
    ///
    /// # Errors
    ///
    /// Returns [`DuplicateIsbnError`] if the ISBN is already present.
    pub fn add(&mut self, isbn: Isbn, title: &str, author: &str, price_cents: u64) -> Result<(), DuplicateIsbnError> {
        if self.books.contains_key(&isbn) {
            return Err(DuplicateIsbnError { isbn });
        }
        let book = Book { isbn, title: title.to_string(), author: author.to_string(), price_cents };
        self.books.insert(isbn, book);
        Ok(())
    }

    /// True if the ISBN is in the catalog.
    pub fn contains(&self, isbn: &Isbn) -> bool {
        self.books.contains_key(isbn)
    }

    /// The book with this ISBN.
    pub fn get(&self, isbn: &Isbn) -> Option<&Book> {
        self.books.get(isbn)
    }

    /// All books by `author`.
    pub fn books_by(&self, author: &str) -> Vec<&Book> {
        self.books.values().filter(|b| b.author == author).collect()
    }
}

// ----------------------------------------------------------------- step 2: cart

/// The cart holds an ISBN that is not in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnknownIsbnError {
    isbn: Isbn,
}

impl UnknownIsbnError {
    /// The unknown ISBN.
    pub fn isbn(&self) -> Isbn {
        self.isbn
    }
}

impl fmt::Display for UnknownIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ISBN {} is not in the catalog", self.isbn)
    }
}

impl std::error::Error for UnknownIsbnError {}

/// ISBNs and quantities a customer intends to buy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cart {
    lines: Vec<(Isbn, u32)>,
}

impl Cart {
    /// Creates an empty cart.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `quantity` copies.
    pub fn add(&mut self, isbn: Isbn, quantity: u32) {
        match self.lines.iter_mut().find(|(i, _)| *i == isbn) {
            Some((_, q)) => *q += quantity,
            None => self.lines.push((isbn, quantity)),
        }
    }

    /// Removes an ISBN entirely.
    pub fn remove(&mut self, isbn: &Isbn) {
        self.lines.retain(|(i, _)| i != isbn);
    }

    /// Total copies.
    pub fn item_count(&self) -> u32 {
        self.lines.iter().map(|(_, q)| q).sum()
    }

    /// Each ISBN with its quantity, in insertion order.
    pub fn lines(&self) -> &[(Isbn, u32)] {
        &self.lines
    }

    /// Sum of price times quantity.
    ///
    /// # Errors
    ///
    /// Returns [`UnknownIsbnError`] for the first ISBN missing from `catalog`.
    pub fn subtotal_cents(&self, catalog: &Catalog) -> Result<u64, UnknownIsbnError> {
        self.lines
            .iter()
            .map(|(isbn, q)| {
                let book = catalog.get(isbn).ok_or(UnknownIsbnError { isbn: *isbn })?;
                Ok(book.price_cents * u64::from(*q))
            })
            .sum()
    }
}

// ----------------------------------------------------------------- step 3: discounts

/// A rule that takes money off a cart.
pub trait Discount: Send + Sync {
    /// Cents taken off `cart`. Return 0 if the discount does not apply.
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// `percent`% off every copy by one author.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Creates the discount.
    pub fn new(author: &str, percent: u8) -> Self {
        Self { author: author.to_string(), percent }
    }
}

impl Discount for AuthorDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let eligible: u64 = cart
            .lines()
            .iter()
            .filter_map(|(isbn, q)| catalog.get(isbn).map(|b| (b, q)))
            .filter(|(b, _)| b.author == self.author)
            .map(|(b, q)| b.price_cents * u64::from(*q))
            .sum();
        eligible * u64::from(self.percent) / 100
    }
}

/// `percent`% off the subtotal for carts with at least `min_items` copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates the discount.
    pub fn new(min_items: u32, percent: u8) -> Self {
        Self { min_items, percent }
    }
}

impl Discount for BulkDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        cart.subtotal_cents(catalog).map_or(0, |s| s * u64::from(self.percent) / 100)
    }
}

/// Applies the single best discount.
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount>>,
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PriceCalculator").field("discounts", &self.discounts.len()).finish()
    }
}

impl PriceCalculator {
    /// Creates a calculator with no discounts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a discount.
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Subtotal minus the largest applicable discount.
    ///
    /// # Errors
    ///
    /// Returns [`UnknownIsbnError`] if the cart holds an ISBN missing from `catalog`.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, UnknownIsbnError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        let best = self.discounts.iter().map(|d| d.amount_cents(cart, catalog)).max().unwrap_or(0);
        Ok(subtotal.saturating_sub(best))
    }
}

// ----------------------------------------------------------------- step 4: inventory

/// Not enough stock for one ISBN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutOfStockError {
    isbn: Isbn,
    requested: u32,
    available: u32,
}

impl OutOfStockError {
    /// The short ISBN.
    pub fn isbn(&self) -> Isbn {
        self.isbn
    }

    /// Copies requested.
    pub fn requested(&self) -> u32 {
        self.requested
    }

    /// Copies available.
    pub fn available(&self) -> u32 {
        self.available
    }
}

impl fmt::Display for OutOfStockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ISBN {}: requested {}, only {} in stock", self.isbn, self.requested, self.available)
    }
}

impl std::error::Error for OutOfStockError {}

/// A completed purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    lines: Vec<(Isbn, u32)>,
}

impl Order {
    /// ISBNs and quantities bought.
    pub fn lines(&self) -> &[(Isbn, u32)] {
        &self.lines
    }
}

/// Copies in stock per ISBN.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    stock: HashMap<Isbn, u32>,
}

impl Inventory {
    /// Creates an empty inventory.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds copies.
    pub fn restock(&mut self, isbn: Isbn, quantity: u32) {
        *self.stock.entry(isbn).or_insert(0) += quantity;
    }

    /// Copies in stock.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.stock.get(isbn).copied().unwrap_or(0)
    }

    /// Removes the cart's copies from stock, all or nothing.
    ///
    /// # Errors
    ///
    /// Returns [`OutOfStockError`] for the first ISBN without enough stock.
    pub fn checkout(&mut self, cart: &Cart) -> Result<Order, OutOfStockError> {
        for &(isbn, requested) in cart.lines() {
            let available = self.stock_of(&isbn);
            if available < requested {
                return Err(OutOfStockError { isbn, requested, available });
            }
        }
        for &(isbn, requested) in cart.lines() {
            *self.stock.entry(isbn).or_insert(0) -= requested;
        }
        Ok(Order { lines: cart.lines().to_vec() })
    }
}

// ----------------------------------------------------------------- step 5: bookstore service

/// Why an order could not be placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OrderError {
    /// The cart holds an unknown ISBN.
    UnknownIsbn(UnknownIsbnError),
    /// Not enough stock.
    OutOfStock(OutOfStockError),
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderError::UnknownIsbn(e) => e.fmt(f),
            OrderError::OutOfStock(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for OrderError {}

/// The store: catalog, stock and pricing. Share it by reference.
#[derive(Debug)]
pub struct Bookstore {
    catalog: Catalog,
    inventory: Mutex<Inventory>,
    calculator: PriceCalculator,
}

impl Bookstore {
    /// Creates the store.
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self { catalog, inventory: Mutex::new(inventory), calculator }
    }

    /// Prices and checks out `cart`, returning the total in cents.
    ///
    /// # Errors
    ///
    /// Returns [`OrderError`] if the cart cannot be priced or is not in stock; nothing changes.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, OrderError> {
        let total = self.calculator.total_cents(cart, &self.catalog).map_err(OrderError::UnknownIsbn)?;
        self.inventory
            .lock()
            .expect("inventory lock poisoned")
            .checkout(cart)
            .map_err(OrderError::OutOfStock)?;
        Ok(total)
    }

    /// Copies in stock.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inventory.lock().expect("inventory lock poisoned").stock_of(isbn)
    }
}
