//! The [`Bookstore`]: catalog, inventory and pricing behind one thread-safe
//! handle.

use std::error::Error;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::cart::{Cart, SubtotalError};
use crate::catalog::Catalog;
use crate::inventory::{CheckoutError, Inventory};
use crate::isbn::Isbn;
use crate::pricing::PriceCalculator;

/// A bookstore that prices and fulfils orders.
///
/// `Bookstore` is `Send + Sync`, and every method takes `&self`, so a single
/// instance can be shared between threads (for example in an
/// [`Arc`](std::sync::Arc) or a `static`) and used concurrently. Orders are
/// serialized on the inventory, so two concurrent orders can never both take
/// the last copy of a book. The catalog and discounts are fixed at
/// construction.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use std::thread;
///
/// use bookshop::{Bookstore, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "Signals", "A. Writer", 1000)?;
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 10)?;
///
/// let store = Arc::new(Bookstore::new(catalog, inventory, PriceCalculator::new()));
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2)?;
/// let handle = {
///     let store = Arc::clone(&store);
///     thread::spawn(move || store.place_order(&cart))
/// };
/// assert_eq!(handle.join().unwrap()?, 2000);
/// assert_eq!(store.stock_of(&isbn), 8);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct Bookstore {
    catalog: Catalog,
    inventory: Mutex<Inventory>,
    calculator: PriceCalculator,
}

impl Bookstore {
    /// Creates a bookstore from its catalog, starting stock and discounts.
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self {
            catalog,
            inventory: Mutex::new(inventory),
            calculator,
        }
    }

    /// Returns the store's catalog.
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Prices `cart`, removes its copies from stock, and returns the total in
    /// cents after the best discount (see [`PriceCalculator::total_cents`]).
    ///
    /// The order is all-or-nothing: on error, stock is unchanged. The cart
    /// itself is never modified.
    ///
    /// # Errors
    ///
    /// * [`OrderError::Pricing`] if the cart cannot be priced, for example
    ///   because it holds an ISBN that is not in the catalog. Stock is not
    ///   checked in that case.
    /// * [`OrderError::Checkout`] if some ISBN does not have enough stock.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, OrderError> {
        // The catalog and calculator are immutable, so pricing needs no lock.
        let total = self
            .calculator
            .total_cents(cart, &self.catalog)
            .map_err(OrderError::Pricing)?;
        self.lock_inventory()
            .checkout(cart)
            .map_err(OrderError::Checkout)?;
        Ok(total)
    }

    /// Returns the number of copies of `isbn` currently in stock, or 0 if
    /// there are none.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.lock_inventory().stock_of(isbn)
    }

    fn lock_inventory(&self) -> MutexGuard<'_, Inventory> {
        // The lock is only poisoned if a thread panicked while holding it.
        // `Inventory::checkout` validates every line before mutating and
        // cannot panic part-way through its mutations, and `stock_of` does
        // not mutate, so the inventory is consistent even after a panic.
        // Recovering keeps one panicking request from taking down every
        // later one.
        self.inventory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The reason [`Bookstore::place_order`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OrderError {
    /// The cart could not be priced.
    Pricing(SubtotalError),
    /// The cart could not be fulfilled from stock.
    Checkout(CheckoutError),
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pricing(_) => write!(f, "could not price order"),
            Self::Checkout(_) => write!(f, "could not fulfil order"),
        }
    }
}

impl Error for OrderError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Pricing(error) => Some(error),
            Self::Checkout(error) => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use super::*;
    use crate::discount::{AuthorDiscount, BulkDiscount};

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9781566199094";
    const ISBN_C: &str = "9780000000040";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    fn cart(lines: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in lines {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    /// Catalog: ISBN_A (1000, A. Writer) and ISBN_B (2000, B. Writer).
    /// ISBN_C is stocked but not in the catalog.
    /// Stock: ISBN_A 10, ISBN_B 3, ISBN_C 5.
    /// Discounts: 10% off A. Writer, 20% off orders of 5 or more copies.
    fn store() -> Bookstore {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "One", "A. Writer", 1000).unwrap();
        catalog.add(isbn(ISBN_B), "Two", "B. Writer", 2000).unwrap();

        let mut inventory = Inventory::new();
        inventory.restock(isbn(ISBN_A), 10).unwrap();
        inventory.restock(isbn(ISBN_B), 3).unwrap();
        inventory.restock(isbn(ISBN_C), 5).unwrap();

        let mut calculator = PriceCalculator::new();
        calculator.add_discount(AuthorDiscount::new("A. Writer", 10));
        calculator.add_discount(BulkDiscount::new(5, 20));

        Bookstore::new(catalog, inventory, calculator)
    }

    #[test]
    fn bookstore_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Bookstore>();
    }

    #[test]
    fn stock_of_reports_initial_stock() {
        let store = store();
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 10);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 3);
        assert_eq!(
            Bookstore::new(Catalog::new(), Inventory::new(), PriceCalculator::new())
                .stock_of(&isbn(ISBN_A)),
            0
        );
    }

    #[test]
    fn catalog_is_readable() {
        let store = store();
        assert_eq!(store.catalog().get(&isbn(ISBN_A)).unwrap().title(), "One");
    }

    #[test]
    fn place_order_returns_discounted_total_and_removes_stock() {
        let store = store();
        // Subtotal 2 * 1000 + 1 * 2000 = 4000. Author discount: 10% of 2000 =
        // 200. Bulk discount does not apply (3 copies).
        assert_eq!(
            store.place_order(&cart(&[(ISBN_A, 2), (ISBN_B, 1)])),
            Ok(3800)
        );
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 8);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 2);
    }

    #[test]
    fn place_order_applies_largest_discount_only() {
        let store = store();
        // Subtotal 5000. Author: 500. Bulk (5 copies): 1000.
        assert_eq!(store.place_order(&cart(&[(ISBN_A, 5)])), Ok(4000));
    }

    #[test]
    fn place_order_of_empty_cart_is_free() {
        let store = store();
        assert_eq!(store.place_order(&Cart::new()), Ok(0));
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 10);
    }

    #[test]
    fn unpriceable_cart_changes_nothing() {
        let store = store();
        // ISBN_C is in stock but not in the catalog.
        let result = store.place_order(&cart(&[(ISBN_A, 1), (ISBN_C, 1)]));
        assert_eq!(
            result,
            Err(OrderError::Pricing(SubtotalError::UnknownIsbn(isbn(
                ISBN_C
            ))))
        );
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 10);
        assert_eq!(store.stock_of(&isbn(ISBN_C)), 5);
    }

    #[test]
    fn out_of_stock_cart_changes_nothing() {
        let store = store();
        let result = store.place_order(&cart(&[(ISBN_A, 2), (ISBN_B, 4)]));
        assert_eq!(
            result,
            Err(OrderError::Checkout(CheckoutError::InsufficientStock {
                isbn: isbn(ISBN_B),
                requested: 4,
                available: 3,
            }))
        );
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 10);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 3);
    }

    #[test]
    fn repeated_orders_drain_stock_then_fail() {
        let store = store();
        let order = cart(&[(ISBN_B, 2)]);
        assert_eq!(store.place_order(&order), Ok(4000));
        assert!(matches!(
            store.place_order(&order),
            Err(OrderError::Checkout(CheckoutError::InsufficientStock {
                requested: 2,
                available: 1,
                ..
            }))
        ));
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 1);
    }

    #[test]
    fn concurrent_orders_never_oversell() {
        const THREADS: usize = 16;
        const ORDERS_PER_THREAD: usize = 50;

        let store = store();
        let order = cart(&[(ISBN_A, 1)]);
        let initial = store.stock_of(&isbn(ISBN_A));

        let successes: usize = thread::scope(|scope| {
            let handles: Vec<_> = (0..THREADS)
                .map(|_| {
                    scope.spawn(|| {
                        (0..ORDERS_PER_THREAD)
                            .filter(|_| match store.place_order(&order) {
                                Ok(total) => {
                                    assert_eq!(total, 900);
                                    true
                                }
                                Err(OrderError::Checkout(_)) => false,
                                Err(error) => panic!("unexpected error: {error:?}"),
                            })
                            .count()
                    })
                })
                .collect();
            // Read stock concurrently, as the admin dashboard would.
            scope.spawn(|| {
                for _ in 0..1000 {
                    assert!(store.stock_of(&isbn(ISBN_A)) <= initial);
                }
            });
            handles.into_iter().map(|h| h.join().unwrap()).sum()
        });

        assert_eq!(successes, initial as usize);
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 0);
    }

    #[test]
    fn concurrent_multi_line_orders_are_atomic() {
        // Each order takes one ISBN_A and one ISBN_B. ISBN_B (3 in stock) runs
        // out first; no order may take ISBN_A without also taking ISBN_B.
        let store = Arc::new(store());
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let store = Arc::clone(&store);
                thread::spawn(move || {
                    let order = cart(&[(ISBN_A, 1), (ISBN_B, 1)]);
                    (0..10)
                        .filter(|_| store.place_order(&order).is_ok())
                        .count()
                })
            })
            .collect();
        let successes: usize = handles.into_iter().map(|h| h.join().unwrap()).sum();

        assert_eq!(successes, 3);
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 7);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 0);
    }

    #[test]
    fn survives_panic_in_another_thread() {
        let store = store();
        // Poison the lock by panicking while holding it.
        let result = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _guard = store.lock_inventory();
                    panic!("request handler bug");
                })
                .join()
        });
        assert!(result.is_err());
        assert!(store.inventory.is_poisoned());

        assert_eq!(store.place_order(&cart(&[(ISBN_A, 1)])), Ok(900));
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 9);
    }

    #[test]
    fn error_messages_and_sources() {
        let pricing = OrderError::Pricing(SubtotalError::Overflow);
        assert_eq!(pricing.to_string(), "could not price order");
        assert_eq!(
            pricing.source().unwrap().to_string(),
            SubtotalError::Overflow.to_string()
        );

        let checkout = OrderError::Checkout(CheckoutError::InsufficientStock {
            isbn: isbn(ISBN_A),
            requested: 2,
            available: 1,
        });
        assert_eq!(checkout.to_string(), "could not fulfil order");
        assert_eq!(
            checkout.source().unwrap().to_string(),
            "not enough stock of ISBN 9780306406157: requested 2, available 1"
        );
    }
}
