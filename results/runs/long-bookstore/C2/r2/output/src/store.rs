//! The bookstore: catalog, inventory and pricing behind one thread-safe API.

use std::backtrace::Backtrace;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::{
    Cart, Catalog, InsufficientStockError, Inventory, Isbn, PriceCalculator, SubtotalError,
};

/// A bookstore that prices and fulfils orders.
///
/// A `Bookstore` is `Send + Sync`, and [`place_order`](Self::place_order) and
/// [`stock_of`](Self::stock_of) take `&self`, so one instance can be shared
/// (for example in an [`Arc`](std::sync::Arc)) by many threads at once.
/// Orders are atomic: concurrent orders never sell more copies than are in
/// stock, and readers never see a partly-applied order.
///
/// The catalog and price calculator are fixed when the store is created; the
/// inventory changes as orders are placed.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use std::thread;
/// use bookshop::{Bookstore, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Author", 1_000)?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 10)?;
///
/// let store = Arc::new(Bookstore::new(catalog, inventory, PriceCalculator::new()));
///
/// let handles: Vec<_> = (0..4)
///     .map(|_| {
///         let store = Arc::clone(&store);
///         let isbn = isbn.clone();
///         thread::spawn(move || {
///             let mut cart = Cart::new();
///             cart.add(isbn, 2).unwrap();
///             store.place_order(&cart).unwrap()
///         })
///     })
///     .collect();
/// for handle in handles {
///     assert_eq!(handle.join().unwrap(), 2_000);
/// }
/// assert_eq!(store.stock_of(&isbn), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct Bookstore {
    catalog: Catalog,
    calculator: PriceCalculator,
    inventory: Mutex<Inventory>,
}

impl Bookstore {
    /// Creates a bookstore from its catalog, starting inventory and price
    /// calculator.
    #[must_use]
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self {
            catalog,
            calculator,
            inventory: Mutex::new(inventory),
        }
    }

    /// Prices the cart and checks it out against the inventory.
    ///
    /// On success, the cart's copies are removed from stock and the total in
    /// cents after discounts (see [`PriceCalculator::total_cents`]) is
    /// returned. An empty cart costs 0 and changes nothing.
    ///
    /// The cart is priced before stock is touched, and checkout is all or
    /// nothing, so on error the inventory is unchanged.
    ///
    /// # Errors
    ///
    /// Returns a [`PlaceOrderError`]:
    ///
    /// - [`PlaceOrderError::pricing_error`] is `Some` if the cart cannot be
    ///   priced (an ISBN is not in the catalog, or the subtotal overflows).
    ///   Pricing is checked first.
    /// - [`PlaceOrderError::stock_error`] is `Some` if an ISBN does not have
    ///   enough stock.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, PlaceOrderError> {
        // Pricing reads only the immutable catalog and calculator, so it runs
        // outside the lock and keeps the critical section short.
        let total = self
            .calculator
            .total_cents(cart, &self.catalog)
            .map_err(|e| PlaceOrderError::new(PlaceOrderErrorKind::Pricing(e)))?;
        self.inventory()
            .checkout(cart)
            .map_err(|e| PlaceOrderError::new(PlaceOrderErrorKind::Stock(e)))?;
        Ok(total)
    }

    /// Returns the number of copies currently in stock, or 0 for an ISBN that
    /// has never been stocked.
    ///
    /// Safe to call while orders are being placed on other threads; the
    /// result reflects either all or none of each concurrent order.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inventory().stock_of(isbn)
    }

    /// Returns the store's catalog.
    #[must_use]
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Returns the store's price calculator.
    #[must_use]
    pub fn calculator(&self) -> &PriceCalculator {
        &self.calculator
    }

    fn inventory(&self) -> MutexGuard<'_, Inventory> {
        // `Inventory::checkout` validates everything before mutating and its
        // mutation cannot panic, so the inventory is consistent even if a
        // thread panicked while holding the lock. Recovering from poisoning
        // keeps one panicking request handler from taking down every other.
        self.inventory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug)]
enum PlaceOrderErrorKind {
    Pricing(SubtotalError),
    Stock(InsufficientStockError),
}

/// An error returned by [`Bookstore::place_order`].
///
/// Exactly one of [`pricing_error`](Self::pricing_error) and
/// [`stock_error`](Self::stock_error) returns `Some`. The same underlying
/// error is also available via [`std::error::Error::source`].
#[derive(Debug)]
pub struct PlaceOrderError {
    kind: PlaceOrderErrorKind,
    backtrace: Backtrace,
}

impl PlaceOrderError {
    fn new(kind: PlaceOrderErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns why the cart could not be priced, if that is what went wrong.
    #[must_use]
    pub fn pricing_error(&self) -> Option<&SubtotalError> {
        match &self.kind {
            PlaceOrderErrorKind::Pricing(e) => Some(e),
            PlaceOrderErrorKind::Stock(_) => None,
        }
    }

    /// Returns which ISBN was out of stock, if that is what went wrong.
    #[must_use]
    pub fn stock_error(&self) -> Option<&InsufficientStockError> {
        match &self.kind {
            PlaceOrderErrorKind::Stock(e) => Some(e),
            PlaceOrderErrorKind::Pricing(_) => None,
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for PlaceOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            PlaceOrderErrorKind::Pricing(e) => write!(f, "cannot price order: {e}"),
            PlaceOrderErrorKind::Stock(e) => write!(f, "cannot fulfil order: {e}"),
        }
    }
}

impl std::error::Error for PlaceOrderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            PlaceOrderErrorKind::Pricing(e) => Some(e),
            PlaceOrderErrorKind::Stock(e) => Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BulkDiscount;
    use std::error::Error as _;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9780000000002";

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, qty) in items {
            cart.add(isbn(text), qty).unwrap();
        }
        cart
    }

    /// A costs 1000, B costs 500; stock A=5, B=3. C is not in the catalog
    /// but has stock 10. Bulk discount: 10% off 4 or more copies.
    fn store() -> Bookstore {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Jane", 1_000).unwrap();
        catalog.add(isbn(B), "B", "John", 500).unwrap();
        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), 5).unwrap();
        inventory.restock(isbn(B), 3).unwrap();
        inventory.restock(isbn(C), 10).unwrap();
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(4, 10).unwrap());
        Bookstore::new(catalog, inventory, calculator)
    }

    fn stock(store: &Bookstore) -> [u32; 3] {
        [A, B, C].map(|s| store.stock_of(&isbn(s)))
    }

    #[test]
    fn successful_order_returns_total_and_removes_stock() {
        let store = store();
        assert_eq!(store.place_order(&cart(&[(A, 1), (B, 1)])).unwrap(), 1_500);
        assert_eq!(stock(&store), [4, 2, 10]);
    }

    #[test]
    fn total_includes_discounts() {
        let store = store();
        // 3 * 1000 + 1 * 500 = 3500, minus 10%.
        assert_eq!(store.place_order(&cart(&[(A, 3), (B, 1)])).unwrap(), 3_150);
        assert_eq!(stock(&store), [2, 2, 10]);
    }

    #[test]
    fn empty_cart_costs_nothing() {
        let store = store();
        assert_eq!(store.place_order(&Cart::new()).unwrap(), 0);
        assert_eq!(stock(&store), [5, 3, 10]);
    }

    #[test]
    fn unpriceable_cart_changes_nothing() {
        let store = store();
        // C is in stock but not in the catalog.
        let err = store.place_order(&cart(&[(A, 1), (C, 1)])).unwrap_err();
        assert_eq!(err.pricing_error().unwrap().unknown_isbn(), Some(&isbn(C)));
        assert!(err.stock_error().is_none());
        assert!(err.source().is_some());
        assert!(err.to_string().contains(C));
        assert_eq!(stock(&store), [5, 3, 10]);
    }

    #[test]
    fn out_of_stock_cart_changes_nothing() {
        let store = store();
        let err = store.place_order(&cart(&[(A, 2), (B, 4)])).unwrap_err();
        let stock_err = err.stock_error().unwrap();
        assert_eq!(stock_err.isbn(), &isbn(B));
        assert_eq!((stock_err.requested(), stock_err.available()), (4, 3));
        assert!(err.pricing_error().is_none());
        assert!(err.source().is_some());
        assert_eq!(stock(&store), [5, 3, 10]);
    }

    #[test]
    fn pricing_is_checked_before_stock() {
        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), 1).unwrap();
        let store = Bookstore::new(Catalog::new(), inventory, PriceCalculator::new());
        let err = store.place_order(&cart(&[(A, 5)])).unwrap_err();
        assert!(err.pricing_error().is_some());
        assert_eq!(store.stock_of(&isbn(A)), 1);
    }

    #[test]
    fn accessors_expose_catalog_and_calculator() {
        let store = store();
        assert_eq!(store.catalog().get(&isbn(A)).unwrap().price_cents(), 1_000);
        let total = store
            .calculator()
            .total_cents(&cart(&[(B, 4)]), store.catalog())
            .unwrap();
        assert_eq!(total, 1_800);
        assert_eq!(stock(&store), [5, 3, 10]);
    }

    #[test]
    fn bookstore_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Bookstore>();
        assert_send_sync::<PlaceOrderError>();
    }

    /// Many threads race to buy a limited stock while a "dashboard" thread
    /// reads stock levels. No copy may be oversold, every successful order
    /// must be charged, and stock seen by readers must only ever decrease
    /// and stay consistent across the two ISBNs bought together.
    #[test]
    fn concurrent_orders_never_oversell() {
        const THREADS: usize = 16;
        const ATTEMPTS: usize = 50;
        const STOCK: u32 = 300;

        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "A", "Jane", 700).unwrap();
        catalog.add(isbn(B), "B", "John", 300).unwrap();
        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), STOCK).unwrap();
        inventory.restock(isbn(B), STOCK).unwrap();
        let store = Arc::new(Bookstore::new(catalog, inventory, PriceCalculator::new()));

        let barrier = Arc::new(Barrier::new(THREADS + 1));
        let successes = Arc::new(AtomicUsize::new(0));
        let failures = Arc::new(AtomicUsize::new(0));
        let revenue = Arc::new(AtomicU64::new(0));
        let done = Arc::new(AtomicBool::new(false));

        // Each order buys one A and one B, so A and B stock must always match.
        let dashboard = {
            let store = Arc::clone(&store);
            let done = Arc::clone(&done);
            thread::spawn(move || {
                let mut last = STOCK;
                while !done.load(Ordering::Acquire) {
                    let a = store.stock_of(&isbn(A));
                    let b = store.stock_of(&isbn(B));
                    assert!(a <= last, "stock went up: {last} -> {a}");
                    // B is read after A, so it can only be lower or equal.
                    assert!(b <= a, "partial order observed: A={a} B={b}");
                    last = a;
                }
            })
        };

        let buyers: Vec<_> = (0..THREADS)
            .map(|_| {
                let store = Arc::clone(&store);
                let barrier = Arc::clone(&barrier);
                let successes = Arc::clone(&successes);
                let failures = Arc::clone(&failures);
                let revenue = Arc::clone(&revenue);
                thread::spawn(move || {
                    let cart = cart(&[(A, 1), (B, 1)]);
                    barrier.wait();
                    for _ in 0..ATTEMPTS {
                        match store.place_order(&cart) {
                            Ok(total) => {
                                successes.fetch_add(1, Ordering::Relaxed);
                                revenue.fetch_add(total, Ordering::Relaxed);
                            }
                            Err(e) => {
                                assert!(e.stock_error().is_some(), "{e}");
                                failures.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                })
            })
            .collect();

        barrier.wait();
        for buyer in buyers {
            buyer.join().unwrap();
        }
        done.store(true, Ordering::Release);
        dashboard.join().unwrap();

        let successes = successes.load(Ordering::Relaxed);
        assert_eq!(successes, STOCK as usize);
        assert_eq!(
            failures.load(Ordering::Relaxed),
            THREADS * ATTEMPTS - STOCK as usize
        );
        assert_eq!(revenue.load(Ordering::Relaxed), u64::from(STOCK) * 1_000);
        assert_eq!(store.stock_of(&isbn(A)), 0);
        assert_eq!(store.stock_of(&isbn(B)), 0);
    }

    #[test]
    fn store_survives_a_panicking_thread() {
        let store = Arc::new(store());
        let panicker = {
            let store = Arc::clone(&store);
            thread::spawn(move || {
                let _guard = store.inventory();
                panic!("request handler bug");
            })
        };
        assert!(panicker.join().is_err());
        assert_eq!(store.place_order(&cart(&[(A, 1)])).unwrap(), 1_000);
        assert_eq!(store.stock_of(&isbn(A)), 4);
    }
}
