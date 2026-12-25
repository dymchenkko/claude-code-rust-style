//! A bookstore handle that prices and places orders, safe to share across threads.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;
use std::sync::{Arc, RwLock};

use crate::{Cart, Catalog, Inventory, Isbn, PriceCalculator, StockError, SubtotalError};

/// A catalog, inventory and price calculator that orders are placed against.
///
/// `Bookstore` is a cheap handle: cloning it gives another handle to the same
/// store, with the same stock. It is `Send` and `Sync`, so it can be created
/// once at startup and shared by request handlers on many threads, either by
/// reference or by cloning.
///
/// The catalog and price calculator are fixed once the store is created. The
/// inventory is behind a lock: each [`place_order`](Self::place_order) takes
/// its copies from stock atomically, so concurrent orders never oversell, and
/// [`stock_of`](Self::stock_of) always sees stock either before or after any
/// given order, never part-way through.
///
/// # Examples
///
/// ```
/// use bookshop::{Bookstore, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Title", "Ada", 1_000)?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn, 10)?;
/// let store = Bookstore::new(catalog, inventory, PriceCalculator::new());
///
/// std::thread::scope(|s| {
///     for _ in 0..4 {
///         s.spawn(|| {
///             let mut cart = Cart::new();
///             cart.add(isbn, 2).unwrap();
///             store.place_order(&cart).unwrap();
///         });
///     }
/// });
/// assert_eq!(store.stock_of(&isbn), 2);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct Bookstore {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    catalog: Catalog,
    calculator: PriceCalculator,
    // A read-write lock lets stock queries run concurrently with each other;
    // orders take the write lock only for the stock check and update.
    inventory: RwLock<Inventory>,
}

impl Bookstore {
    /// Creates a store selling from `catalog` and `inventory`, priced by `calculator`.
    #[must_use]
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self {
            inner: Arc::new(Inner {
                catalog,
                calculator,
                inventory: RwLock::new(inventory),
            }),
        }
    }

    /// Takes `cart`'s copies from stock and returns the order total in cents.
    ///
    /// The total is the cart's subtotal minus the best applicable discount, as
    /// computed by [`PriceCalculator::total_cents`]. On error, stock is left
    /// unchanged. The cart itself is never modified.
    ///
    /// # Errors
    ///
    /// Returns an [`OrderError`] if
    ///
    /// - the cart cannot be priced, e.g. because it holds an ISBN that is not
    ///   in the catalog ([`OrderError::is_pricing`]), or
    /// - some ISBN has fewer copies in stock than the cart requests
    ///   ([`OrderError::is_out_of_stock`]).
    ///
    /// Pricing is checked first, so a cart that fails both is reported as a
    /// pricing error.
    ///
    /// # Panics
    ///
    /// If another thread panicked while holding the inventory lock.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, OrderError> {
        // The catalog and calculator never change, so pricing needs no lock
        // and cannot be invalidated by orders placed in the meantime.
        let total = self
            .inner
            .calculator
            .total_cents(cart, &self.inner.catalog)?;
        self.inner
            .inventory
            .write()
            .expect("inventory lock poisoned by a panic in another thread")
            .checkout(cart)?;
        Ok(total)
    }

    /// Returns the number of copies of `isbn` currently in stock, or 0 if none.
    ///
    /// # Panics
    ///
    /// If another thread panicked while holding the inventory lock.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inner
            .inventory
            .read()
            .expect("inventory lock poisoned by a panic in another thread")
            .stock_of(isbn)
    }
}

#[derive(Debug)]
enum OrderErrorKind {
    Pricing(SubtotalError),
    Stock(StockError),
}

/// The error returned when [`Bookstore::place_order`] fails.
///
/// Use [`is_pricing`](Self::is_pricing) and
/// [`is_out_of_stock`](Self::is_out_of_stock) to tell the cases apart, and
/// [`pricing_error`](Self::pricing_error) or [`stock_error`](Self::stock_error)
/// for the details, such as which ISBN was unknown or short.
#[derive(Debug)]
pub struct OrderError {
    kind: OrderErrorKind,
    backtrace: Backtrace,
}

impl OrderError {
    fn new(kind: OrderErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the cart could not be priced.
    #[must_use]
    pub fn is_pricing(&self) -> bool {
        matches!(self.kind, OrderErrorKind::Pricing(_))
    }

    /// Returns `true` if some book in the cart did not have enough stock.
    #[must_use]
    pub fn is_out_of_stock(&self) -> bool {
        matches!(self.kind, OrderErrorKind::Stock(_))
    }

    /// Returns why pricing failed, if [`is_pricing`](Self::is_pricing) is `true`.
    #[must_use]
    pub fn pricing_error(&self) -> Option<&SubtotalError> {
        match &self.kind {
            OrderErrorKind::Pricing(e) => Some(e),
            OrderErrorKind::Stock(_) => None,
        }
    }

    /// Returns which book was short, if [`is_out_of_stock`](Self::is_out_of_stock) is `true`.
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
        Self::new(OrderErrorKind::Pricing(e))
    }
}

impl From<StockError> for OrderError {
    fn from(e: StockError) -> Self {
        Self::new(OrderErrorKind::Stock(e))
    }
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            OrderErrorKind::Pricing(e) => write!(f, "cannot place order: {e}")?,
            OrderErrorKind::Stock(e) => write!(f, "cannot place order: {e}")?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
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
