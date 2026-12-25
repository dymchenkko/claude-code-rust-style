//! The store as a whole, shared by a multi-threaded web application.

use std::fmt;
use std::sync::{Mutex, MutexGuard};

use crate::cart::{Cart, SubtotalError};
use crate::catalog::Catalog;
use crate::discount::PriceCalculator;
use crate::inventory::{CheckoutError, Inventory};
use crate::isbn::Isbn;

/// Why an order could not be placed. When placing an order fails, stock is
/// left unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlaceOrderError {
    /// The cart could not be priced (an ISBN isn't in the catalog, or the
    /// subtotal overflows).
    Pricing(SubtotalError),
    /// Some ISBN in the cart doesn't have enough stock.
    Stock(CheckoutError),
}

impl fmt::Display for PlaceOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlaceOrderError::Pricing(e) => write!(f, "cannot price order: {e}"),
            PlaceOrderError::Stock(e) => write!(f, "cannot fulfil order: {e}"),
        }
    }
}

impl std::error::Error for PlaceOrderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PlaceOrderError::Pricing(e) => Some(e),
            PlaceOrderError::Stock(e) => Some(e),
        }
    }
}

impl From<SubtotalError> for PlaceOrderError {
    fn from(e: SubtotalError) -> Self {
        PlaceOrderError::Pricing(e)
    }
}

impl From<CheckoutError> for PlaceOrderError {
    fn from(e: CheckoutError) -> Self {
        PlaceOrderError::Stock(e)
    }
}

/// A catalog, inventory and price calculator, safe to share between threads.
///
/// `Bookstore` is `Send + Sync`, and every method takes `&self`, so a web
/// application can create one at startup and share it (for example in an
/// `Arc`, or as a `static`) between all request handlers. The catalog and
/// calculator are read-only; the inventory is behind a lock, so concurrent
/// orders can never sell the same copy twice.
pub struct Bookstore {
    catalog: Catalog,
    calculator: PriceCalculator,
    inventory: Mutex<Inventory>,
}

impl Bookstore {
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Bookstore {
        Bookstore {
            catalog,
            calculator,
            inventory: Mutex::new(inventory),
        }
    }

    /// Prices `cart` and removes its copies from stock, returning the total in
    /// cents after discounts.
    ///
    /// All or nothing: if the cart can't be priced or any ISBN is short,
    /// stock is left unchanged and the error says why. Pricing is checked
    /// first, so a cart with an ISBN that isn't in the catalog reports
    /// [`PlaceOrderError::Pricing`] even if it is also out of stock.
    ///
    /// The cart itself is not modified.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, PlaceOrderError> {
        // Price outside the lock: discounts may be arbitrary user code, and
        // pricing doesn't depend on stock.
        let total = self.calculator.total_cents(cart, &self.catalog)?;
        self.inventory().checkout(cart)?;
        Ok(total)
    }

    /// Copies of `isbn` currently in stock; 0 for unknown ISBNs.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inventory().stock_of(isbn)
    }

    /// Adds `quantity` copies of `isbn` to stock.
    ///
    /// # Panics
    ///
    /// Panics if the stock of `isbn` would exceed `u32::MAX`; stock is left
    /// unchanged.
    pub fn restock(&self, isbn: Isbn, quantity: u32) {
        self.inventory().restock(isbn, quantity);
    }

    /// The store's catalog, for listing and looking up books.
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    fn inventory(&self) -> MutexGuard<'_, Inventory> {
        // A panic while the lock is held cannot leave the inventory half
        // updated (every Inventory method either panics before mutating or
        // doesn't panic), so a poisoned lock is safe to keep using. Recovering
        // keeps one panicking request from taking the whole store down.
        self.inventory
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discount::{AuthorDiscount, BulkDiscount};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::thread;

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    const DUNE: &str = "9780306406157";
    const EMMA: &str = "9781861972712";
    const MISSING: &str = "9780000000002";

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(s, q) in items {
            cart.add(isbn(s), q);
        }
        cart
    }

    fn store(dune_stock: u32, emma_stock: u32) -> Bookstore {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(DUNE), "Dune", "Frank Herbert", 1000)
            .unwrap();
        catalog.add(isbn(EMMA), "Emma", "Jane Austen", 500).unwrap();
        let mut inventory = Inventory::new();
        inventory.restock(isbn(DUNE), dune_stock);
        inventory.restock(isbn(EMMA), emma_stock);
        let mut calc = PriceCalculator::new();
        calc.add_discount(AuthorDiscount::new("Frank Herbert", 10));
        calc.add_discount(BulkDiscount::new(10, 20));
        Bookstore::new(catalog, inventory, calc)
    }

    #[test]
    fn bookstore_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Bookstore>();
    }

    #[test]
    fn place_order_returns_discounted_total_and_removes_stock() {
        let store = store(5, 5);
        // Subtotal 2000 + 500 = 2500; author discount 2*100 = 200.
        assert_eq!(store.place_order(&cart(&[(DUNE, 2), (EMMA, 1)])), Ok(2300));
        assert_eq!(store.stock_of(&isbn(DUNE)), 3);
        assert_eq!(store.stock_of(&isbn(EMMA)), 4);
        assert_eq!(store.stock_of(&isbn(MISSING)), 0);
    }

    #[test]
    fn out_of_stock_changes_nothing() {
        let store = store(5, 1);
        let err = store
            .place_order(&cart(&[(DUNE, 2), (EMMA, 2)]))
            .unwrap_err();
        assert_eq!(
            err,
            PlaceOrderError::Stock(CheckoutError::InsufficientStock {
                isbn: isbn(EMMA),
                requested: 2,
                available: 1,
            })
        );
        assert_eq!(store.stock_of(&isbn(DUNE)), 5);
        assert_eq!(store.stock_of(&isbn(EMMA)), 1);
    }

    #[test]
    fn unpriceable_cart_changes_nothing() {
        let store = store(5, 5);
        // Stock the missing book so only pricing can fail.
        store.restock(isbn(MISSING), 5);
        let err = store
            .place_order(&cart(&[(DUNE, 1), (MISSING, 1)]))
            .unwrap_err();
        assert_eq!(
            err,
            PlaceOrderError::Pricing(SubtotalError::UnknownIsbn(isbn(MISSING)))
        );
        assert_eq!(store.stock_of(&isbn(DUNE)), 5);
        assert_eq!(store.stock_of(&isbn(MISSING)), 5);
    }

    #[test]
    fn error_display_and_source() {
        use std::error::Error;
        let err = PlaceOrderError::Stock(CheckoutError::InsufficientStock {
            isbn: isbn(DUNE),
            requested: 3,
            available: 1,
        });
        assert_eq!(
            err.to_string(),
            "cannot fulfil order: not enough stock of ISBN 9780306406157: \
             requested 3, available 1"
        );
        assert!(err.source().is_some());
    }

    #[test]
    fn restock_through_store() {
        let store = store(0, 0);
        assert!(store.place_order(&cart(&[(DUNE, 1)])).is_err());
        store.restock(isbn(DUNE), 1);
        assert_eq!(store.place_order(&cart(&[(DUNE, 1)])), Ok(900));
        assert_eq!(store.catalog().get(&isbn(DUNE)).unwrap().title(), "Dune");
    }

    /// Many threads race to buy limited stock while others read stock levels.
    /// Exactly the available stock must be sold, never more.
    #[test]
    fn concurrent_orders_never_oversell() {
        const STOCK: u32 = 100;
        const THREADS: u32 = 16;
        const ATTEMPTS_PER_THREAD: u32 = 20;

        let store = Arc::new(store(STOCK, STOCK));
        let sold = AtomicU32::new(0);
        let revenue = AtomicU64::new(0);
        // Each order buys 1 Dune and 1 Emma: 1000 + 500 - 100 = 1400.
        let order = cart(&[(DUNE, 1), (EMMA, 1)]);

        thread::scope(|s| {
            for _ in 0..THREADS {
                s.spawn(|| {
                    for _ in 0..ATTEMPTS_PER_THREAD {
                        match store.place_order(&order) {
                            Ok(total) => {
                                sold.fetch_add(1, Ordering::Relaxed);
                                revenue.fetch_add(total, Ordering::Relaxed);
                            }
                            Err(PlaceOrderError::Stock(_)) => {}
                            Err(e) => panic!("unexpected error: {e}"),
                        }
                    }
                });
            }
            // Dashboard readers: stock only ever goes down and the two books
            // are always sold together, so a reading can never exceed STOCK.
            for _ in 0..4 {
                s.spawn(|| {
                    let mut last = STOCK;
                    for _ in 0..1000 {
                        let now = store.stock_of(&isbn(DUNE));
                        assert!(now <= last, "stock went up from {last} to {now}");
                        last = now;
                    }
                });
            }
        });

        assert_eq!(sold.load(Ordering::Relaxed), STOCK);
        assert_eq!(revenue.load(Ordering::Relaxed), u64::from(STOCK) * 1400);
        assert_eq!(store.stock_of(&isbn(DUNE)), 0);
        assert_eq!(store.stock_of(&isbn(EMMA)), 0);
    }

    #[test]
    fn store_keeps_working_after_a_panicking_discount() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(DUNE), "Dune", "Frank Herbert", 1000)
            .unwrap();
        let mut inventory = Inventory::new();
        inventory.restock(isbn(DUNE), 5);
        let mut calc = PriceCalculator::new();
        calc.add_discount(|cart: &Cart, _: &Catalog| {
            if cart.item_count() == 3 {
                panic!("buggy discount");
            }
            0
        });
        let store = Bookstore::new(catalog, inventory, calc);

        let result = thread::scope(|s| s.spawn(|| store.place_order(&cart(&[(DUNE, 3)]))).join());
        assert!(result.is_err(), "discount should have panicked");
        assert_eq!(store.stock_of(&isbn(DUNE)), 5);
        assert_eq!(store.place_order(&cart(&[(DUNE, 1)])), Ok(1000));
        assert_eq!(store.stock_of(&isbn(DUNE)), 4);
    }
}
