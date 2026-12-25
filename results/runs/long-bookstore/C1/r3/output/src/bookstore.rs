//! A thread-safe store combining a catalog, stock and pricing.

use std::error::Error;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::{
    Cart, Catalog, InsufficientStockError, Inventory, Isbn, PriceCalculator, SubtotalError,
};

/// A bookstore that prices and fulfils orders.
///
/// `Bookstore` is `Send + Sync`, and all its methods take `&self`, so one
/// instance can be shared (for example in an `Arc`) by request handlers on
/// many threads. Orders are placed atomically: concurrent orders never
/// oversell stock, and readers of [`stock_of`](Self::stock_of) never see a
/// partially applied order.
///
/// The catalog and discounts are fixed when the store is created; only stock
/// changes.
///
/// # Examples
///
/// ```
/// use bookshop::{Bookstore, Cart, Catalog, Inventory, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// let mut catalog = Catalog::new();
/// catalog.add(isbn.clone(), "A Title", "An Author", 1500).unwrap();
/// let mut inventory = Inventory::new();
/// inventory.restock(isbn.clone(), 10).unwrap();
///
/// let store = Bookstore::new(catalog, inventory, PriceCalculator::new());
///
/// let mut cart = Cart::new();
/// cart.add(isbn.clone(), 2).unwrap();
/// assert_eq!(store.place_order(&cart), Ok(3000));
/// assert_eq!(store.stock_of(&isbn), 8);
/// ```
#[derive(Debug)]
pub struct Bookstore {
    catalog: Catalog,
    calculator: PriceCalculator,
    inventory: Mutex<Inventory>,
}

impl Bookstore {
    /// Creates a store from its catalog, initial stock and pricing rules.
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Self {
            catalog,
            calculator,
            inventory: Mutex::new(inventory),
        }
    }

    /// Prices `cart`, then removes its copies from stock, all or nothing.
    ///
    /// Returns the order total in cents after the best applicable discount.
    /// The cart itself is not modified.
    ///
    /// # Errors
    ///
    /// * [`PlaceOrderError::Pricing`] if the cart cannot be priced (for
    ///   example, it holds an ISBN that is not in the catalog).
    /// * [`PlaceOrderError::OutOfStock`] if an ISBN does not have enough
    ///   copies in stock.
    ///
    /// In either case stock is left unchanged.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, PlaceOrderError> {
        // The catalog and calculator never change, so pricing can happen
        // outside the lock. Doing it first also means that user-written
        // discount code never runs while the lock is held.
        let total = self
            .calculator
            .total_cents(cart, &self.catalog)
            .map_err(PlaceOrderError::Pricing)?;
        self.lock_inventory()
            .checkout(cart)
            .map_err(PlaceOrderError::OutOfStock)?;
        Ok(total)
    }

    /// Returns the number of copies of `isbn` in stock, or 0 if there are
    /// none.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.lock_inventory().stock_of(isbn)
    }

    fn lock_inventory(&self) -> MutexGuard<'_, Inventory> {
        // The lock is only held across `Inventory` methods, which validate
        // before mutating and do not panic partway through an update, so the
        // inventory is consistent even if a holder panicked.
        self.inventory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The reason [`Bookstore::place_order`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlaceOrderError {
    /// The cart could not be priced.
    Pricing(SubtotalError),
    /// An ISBN in the cart did not have enough stock.
    OutOfStock(InsufficientStockError),
}

impl fmt::Display for PlaceOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pricing(err) => write!(f, "cannot price order: {err}"),
            Self::OutOfStock(err) => write!(f, "cannot fulfil order: {err}"),
        }
    }
}

impl Error for PlaceOrderError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Pricing(err) => Some(err),
            Self::OutOfStock(err) => Some(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BulkDiscount;
    use std::sync::Arc;
    use std::thread;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9783161484100";
    const ISBN_C: &str = "9781861972712";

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

    /// A (1000 cents, 10 in stock) and B (500 cents, 3 in stock) are in the
    /// catalog; C is in stock but not in the catalog. Carts of 4 or more
    /// copies get 10% off.
    fn store() -> Bookstore {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Alice", 1000).unwrap();
        catalog.add(isbn(ISBN_B), "B", "Bob", 500).unwrap();
        let mut inventory = Inventory::new();
        inventory.restock(isbn(ISBN_A), 10).unwrap();
        inventory.restock(isbn(ISBN_B), 3).unwrap();
        inventory.restock(isbn(ISBN_C), 5).unwrap();
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(4, 10));
        Bookstore::new(catalog, inventory, calculator)
    }

    #[test]
    fn bookstore_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Bookstore>();
    }

    #[test]
    fn place_order_returns_discounted_total_and_removes_stock() {
        let store = store();
        assert_eq!(store.place_order(&cart(&[(ISBN_A, 1)])), Ok(1000));
        // 3000 + 500 = 3500, 4 copies, 10% off.
        assert_eq!(
            store.place_order(&cart(&[(ISBN_A, 3), (ISBN_B, 1)])),
            Ok(3150)
        );
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 6);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 2);
    }

    #[test]
    fn out_of_stock_reports_shortage_and_changes_nothing() {
        let store = store();
        let err = store
            .place_order(&cart(&[(ISBN_A, 2), (ISBN_B, 4)]))
            .unwrap_err();
        let PlaceOrderError::OutOfStock(shortage) = &err else {
            panic!("expected OutOfStock, got {err:?}");
        };
        assert_eq!(shortage.isbn(), &isbn(ISBN_B));
        assert_eq!(shortage.requested(), 4);
        assert_eq!(shortage.available(), 3);
        assert!(err.source().is_some());
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 10);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 3);
    }

    #[test]
    fn pricing_failure_changes_nothing() {
        let store = store();
        // C is in stock but has no price.
        let err = store
            .place_order(&cart(&[(ISBN_A, 1), (ISBN_C, 1)]))
            .unwrap_err();
        assert_eq!(
            err,
            PlaceOrderError::Pricing(SubtotalError::UnknownIsbn(isbn(ISBN_C)))
        );
        assert_eq!(
            err.to_string(),
            format!("cannot price order: ISBN {ISBN_C} is not in the catalog")
        );
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 10);
        assert_eq!(store.stock_of(&isbn(ISBN_C)), 5);
    }

    #[test]
    fn empty_cart_costs_nothing() {
        assert_eq!(store().place_order(&Cart::new()), Ok(0));
    }

    #[test]
    fn concurrent_orders_never_oversell() {
        const STOCK: u32 = 200;
        const THREADS: u32 = 8;
        const ATTEMPTS_PER_THREAD: u32 = 50;

        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Alice", 100).unwrap();
        catalog.add(isbn(ISBN_B), "B", "Bob", 1).unwrap();
        let mut inventory = Inventory::new();
        inventory.restock(isbn(ISBN_A), STOCK).unwrap();
        inventory.restock(isbn(ISBN_B), STOCK).unwrap();
        let store = Arc::new(Bookstore::new(catalog, inventory, PriceCalculator::new()));

        // Every order takes one A and one B, so readers must always see equal
        // stock for both.
        let order = cart(&[(ISBN_A, 1), (ISBN_B, 1)]);
        let (successes, revenue) = thread::scope(|scope| {
            let reader = scope.spawn(|| {
                for _ in 0..1000 {
                    let a = store.stock_of(&isbn(ISBN_A));
                    let b = store.stock_of(&isbn(ISBN_B));
                    assert!(a <= STOCK && b <= STOCK);
                    // B is read after A, so it can only be lower or equal.
                    assert!(b <= a, "saw A={a}, B={b}");
                }
            });
            let buyers: Vec<_> = (0..THREADS)
                .map(|_| {
                    scope.spawn(|| {
                        let mut successes = 0u32;
                        let mut revenue = 0u64;
                        for _ in 0..ATTEMPTS_PER_THREAD {
                            match store.place_order(&order) {
                                Ok(total) => {
                                    successes += 1;
                                    revenue += total;
                                }
                                Err(PlaceOrderError::OutOfStock(_)) => {}
                                Err(err) => panic!("unexpected error: {err}"),
                            }
                        }
                        (successes, revenue)
                    })
                })
                .collect();
            reader.join().unwrap();
            buyers
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .fold((0, 0), |(s, r), (bs, br)| (s + bs, r + br))
        });

        // 400 attempts against 200 copies: exactly 200 succeed.
        assert_eq!(successes, STOCK);
        assert_eq!(revenue, u64::from(STOCK) * 101);
        assert_eq!(store.stock_of(&isbn(ISBN_A)), 0);
        assert_eq!(store.stock_of(&isbn(ISBN_B)), 0);
    }
}
