//! The bookstore: catalog, inventory and pricing behind one thread-safe handle.

use std::backtrace::Backtrace;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::{Cart, Catalog, Inventory, Isbn, OutOfStockError, PriceCalculator, SubtotalError};

/// A bookstore that takes orders from many threads at once.
///
/// A `Bookstore` is `Send + Sync`. Create one at startup and share it, e.g.
/// in an [`Arc`](std::sync::Arc) or a `static`, between request handlers.
/// All methods take `&self`.
///
/// The catalog and price calculator are fixed when the store is created. The
/// inventory is protected by a lock, so concurrent orders never oversell:
/// each [`place_order`](Self::place_order) checks and removes stock as one
/// step, and [`stock_of`](Self::stock_of) always sees stock either before or
/// after an order, never part-way through.
///
/// # Example
///
/// ```
/// use std::sync::Arc;
/// use std::thread;
///
/// use bookshop::{Bookstore, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "A. Author", 1_000)?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 10)?;
///
/// let store = Arc::new(Bookstore::new(catalog, inventory, PriceCalculator::new()));
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
/// let handler = {
///     let store = Arc::clone(&store);
///     thread::spawn(move || store.place_order(&cart).map_err(|e| e.to_string()))
/// };
/// assert_eq!(handler.join().unwrap()?, 2_000);
/// assert_eq!(store.stock_of(&isbn), 8);
/// # Ok(())
/// # }
/// ```
pub struct Bookstore {
    catalog: Catalog,
    calculator: PriceCalculator,
    inventory: Mutex<Inventory>,
}

impl Bookstore {
    /// Creates a bookstore from its parts.
    #[must_use]
    pub const fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self {
            catalog,
            calculator,
            inventory: Mutex::new(inventory),
        }
    }

    /// Places an order for a cart, returning its total in cents after discounts.
    ///
    /// The cart is priced first, then its copies are removed from stock. If
    /// either step fails, stock is left unchanged. The cart itself is never
    /// modified.
    ///
    /// # Errors
    ///
    /// Returns a [`PlaceOrderError`]:
    ///
    /// - [`PlaceOrderError::is_pricing`] if the cart cannot be priced, e.g.
    ///   it holds an ISBN that is not in the catalog. This is checked first.
    /// - [`PlaceOrderError::is_out_of_stock`] if any ISBN lacks enough stock.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, PlaceOrderError> {
        // Pricing reads only immutable state, so do it outside the lock.
        let total = self
            .calculator
            .total_cents(cart, &self.catalog)
            .map_err(|e| PlaceOrderError::new(ErrorKind::Pricing(e)))?;
        self.inventory()
            .checkout(cart)
            .map_err(|e| PlaceOrderError::new(ErrorKind::OutOfStock(e)))?;
        Ok(total)
    }

    /// Returns how many copies of a book are in stock. 0 for unknown ISBNs.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inventory().stock_of(isbn)
    }

    /// Returns the store's catalog.
    #[must_use]
    pub const fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Locks the inventory.
    fn inventory(&self) -> MutexGuard<'_, Inventory> {
        // The lock is only poisoned if a thread panicked while holding it.
        // `Inventory` methods validate before mutating and do not panic
        // part-way through an update, so the data is still consistent and it
        // is safe to keep serving orders.
        self.inventory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for Bookstore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bookstore")
            .field("catalog", &self.catalog)
            .field("calculator", &self.calculator)
            .field("inventory", &*self.inventory())
            .finish()
    }
}

/// An order could not be placed. Stock was left unchanged.
///
/// Use [`is_pricing`](Self::is_pricing) and
/// [`is_out_of_stock`](Self::is_out_of_stock) to find out what went wrong;
/// exactly one returns `true`. The underlying error, with full details, is
/// available from [`pricing_error`](Self::pricing_error) or
/// [`out_of_stock_error`](Self::out_of_stock_error), and via
/// [`Error::source`](std::error::Error::source).
#[derive(Debug)]
pub struct PlaceOrderError {
    // Boxed to keep `Result<u64, PlaceOrderError>` small on the success path.
    kind: Box<ErrorKind>,
}

#[derive(Debug)]
enum ErrorKind {
    Pricing(SubtotalError),
    OutOfStock(OutOfStockError),
}

impl PlaceOrderError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind: Box::new(kind),
        }
    }

    /// Returns `true` if the cart could not be priced.
    #[must_use]
    pub const fn is_pricing(&self) -> bool {
        matches!(*self.kind, ErrorKind::Pricing(_))
    }

    /// Returns `true` if some books did not have enough stock.
    #[must_use]
    pub const fn is_out_of_stock(&self) -> bool {
        matches!(*self.kind, ErrorKind::OutOfStock(_))
    }

    /// Returns the pricing error, e.g. to list ISBNs missing from the catalog.
    #[must_use]
    pub const fn pricing_error(&self) -> Option<&SubtotalError> {
        match &*self.kind {
            ErrorKind::Pricing(e) => Some(e),
            ErrorKind::OutOfStock(_) => None,
        }
    }

    /// Returns the stock error, e.g. to list which books were short.
    #[must_use]
    pub const fn out_of_stock_error(&self) -> Option<&OutOfStockError> {
        match &*self.kind {
            ErrorKind::OutOfStock(e) => Some(e),
            ErrorKind::Pricing(_) => None,
        }
    }

    /// Returns the backtrace captured when the underlying error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        match &*self.kind {
            ErrorKind::Pricing(e) => e.backtrace(),
            ErrorKind::OutOfStock(e) => e.backtrace(),
        }
    }
}

impl fmt::Display for PlaceOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.kind {
            ErrorKind::Pricing(e) => write!(f, "cannot place order: {e}"),
            ErrorKind::OutOfStock(e) => write!(f, "cannot place order: {e}"),
        }
    }
}

impl std::error::Error for PlaceOrderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &*self.kind {
            ErrorKind::Pricing(e) => Some(e),
            ErrorKind::OutOfStock(e) => Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::thread;

    use super::*;
    use crate::BulkDiscount;

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const UNLISTED: &str = "9780000000002";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    /// A: 1000 cents, 10 in stock. B: 500 cents, 3 in stock. 10% off 5+ copies.
    fn store() -> Bookstore {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Ann", 1_000).unwrap();
        catalog.add(isbn(B), "B", "Bob", 500).unwrap();

        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), 10).unwrap();
        inventory.restock(isbn(B), 3).unwrap();
        inventory.restock(isbn(UNLISTED), 5).unwrap();

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(5, 10).unwrap());

        Bookstore::new(catalog, inventory, calculator)
    }

    #[test]
    fn place_order_returns_discounted_total_and_removes_stock() {
        let store = store();
        // Below the bulk threshold: 1000 + 2 x 500.
        assert_eq!(store.place_order(&cart(&[(A, 1), (B, 2)])).unwrap(), 2_000);
        // At the threshold: 5 x 1000, less 10%.
        assert_eq!(store.place_order(&cart(&[(A, 5)])).unwrap(), 4_500);

        assert_eq!(store.stock_of(&isbn(A)), 4);
        assert_eq!(store.stock_of(&isbn(B)), 1);
    }

    #[test]
    fn empty_cart_costs_nothing() {
        let store = store();
        assert_eq!(store.place_order(&Cart::new()).unwrap(), 0);
    }

    #[test]
    fn stock_of_unknown_isbn_is_zero() {
        assert_eq!(store().stock_of(&isbn("9780000000019")), 0);
    }

    #[test]
    fn pricing_failure_changes_nothing() {
        let store = store();
        // UNLISTED is in stock but not in the catalog.
        let err = store
            .place_order(&cart(&[(A, 1), (UNLISTED, 1)]))
            .unwrap_err();
        assert!(err.is_pricing());
        assert!(!err.is_out_of_stock());
        assert!(err.out_of_stock_error().is_none());
        assert_eq!(
            err.pricing_error().unwrap().missing_isbns(),
            [isbn(UNLISTED)]
        );
        assert!(err.source().is_some());
        assert_eq!(
            err.to_string(),
            format!("cannot place order: cart holds ISBNs not in the catalog: {UNLISTED}")
        );

        assert_eq!(store.stock_of(&isbn(A)), 10);
        assert_eq!(store.stock_of(&isbn(UNLISTED)), 5);
    }

    #[test]
    fn pricing_is_checked_before_stock() {
        let store = store();
        let err = store
            .place_order(&cart(&[(B, 100), (UNLISTED, 1)]))
            .unwrap_err();
        assert!(err.is_pricing());
    }

    #[test]
    fn stock_failure_changes_nothing() {
        let store = store();
        let err = store.place_order(&cart(&[(A, 2), (B, 4)])).unwrap_err();
        assert!(err.is_out_of_stock());
        assert!(!err.is_pricing());
        assert!(err.pricing_error().is_none());

        let shortages = err.out_of_stock_error().unwrap().shortages();
        assert_eq!(shortages.len(), 1);
        assert_eq!(shortages[0].isbn(), &isbn(B));
        assert_eq!((shortages[0].requested(), shortages[0].available()), (4, 3));
        assert!(err.source().is_some());
        assert_eq!(
            err.to_string(),
            format!("cannot place order: not enough stock: {B} (requested 4, available 3)")
        );

        assert_eq!(store.stock_of(&isbn(A)), 10);
        assert_eq!(store.stock_of(&isbn(B)), 3);
    }

    #[test]
    fn catalog_is_readable() {
        let store = store();
        assert_eq!(store.catalog().get(&isbn(A)).unwrap().title(), "A");
    }

    #[test]
    fn debug_output_includes_parts() {
        let debug = format!("{:?}", store());
        assert!(debug.starts_with("Bookstore {"), "{debug}");
        assert!(debug.contains("inventory"), "{debug}");
    }

    #[test]
    fn bookstore_is_send_and_sync() {
        const fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Bookstore>();
        assert_send_sync::<PlaceOrderError>();
    }

    /// Many threads race to buy the same books while others read stock.
    /// Exactly the stocked copies are sold, never more, and readers only
    /// ever see stock go down.
    #[test]
    fn concurrent_orders_never_oversell() {
        const THREADS: u32 = 16;
        const ATTEMPTS_PER_THREAD: u32 = 50;

        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Ann", 1_000).unwrap();
        catalog.add(isbn(B), "B", "Bob", 500).unwrap();
        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), 200).unwrap();
        inventory.restock(isbn(B), 100).unwrap();
        let store = Arc::new(Bookstore::new(catalog, inventory, PriceCalculator::new()));

        // Each order takes 2 of A and 1 of B, so at most 100 can succeed.
        let order = cart(&[(A, 2), (B, 1)]);
        let succeeded = AtomicU32::new(0);
        let failed = AtomicU32::new(0);
        let revenue = AtomicU64::new(0);
        let done = AtomicU32::new(0);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    for _ in 0..ATTEMPTS_PER_THREAD {
                        match store.place_order(&order) {
                            Ok(total) => {
                                succeeded.fetch_add(1, Ordering::Relaxed);
                                revenue.fetch_add(total, Ordering::Relaxed);
                            }
                            Err(e) => {
                                assert!(e.is_out_of_stock(), "{e}");
                                failed.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                    done.fetch_add(1, Ordering::Release);
                });
            }

            // Admin dashboards reading stock concurrently.
            for _ in 0..2 {
                s.spawn(|| {
                    let mut last_a = u32::MAX;
                    let mut last_b = u32::MAX;
                    while done.load(Ordering::Acquire) < THREADS {
                        let a = store.stock_of(&isbn(A));
                        let b = store.stock_of(&isbn(B));
                        assert!(a <= last_a && b <= last_b, "stock went up");
                        last_a = a;
                        last_b = b;
                    }
                });
            }
        });

        assert_eq!(succeeded.load(Ordering::Relaxed), 100);
        assert_eq!(
            failed.load(Ordering::Relaxed),
            THREADS * ATTEMPTS_PER_THREAD - 100
        );
        assert_eq!(revenue.load(Ordering::Relaxed), 100 * 2_500);
        assert_eq!(store.stock_of(&isbn(A)), 0);
        assert_eq!(store.stock_of(&isbn(B)), 0);
    }
}
