//! The [`Bookstore`], which ties the catalog, inventory and pricing together.

use std::backtrace::Backtrace;
use std::fmt;
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::{
    Cart, Catalog, CheckoutError, Inventory, Isbn, PriceCalculator, RestockError, SubtotalError,
};

/// A bookstore that prices and fulfils orders.
///
/// A `Bookstore` is [`Send`] and [`Sync`] and all its methods take `&self`,
/// so a single instance can be shared (for example in an
/// [`Arc`](std::sync::Arc)) by many threads placing orders and reading stock
/// at the same time.
///
/// The catalog and discounts are fixed when the store is created. The
/// inventory is protected by a lock: each [`place_order`](Self::place_order)
/// checks and removes stock as one step, so concurrent orders can never sell
/// more copies than are in stock.
///
/// # Examples
///
/// ```
/// use bookshop::{Bookstore, BulkDiscount, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "Ada", 1_000)?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 10)?;
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(BulkDiscount::new(3, 10)?);
///
/// let store = Bookstore::new(catalog, inventory, calculator);
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 3)?;
/// assert_eq!(store.place_order(&cart)?, 2_700);
/// assert_eq!(store.stock_of(&isbn), 7);
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct Bookstore {
    catalog: Catalog,
    calculator: PriceCalculator,
    inventory: RwLock<Inventory>,
}

impl Bookstore {
    /// Creates a bookstore from its catalog, starting inventory and pricing
    /// rules.
    #[must_use]
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self {
            catalog,
            calculator,
            inventory: RwLock::new(inventory),
        }
    }

    /// Places an order for the cart's contents: removes them from stock and
    /// returns the total in cents, after the best applicable discount.
    ///
    /// Either the whole order succeeds, or nothing changes. The cart itself is
    /// never modified.
    ///
    /// # Errors
    ///
    /// Returns a [`PlaceOrderError`] if:
    ///
    /// - the cart cannot be priced, for example because it holds an ISBN that
    ///   is not in the catalog ([`PlaceOrderError::pricing_error`]), or
    /// - any ISBN in the cart does not have enough stock
    ///   ([`PlaceOrderError::stock_error`]).
    ///
    /// Pricing is checked first, so a cart that fails both reports the pricing
    /// problem.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, PlaceOrderError> {
        // Price before taking the lock: the catalog and discounts never change,
        // and this keeps user-written discount code out of the critical
        // section.
        let total = self
            .calculator
            .total_cents(cart, &self.catalog)
            .map_err(|e| PlaceOrderError::new(ErrorKind::Pricing(Box::new(e))))?;
        self.write_inventory()
            .checkout(cart)
            .map_err(|e| PlaceOrderError::new(ErrorKind::Stock(Box::new(e))))?;
        Ok(total)
    }

    /// Returns the number of copies of the given ISBN currently in stock, or 0
    /// if there are none.
    ///
    /// Concurrent calls don't block each other, only orders and restocks.
    #[must_use]
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.read_inventory().stock_of(isbn)
    }

    /// Adds `quantity` copies of the given ISBN to stock.
    ///
    /// # Errors
    ///
    /// Returns a [`RestockError`] if the stock of this ISBN would exceed
    /// [`u32::MAX`]; see [`Inventory::restock`].
    pub fn restock(&self, isbn: Isbn, quantity: u32) -> Result<(), RestockError> {
        self.write_inventory().restock(isbn, quantity)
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

    // Lock poisoning is ignored: `Inventory`'s methods check everything before
    // changing anything, so a panic on another thread cannot leave the
    // inventory half-updated.
    fn read_inventory(&self) -> RwLockReadGuard<'_, Inventory> {
        self.inventory
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn write_inventory(&self) -> RwLockWriteGuard<'_, Inventory> {
        self.inventory
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The error returned when [`Bookstore::place_order`] fails.
///
/// When this error is returned, no stock has been removed. The underlying
/// error is available from [`pricing_error`](Self::pricing_error),
/// [`stock_error`](Self::stock_error), or [`Error::source`](std::error::Error::source).
#[derive(Debug)]
pub struct PlaceOrderError {
    kind: ErrorKind,
}

#[derive(Debug)]
enum ErrorKind {
    // Boxed to keep `Result<u64, PlaceOrderError>` small.
    Pricing(Box<SubtotalError>),
    Stock(Box<CheckoutError>),
}

impl PlaceOrderError {
    fn new(kind: ErrorKind) -> Self {
        Self { kind }
    }

    /// Returns `true` if the cart could not be priced.
    #[must_use]
    pub fn is_pricing_error(&self) -> bool {
        matches!(self.kind, ErrorKind::Pricing(_))
    }

    /// Returns `true` if the cart could not be filled from stock.
    #[must_use]
    pub fn is_stock_error(&self) -> bool {
        matches!(self.kind, ErrorKind::Stock(_))
    }

    /// Returns why the cart could not be priced, if that is why the order
    /// failed. For example, [`SubtotalError::missing_isbns`] lists ISBNs not
    /// in the catalog.
    #[must_use]
    pub fn pricing_error(&self) -> Option<&SubtotalError> {
        match &self.kind {
            ErrorKind::Pricing(e) => Some(&**e),
            ErrorKind::Stock(_) => None,
        }
    }

    /// Returns why the cart could not be filled from stock, if that is why
    /// the order failed. [`CheckoutError::shortages`] lists each short ISBN
    /// with the quantity requested and available.
    #[must_use]
    pub fn stock_error(&self) -> Option<&CheckoutError> {
        match &self.kind {
            ErrorKind::Stock(e) => Some(&**e),
            ErrorKind::Pricing(_) => None,
        }
    }

    /// Returns the backtrace captured when the underlying error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        match &self.kind {
            ErrorKind::Pricing(e) => e.backtrace(),
            ErrorKind::Stock(e) => e.backtrace(),
        }
    }
}

impl fmt::Display for PlaceOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::Pricing(_) => f.write_str("cannot place order: the cart cannot be priced"),
            ErrorKind::Stock(_) => f.write_str("cannot place order: not enough stock"),
        }
    }
}

impl std::error::Error for PlaceOrderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ErrorKind::Pricing(e) => Some(&**e),
            ErrorKind::Stock(e) => Some(&**e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AuthorDiscount, BulkDiscount};
    use std::error::Error as _;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::thread;

    const A: &str = "9780306406157";
    const B: &str = "9783161484100";
    const C: &str = "9781861972712";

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

    /// A: Ada, 1000 cents. B: Grace, 2000 cents. C: in catalog, never stocked.
    /// Stock: 10 of A, 3 of B. Discounts: 10% off Ada; 20% off 5+ items.
    fn store() -> Bookstore {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Signals", "Ada", 1_000).unwrap();
        catalog.add(isbn(B), "Systems", "Grace", 2_000).unwrap();
        catalog.add(isbn(C), "Structures", "Grace", 500).unwrap();

        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), 10).unwrap();
        inventory.restock(isbn(B), 3).unwrap();

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("Ada", 10).unwrap());
        calculator.add_discount(BulkDiscount::new(5, 20).unwrap());

        Bookstore::new(catalog, inventory, calculator)
    }

    #[test]
    fn place_order_returns_discounted_total_and_removes_stock() {
        let store = store();
        // Subtotal 2_000 + 2_000 = 4_000; Ada discount 200; bulk n/a.
        let total = store.place_order(&cart(&[(A, 2), (B, 1)])).unwrap();
        assert_eq!(total, 3_800);
        assert_eq!(store.stock_of(&isbn(A)), 8);
        assert_eq!(store.stock_of(&isbn(B)), 2);

        // Subtotal 5_000; Ada 500, bulk 1_000 -> 1_000 off.
        assert_eq!(store.place_order(&cart(&[(A, 5)])).unwrap(), 4_000);
        assert_eq!(store.stock_of(&isbn(A)), 3);
    }

    #[test]
    fn out_of_stock_changes_nothing() {
        let store = store();
        let err = store.place_order(&cart(&[(A, 1), (B, 4)])).unwrap_err();
        assert!(err.is_stock_error());
        assert!(!err.is_pricing_error());
        assert!(err.pricing_error().is_none());

        let shortages = err.stock_error().unwrap().shortages();
        assert_eq!(shortages.len(), 1);
        assert_eq!(shortages[0].isbn(), &isbn(B));
        assert_eq!(shortages[0].requested(), 4);
        assert_eq!(shortages[0].available(), 3);

        assert_eq!(store.stock_of(&isbn(A)), 10);
        assert_eq!(store.stock_of(&isbn(B)), 3);
    }

    #[test]
    fn unpriceable_cart_changes_nothing() {
        let store = store();
        let unknown = "9790000000001";
        let err = store
            .place_order(&cart(&[(A, 1), (unknown, 1)]))
            .unwrap_err();
        assert!(err.is_pricing_error());
        assert!(err.stock_error().is_none());
        assert_eq!(
            err.pricing_error().unwrap().missing_isbns(),
            [isbn(unknown)]
        );
        assert_eq!(store.stock_of(&isbn(A)), 10);
    }

    #[test]
    fn pricing_errors_take_precedence_over_stock_errors() {
        let store = store();
        // Unknown ISBN is also out of stock.
        let err = store
            .place_order(&cart(&[("9790000000001", 1)]))
            .unwrap_err();
        assert!(err.is_pricing_error());
    }

    #[test]
    fn catalogued_but_unstocked_book_is_a_stock_error() {
        let store = store();
        let err = store.place_order(&cart(&[(C, 1)])).unwrap_err();
        assert!(err.is_stock_error());
        assert_eq!(err.stock_error().unwrap().shortages()[0].available(), 0);
    }

    #[test]
    fn empty_cart_order_is_free_and_changes_nothing() {
        let store = store();
        assert_eq!(store.place_order(&Cart::new()).unwrap(), 0);
        assert_eq!(store.stock_of(&isbn(A)), 10);
    }

    #[test]
    fn stock_of_unknown_isbn_is_zero() {
        assert_eq!(store().stock_of(&isbn("9790000000001")), 0);
    }

    #[test]
    fn restock_makes_orders_possible() {
        let store = store();
        assert!(store.place_order(&cart(&[(C, 2)])).is_err());
        store.restock(isbn(C), 2).unwrap();
        assert_eq!(store.place_order(&cart(&[(C, 2)])).unwrap(), 1_000);
        assert_eq!(store.stock_of(&isbn(C)), 0);
    }

    #[test]
    fn error_exposes_source_and_message() {
        let store = store();
        let err = store.place_order(&cart(&[(B, 9)])).unwrap_err();
        assert!(err.to_string().contains("stock"), "{err}");
        let source = err.source().unwrap().to_string();
        assert!(source.contains(B), "{source}");
        assert!(err.source().unwrap().is::<CheckoutError>());

        let err = store
            .place_order(&cart(&[("9790000000001", 1)]))
            .unwrap_err();
        assert!(err.source().unwrap().is::<SubtotalError>());
    }

    #[test]
    fn concurrent_orders_never_oversell() {
        const THREADS: usize = 16;
        const ATTEMPTS_PER_THREAD: usize = 50;

        let store = Arc::new(store());
        let one_a = cart(&[(A, 1)]);
        let successes = AtomicUsize::new(0);
        let failures = AtomicUsize::new(0);
        let revenue = AtomicU64::new(0);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    for _ in 0..ATTEMPTS_PER_THREAD {
                        match store.place_order(&one_a) {
                            Ok(total) => {
                                successes.fetch_add(1, Ordering::Relaxed);
                                revenue.fetch_add(total, Ordering::Relaxed);
                            }
                            Err(err) => {
                                assert!(err.is_stock_error(), "{err}");
                                failures.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                });
            }
            // A dashboard reading stock while orders are placed. Stock only
            // goes down, and never below zero.
            s.spawn(|| {
                let mut last = u32::MAX;
                for _ in 0..1_000 {
                    let now = store.stock_of(&isbn(A));
                    assert!(now <= last && now <= 10, "stock went from {last} to {now}");
                    last = now;
                }
            });
        });

        assert_eq!(successes.load(Ordering::Relaxed), 10);
        assert_eq!(
            failures.load(Ordering::Relaxed),
            THREADS * ATTEMPTS_PER_THREAD - 10
        );
        // Each order: 1_000 minus the 10% Ada discount.
        assert_eq!(revenue.load(Ordering::Relaxed), 10 * 900);
        assert_eq!(store.stock_of(&isbn(A)), 0);
    }

    #[test]
    fn concurrent_multi_book_orders_are_all_or_nothing() {
        // Each order wants 1 A and 1 B. Only 3 B are in stock, so exactly 3
        // orders succeed and exactly 3 A are removed.
        let store = store();
        let order = cart(&[(A, 1), (B, 1)]);
        let successes = AtomicUsize::new(0);

        thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..5 {
                        if store.place_order(&order).is_ok() {
                            successes.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });

        assert_eq!(successes.load(Ordering::Relaxed), 3);
        assert_eq!(store.stock_of(&isbn(B)), 0);
        assert_eq!(store.stock_of(&isbn(A)), 7);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_traits<T: Send + Sync + 'static>() {}
        assert_traits::<Bookstore>();
        assert_traits::<PlaceOrderError>();
    }
}
