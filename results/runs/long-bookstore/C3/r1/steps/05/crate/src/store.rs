//! The bookstore that ties catalog, stock and pricing together.

use std::fmt::{self, Display, Formatter};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::{
    Cart, Catalog, Inventory, Isbn, PriceCalculator, RestockError, StockError, SubtotalError,
};

/// A bookstore that prices and fulfils orders, safe to share between threads.
///
/// A `Bookstore` owns a [`Catalog`], an [`Inventory`] and a
/// [`PriceCalculator`]. The catalog and calculator are fixed at construction;
/// only stock changes afterwards.
///
/// `Bookstore` is a cheap handle: cloning it yields another handle to the
/// same store, not a copy. Create one at startup and give each request
/// handler a clone (or a `&Bookstore`). All methods take `&self` and may be
/// called from many threads at once.
///
/// # Concurrency
///
/// Stock is protected by a lock held only for the stock check and update in
/// [`place_order`](Self::place_order) and for single reads and writes in
/// [`stock_of`](Self::stock_of) and [`restock`](Self::restock). Each order is
/// atomic: two concurrent orders can never both take the last copy, and a
/// failed order changes nothing. Pricing, including user-defined
/// [`Discount`](crate::Discount)s, runs outside the lock, so slow discounts
/// do not block other orders and a panicking discount cannot corrupt stock.
///
/// # Examples
///
/// ```
/// use bookshop::{Bookstore, BulkDiscount, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "Ann", 1_000)?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn, 10)?;
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(BulkDiscount::new(3, 10));
///
/// let store = Bookstore::new(catalog, inventory, calculator);
///
/// let mut cart = Cart::new();
/// cart.add(isbn, 3)?;
/// assert_eq!(store.place_order(&cart)?, 2_700);
/// assert_eq!(store.stock_of(&isbn), 7);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct Bookstore {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    catalog: Catalog,
    calculator: PriceCalculator,
    inventory: Mutex<Inventory>,
}

impl Bookstore {
    /// Creates a bookstore from its catalog, starting stock and pricing rules.
    #[must_use]
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self {
            inner: Arc::new(Inner {
                catalog,
                calculator,
                inventory: Mutex::new(inventory),
            }),
        }
    }

    /// Checks out `cart` and returns the order total in cents, after discounts.
    ///
    /// The cart is priced first, then its copies are removed from stock in a
    /// single atomic step. If either step fails, stock is unchanged. The cart
    /// itself is never modified.
    ///
    /// # Errors
    ///
    /// Returns an [`OrderError`] if
    ///
    /// - the cart cannot be priced ([`OrderError::is_pricing`]): an ISBN in
    ///   the cart is not in the catalog, or the subtotal overflows; see
    ///   [`OrderError::pricing_error`] for details, or
    /// - some ISBN is short of stock ([`OrderError::is_stock`]); see
    ///   [`OrderError::stock_error`] for the ISBN and quantities.
    ///
    /// # Panics
    ///
    /// Panics if the stock lock is poisoned, which can only happen if another
    /// thread panicked while holding it.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, OrderError> {
        // The catalog and calculator are immutable, so pricing outside the
        // lock gives the same result as pricing inside it.
        let total = self
            .inner
            .calculator
            .total_cents(cart, &self.inner.catalog)?;
        self.inventory().checkout(cart)?;
        Ok(total)
    }

    /// Returns the cart's total in cents after discounts, without placing an order.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] under the same conditions as
    /// [`PriceCalculator::total_cents`].
    pub fn total_cents(&self, cart: &Cart) -> Result<u64, SubtotalError> {
        self.inner.calculator.total_cents(cart, &self.inner.catalog)
    }

    /// Returns the number of copies of `isbn` currently in stock, or 0 if none.
    ///
    /// The value is a snapshot; concurrent orders may change it immediately.
    ///
    /// # Panics
    ///
    /// Panics if the stock lock is poisoned, see [`place_order`](Self::place_order).
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inventory().stock_of(isbn)
    }

    /// Adds `quantity` copies of `isbn` to stock.
    ///
    /// # Errors
    ///
    /// Returns a [`RestockError`] under the same conditions as
    /// [`Inventory::restock`]; stock is unchanged in that case.
    ///
    /// # Panics
    ///
    /// Panics if the stock lock is poisoned, see [`place_order`](Self::place_order).
    pub fn restock(&self, isbn: Isbn, quantity: u32) -> Result<(), RestockError> {
        self.inventory().restock(isbn, quantity)
    }

    /// Returns the store's catalog.
    #[must_use]
    pub fn catalog(&self) -> &Catalog {
        &self.inner.catalog
    }

    fn inventory(&self) -> MutexGuard<'_, Inventory> {
        // Inventory methods never panic while the lock is held, so poisoning
        // indicates a bug elsewhere; stopping is the safe response.
        self.inner
            .inventory
            .lock()
            .expect("bookstore inventory lock poisoned by a panic in another thread")
    }
}

/// Why an order could not be placed.
#[derive(Debug)]
enum OrderErrorKind {
    Pricing(SubtotalError),
    Stock(StockError),
}

/// An error returned when [`Bookstore::place_order`] fails.
///
/// The underlying [`SubtotalError`] or [`StockError`] is available through
/// [`pricing_error`](Self::pricing_error) and
/// [`stock_error`](Self::stock_error), and as the error
/// [`source`](std::error::Error::source). Each carries its own backtrace.
#[derive(Debug)]
pub struct OrderError {
    kind: OrderErrorKind,
}

impl OrderError {
    /// Returns `true` if the cart could not be priced.
    #[must_use]
    pub fn is_pricing(&self) -> bool {
        matches!(self.kind, OrderErrorKind::Pricing(_))
    }

    /// Returns `true` if some ISBN in the cart was short of stock.
    #[must_use]
    pub fn is_stock(&self) -> bool {
        matches!(self.kind, OrderErrorKind::Stock(_))
    }

    /// Returns the pricing failure, if that is the cause.
    #[must_use]
    pub fn pricing_error(&self) -> Option<&SubtotalError> {
        match &self.kind {
            OrderErrorKind::Pricing(e) => Some(e),
            OrderErrorKind::Stock(_) => None,
        }
    }

    /// Returns the stock shortage, if that is the cause.
    #[must_use]
    pub fn stock_error(&self) -> Option<&StockError> {
        match &self.kind {
            OrderErrorKind::Stock(e) => Some(e),
            OrderErrorKind::Pricing(_) => None,
        }
    }
}

impl From<SubtotalError> for OrderError {
    fn from(e: SubtotalError) -> Self {
        Self {
            kind: OrderErrorKind::Pricing(e),
        }
    }
}

impl From<StockError> for OrderError {
    fn from(e: StockError) -> Self {
        Self {
            kind: OrderErrorKind::Stock(e),
        }
    }
}

impl Display for OrderError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.kind {
            OrderErrorKind::Pricing(e) => write!(f, "cannot price order: {e}"),
            OrderErrorKind::Stock(e) => write!(f, "cannot fulfil order: {e}"),
        }
    }
}

impl std::error::Error for OrderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            OrderErrorKind::Pricing(e) => Some(e),
            OrderErrorKind::Stock(e) => Some(e),
        }
    }
}
