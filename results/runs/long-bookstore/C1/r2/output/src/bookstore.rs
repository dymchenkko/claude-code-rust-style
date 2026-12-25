//! A bookstore that can be shared by many threads.

use std::error::Error;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::cart::{Cart, SubtotalError};
use crate::catalog::Catalog;
use crate::discount::PriceCalculator;
use crate::inventory::{CheckoutError, Inventory};
use crate::isbn::Isbn;

/// A catalog, inventory and price calculator that together take orders.
///
/// `Bookstore` is `Send + Sync`: share one between threads with
/// [`Arc`](std::sync::Arc), or by reference in scoped threads. Orders and
/// stock queries may run concurrently. Each order is checked and applied
/// atomically, so concurrent orders never oversell stock.
///
/// The catalog and price calculator cannot change after construction.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use std::thread;
///
/// use bookshop::{Bookstore, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Title", "Author", 1000).unwrap();
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 10).unwrap();
/// let store = Arc::new(Bookstore::new(catalog, inventory, PriceCalculator::new()));
///
/// let handler_store = Arc::clone(&store);
/// let handler_isbn = isbn.clone();
/// let handler = thread::spawn(move || {
///     let mut cart = Cart::new();
///     cart.add(handler_isbn, 2).unwrap();
///     handler_store.place_order(&cart)
/// });
///
/// assert_eq!(handler.join().unwrap(), Ok(2000));
/// assert_eq!(store.stock_of(&isbn), 8);
/// ```
#[derive(Debug)]
pub struct Bookstore {
    catalog: Catalog,
    inventory: Mutex<Inventory>,
    calculator: PriceCalculator,
}

impl Bookstore {
    /// Creates a bookstore from its parts.
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self {
            catalog,
            inventory: Mutex::new(inventory),
            calculator,
        }
    }

    /// Prices `cart`, removes its copies from stock, and returns the total
    /// in cents after discounts.
    ///
    /// The cart itself is not modified.
    ///
    /// # Errors
    ///
    /// The cart is priced first, then checked against stock. On any error,
    /// stock is unchanged.
    ///
    /// - [`PlaceOrderError::Pricing`] if the cart cannot be priced; see
    ///   [`PriceCalculator::total_cents`].
    /// - [`PlaceOrderError::Stock`] if the cart is not in stock; see
    ///   [`Inventory::checkout`].
    pub fn place_order(&self, cart: &Cart) -> Result<u64, PlaceOrderError> {
        // The catalog and calculator are immutable, so pricing needs no lock
        // and its result stays valid while the inventory is locked below.
        let total_cents = self
            .calculator
            .total_cents(cart, &self.catalog)
            .map_err(PlaceOrderError::Pricing)?;
        self.lock_inventory()
            .checkout(cart)
            .map_err(PlaceOrderError::Stock)?;
        Ok(total_cents)
    }

    /// Returns the number of copies of `isbn` in stock, or 0 if there are
    /// none.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.lock_inventory().stock_of(isbn)
    }

    /// Locks the inventory, recovering it if a previous holder panicked.
    fn lock_inventory(&self) -> MutexGuard<'_, Inventory> {
        // Recovering from poisoning is safe: `Inventory::checkout` validates
        // every line before changing anything and its updates cannot panic,
        // so the inventory is never left half-updated.
        self.inventory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The reason [`Bookstore::place_order`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceOrderError {
    /// The cart could not be priced.
    Pricing(SubtotalError),
    /// The cart is not in stock.
    Stock(CheckoutError),
}

impl fmt::Display for PlaceOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pricing(_) => f.write_str("cannot price order"),
            Self::Stock(_) => f.write_str("order is not in stock"),
        }
    }
}

impl Error for PlaceOrderError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Pricing(error) => Some(error),
            Self::Stock(error) => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;

    use crate::discount::BulkDiscount;

    const ISBN_A: &str = "978-0-306-40615-7";
    const ISBN_B: &str = "978-3-16-148410-0";
    const ISBN_UNLISTED: &str = "979-10-90636-07-1";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn cart_with(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    /// Returns a store with A at 1000 cents and B at 500 cents, with the
    /// given stock of each, and 10% off orders of 5 or more copies.
    fn test_store(stock_a: u32, stock_b: u32) -> Bookstore {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Ada Smith", 1000).unwrap();
        catalog.add(isbn(ISBN_B), "B", "Bo Jones", 500).unwrap();

        let mut inventory = Inventory::new();
        inventory.restock(isbn(ISBN_A), stock_a).unwrap();
        inventory.restock(isbn(ISBN_B), stock_b).unwrap();
        // The unlisted ISBN is stocked so that only pricing can fail for it.
        inventory.restock(isbn(ISBN_UNLISTED), 100).unwrap();

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(5, 10).unwrap());

        Bookstore::new(catalog, inventory, calculator)
    }

    #[test]
    fn bookstore_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Bookstore>();
    }

    #[test]
    fn place_order_returns_total_and_removes_stock() {
        let store = test_store(10, 10);
        let cart = cart_with(&[(ISBN_A, 2), (ISBN_B, 1)]);
        assert_eq!(store.place_order(&cart), Ok(2500));
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 8);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 9);
    }

    #[test]
    fn place_order_applies_discounts() {
        let store = test_store(10, 10);
        let cart = cart_with(&[(ISBN_A, 3), (ISBN_B, 2)]);
        // Subtotal 4000, minus 10% for 5 copies.
        assert_eq!(store.place_order(&cart), Ok(3600));
    }

    #[test]
    fn place_order_reports_pricing_error_and_keeps_stock() {
        let store = test_store(10, 10);
        let cart = cart_with(&[(ISBN_A, 1), (ISBN_UNLISTED, 1)]);
        assert_eq!(
            store.place_order(&cart),
            Err(PlaceOrderError::Pricing(SubtotalError::UnknownIsbn(isbn(
                ISBN_UNLISTED
            ))))
        );
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 10);
        assert_eq!(store.stock_of(&isbn(ISBN_UNLISTED)), 100);
    }

    #[test]
    fn place_order_reports_stock_error_and_keeps_stock() {
        let store = test_store(10, 1);
        let cart = cart_with(&[(ISBN_A, 2), (ISBN_B, 3)]);
        assert_eq!(
            store.place_order(&cart),
            Err(PlaceOrderError::Stock(CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_B),
                requested: 3,
                available: 1,
            }))
        );
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 10);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 1);
    }

    #[test]
    fn pricing_error_is_reported_before_stock_error() {
        let store = test_store(0, 0);
        let cart = cart_with(&[(ISBN_A, 1), (ISBN_UNLISTED, 1)]);
        assert!(matches!(
            store.place_order(&cart),
            Err(PlaceOrderError::Pricing(_))
        ));
    }

    #[test]
    fn stock_of_unknown_isbn_is_zero() {
        let store = test_store(1, 1);
        assert_eq!(store.stock_of(&isbn("978-1-4028-9462-6")), 0);
    }

    #[test]
    fn concurrent_orders_never_oversell() {
        const STOCK: u32 = 50;
        const THREADS: u32 = 16;
        const ORDERS_PER_THREAD: u32 = 10;

        let store = Arc::new(test_store(STOCK, 0));
        let successes = Arc::new(AtomicU32::new(0));
        let cart = Arc::new(cart_with(&[(ISBN_A, 1)]));

        let handlers: Vec<_> = (0..THREADS)
            .map(|_| {
                let store = Arc::clone(&store);
                let successes = Arc::clone(&successes);
                let cart = Arc::clone(&cart);
                thread::spawn(move || {
                    for _ in 0..ORDERS_PER_THREAD {
                        match store.place_order(&cart) {
                            Ok(total) => {
                                assert_eq!(total, 1000);
                                successes.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(PlaceOrderError::Stock(_)) => {}
                            Err(error) => panic!("unexpected error: {error}"),
                        }
                    }
                })
            })
            .collect();

        // Read stock concurrently, as the admin dashboard would. Stock only
        // ever decreases while orders are being placed.
        let dashboard = {
            let store = Arc::clone(&store);
            thread::spawn(move || {
                let mut last = STOCK;
                for _ in 0..1000 {
                    let current = store.stock_of(&isbn(ISBN_A));
                    assert!(current <= last, "stock rose from {last} to {current}");
                    last = current;
                }
            })
        };

        for handler in handlers {
            handler.join().unwrap();
        }
        dashboard.join().unwrap();

        assert_eq!(successes.load(Ordering::Relaxed), STOCK);
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 0);
    }

    #[test]
    fn concurrent_multi_line_orders_are_atomic() {
        // Each cart needs one A and one B. A is plentiful, B is scarce, so
        // a non-atomic checkout would remove A for orders that fail on B.
        const STOCK_B: u32 = 20;
        let store = test_store(1000, STOCK_B);
        let cart = cart_with(&[(ISBN_A, 1), (ISBN_B, 1)]);
        let successes = AtomicU32::new(0);

        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..10 {
                        if store.place_order(&cart).is_ok() {
                            successes.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });

        assert_eq!(successes.load(Ordering::Relaxed), STOCK_B);
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 1000 - STOCK_B);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 0);
    }

    #[test]
    fn errors_expose_cause_as_source() {
        let error = PlaceOrderError::Stock(CheckoutError::InsufficientStock {
            isbn: isbn(ISBN_A),
            requested: 2,
            available: 1,
        });
        assert_eq!(error.to_string(), "order is not in stock");
        assert_eq!(
            error.source().unwrap().to_string(),
            "not enough stock of ISBN 9780306406157: requested 2, available 1"
        );

        let error = PlaceOrderError::Pricing(SubtotalError::Overflow);
        assert_eq!(error.to_string(), "cannot price order");
        assert_eq!(
            error.source().unwrap().to_string(),
            "cart subtotal overflows u64 cents"
        );
    }
}
