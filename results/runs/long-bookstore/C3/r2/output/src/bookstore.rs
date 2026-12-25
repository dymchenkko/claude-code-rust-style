//! The bookstore as a whole, shared across request handlers.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::{Cart, Catalog, CheckoutError, Inventory, Isbn, PriceCalculator, SubtotalError};

/// A bookstore combining a catalog, stock and pricing, safe to share between threads.
///
/// `Bookstore` is a handle: cloning it is cheap and every clone refers to
/// the same store, so a web application can create one at startup and hand
/// a clone to each request handler. The catalog and discounts are fixed at
/// construction; only stock changes, and every change happens atomically
/// inside [`place_order`](Self::place_order).
///
/// # Examples
///
/// ```
/// use bookshop::{Bookstore, BulkDiscount, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "A. Writer", 1_000)?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn, 10);
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(BulkDiscount::new(3, 10));
///
/// let store = Bookstore::new(catalog, inventory, calculator);
///
/// let handler_store = store.clone();
/// std::thread::spawn(move || {
///     let mut cart = Cart::new();
///     cart.add(isbn, 3);
///     assert_eq!(handler_store.place_order(&cart).unwrap(), 2_700);
/// })
/// .join()
/// .unwrap();
///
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
    /// Creates a bookstore selling from `catalog` and `inventory`, priced by `calculator`.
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

    /// Checks out `cart` and returns its total in cents after discounts.
    ///
    /// The cart is priced first, then its copies are removed from stock in
    /// one atomic step. Concurrent orders never oversell: each one sees the
    /// stock left by those before it. On any error, stock is unchanged.
    ///
    /// # Errors
    ///
    /// Returns an [`OrderError`] if
    ///
    /// - the cart cannot be priced, e.g. it holds an ISBN not in the
    ///   catalog ([`OrderError::is_pricing`]), or
    /// - some ISBN lacks stock ([`OrderError::is_stock`]).
    ///
    /// # Panics
    ///
    /// Panics if another thread panicked while holding the inventory lock.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, OrderError> {
        let total = self
            .inner
            .calculator
            .total_cents(cart, &self.inner.catalog)?;
        self.inventory().checkout(cart)?;
        Ok(total)
    }

    /// Returns the number of copies of `isbn` currently in stock, or 0 if unknown.
    ///
    /// # Panics
    ///
    /// Panics if another thread panicked while holding the inventory lock.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inventory().stock_of(isbn)
    }

    /// Returns the catalog the store sells from.
    #[must_use]
    pub fn catalog(&self) -> &Catalog {
        &self.inner.catalog
    }

    fn inventory(&self) -> MutexGuard<'_, Inventory> {
        // Poisoning means a thread panicked mid-operation; per the crate's
        // panic policy we do not try to continue from that state.
        self.inner
            .inventory
            .lock()
            .expect("inventory lock poisoned by a panicking thread")
    }
}

#[derive(Debug)]
enum ErrorKind {
    Pricing(SubtotalError),
    Stock(CheckoutError),
}

/// Error returned when [`Bookstore::place_order`] fails.
///
/// The underlying [`SubtotalError`] or [`CheckoutError`] is available via
/// [`pricing_error`](Self::pricing_error) and
/// [`stock_error`](Self::stock_error), and as the error
/// [`source`](std::error::Error::source).
#[derive(Debug)]
pub struct OrderError {
    kind: ErrorKind,
}

impl OrderError {
    /// Returns `true` if the cart could not be priced.
    #[must_use]
    pub fn is_pricing(&self) -> bool {
        matches!(self.kind, ErrorKind::Pricing(_))
    }

    /// Returns `true` if some ISBN in the cart lacked stock.
    #[must_use]
    pub fn is_stock(&self) -> bool {
        matches!(self.kind, ErrorKind::Stock(_))
    }

    /// Returns the pricing failure, if that is why the order failed.
    #[must_use]
    pub fn pricing_error(&self) -> Option<&SubtotalError> {
        match &self.kind {
            ErrorKind::Pricing(e) => Some(e),
            ErrorKind::Stock(_) => None,
        }
    }

    /// Returns the stock failure, if that is why the order failed.
    #[must_use]
    pub fn stock_error(&self) -> Option<&CheckoutError> {
        match &self.kind {
            ErrorKind::Stock(e) => Some(e),
            ErrorKind::Pricing(_) => None,
        }
    }
}

impl From<SubtotalError> for OrderError {
    fn from(e: SubtotalError) -> Self {
        Self {
            kind: ErrorKind::Pricing(e),
        }
    }
}

impl From<CheckoutError> for OrderError {
    fn from(e: CheckoutError) -> Self {
        Self {
            kind: ErrorKind::Stock(e),
        }
    }
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The wrapped errors carry the backtrace, captured where they arose.
        match &self.kind {
            ErrorKind::Pricing(e) => write!(f, "order could not be priced: {e}"),
            ErrorKind::Stock(e) => write!(f, "order could not be filled: {e}"),
        }
    }
}

impl std::error::Error for OrderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ErrorKind::Pricing(e) => Some(e),
            ErrorKind::Stock(e) => Some(e),
        }
    }
}
