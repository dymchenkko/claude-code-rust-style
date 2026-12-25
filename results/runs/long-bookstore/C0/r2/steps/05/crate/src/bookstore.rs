//! A thread-safe store combining catalog, inventory and pricing.

use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::cart::{Cart, CartError};
use crate::catalog::Catalog;
use crate::discount::PriceCalculator;
use crate::inventory::{Inventory, InventoryError};
use crate::isbn::Isbn;

/// Why an order could not be placed. In every case, stock is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OrderError {
    /// The cart could not be priced (e.g. an ISBN is not in the catalog).
    Pricing(CartError),
    /// The cart could not be checked out (e.g. not enough stock).
    Stock(InventoryError),
}

impl fmt::Display for OrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OrderError::Pricing(e) => write!(f, "could not price order: {e}"),
            OrderError::Stock(e) => write!(f, "could not fulfil order: {e}"),
        }
    }
}

impl std::error::Error for OrderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            OrderError::Pricing(e) => Some(e),
            OrderError::Stock(e) => Some(e),
        }
    }
}

impl From<CartError> for OrderError {
    fn from(e: CartError) -> Self {
        OrderError::Pricing(e)
    }
}

impl From<InventoryError> for OrderError {
    fn from(e: InventoryError) -> Self {
        OrderError::Stock(e)
    }
}

/// A bookstore that can be shared between threads (e.g. in an `Arc` or a
/// `static`) and used concurrently through `&self`.
///
/// The catalog and price calculator are read-only after construction. The
/// inventory is behind a mutex, so each order's stock check and removal
/// happen atomically with respect to other orders and stock reads.
pub struct Bookstore {
    catalog: Catalog,
    calculator: PriceCalculator,
    inventory: Mutex<Inventory>,
}

impl Bookstore {
    pub fn new(catalog: Catalog, inventory: Inventory, calculator: PriceCalculator) -> Self {
        Bookstore {
            catalog,
            calculator,
            inventory: Mutex::new(inventory),
        }
    }

    /// Prices the cart, then checks it out against the inventory, returning
    /// the total in cents after discounts.
    ///
    /// Pricing happens first, so a cart that can't be priced never touches
    /// stock. Checkout is all-or-nothing. On any error, stock is unchanged.
    pub fn place_order(&self, cart: &Cart) -> Result<u64, OrderError> {
        // Pricing only reads immutable state, so do it outside the lock.
        let total = self.calculator.total_cents(cart, &self.catalog)?;
        self.inventory().checkout(cart)?;
        Ok(total)
    }

    /// Copies of `isbn` currently in stock; 0 if never stocked.
    pub fn stock_of(&self, isbn: &Isbn) -> u32 {
        self.inventory().stock_of(isbn)
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    fn inventory(&self) -> MutexGuard<'_, Inventory> {
        // A panic while holding the lock can't leave the inventory half
        // updated: checkout validates everything before mutating, and the
        // mutation itself cannot panic. So recover from poisoning rather than
        // taking the whole store down.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discount::BulkDiscount;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;

    const A: &str = "9780306406157"; // 1000
    const B: &str = "9781861972712"; // 250
    const UNKNOWN: &str = "9783161484100";

    fn isbn(s: &str) -> Isbn {
        Isbn::parse(s).unwrap()
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(s, q) in items {
            cart.add(isbn(s), q).unwrap();
        }
        cart
    }

    fn store(stock_a: u32, stock_b: u32) -> Bookstore {
        let mut catalog = Catalog::new();
        catalog.add(isbn(A), "Book A", "Ann", 1000).unwrap();
        catalog.add(isbn(B), "Book B", "Bob", 250).unwrap();
        let mut inventory = Inventory::new();
        inventory.restock(isbn(A), stock_a).unwrap();
        inventory.restock(isbn(B), stock_b).unwrap();
        // Unknown-to-catalog ISBN is in stock, to show pricing is checked.
        inventory.restock(isbn(UNKNOWN), 10).unwrap();
        let mut calculator = PriceCalculator::new();
        calculator.add_discount(BulkDiscount::new(3, 10).unwrap());
        Bookstore::new(catalog, inventory, calculator)
    }

    #[test]
    fn bookstore_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Bookstore>();
    }

    #[test]
    fn place_order_returns_discounted_total_and_removes_stock() {
        let s = store(5, 5);
        // Subtotal 2*1000 + 1*250 = 2250; 3 copies -> 10% off = 225.
        assert_eq!(s.place_order(&cart(&[(A, 2), (B, 1)])), Ok(2025));
        assert_eq!(s.stock_of(&isbn(A)), 3);
        assert_eq!(s.stock_of(&isbn(B)), 4);
        // No discount below 3 copies.
        assert_eq!(s.place_order(&cart(&[(B, 2)])), Ok(500));
        assert_eq!(s.stock_of(&isbn(B)), 2);
    }

    #[test]
    fn unpriceable_cart_leaves_stock_unchanged() {
        let s = store(5, 5);
        assert_eq!(
            s.place_order(&cart(&[(A, 1), (UNKNOWN, 1)])),
            Err(OrderError::Pricing(CartError::UnknownIsbn(isbn(UNKNOWN))))
        );
        assert_eq!(s.stock_of(&isbn(A)), 5);
        assert_eq!(s.stock_of(&isbn(UNKNOWN)), 10);
    }

    #[test]
    fn out_of_stock_leaves_stock_unchanged() {
        let s = store(5, 1);
        assert_eq!(
            s.place_order(&cart(&[(A, 2), (B, 2)])),
            Err(OrderError::Stock(InventoryError::InsufficientStock {
                isbn: isbn(B),
                requested: 2,
                available: 1,
            }))
        );
        assert_eq!(s.stock_of(&isbn(A)), 5);
        assert_eq!(s.stock_of(&isbn(B)), 1);
    }

    #[test]
    fn error_has_source() {
        use std::error::Error;
        let e = OrderError::Pricing(CartError::UnknownIsbn(isbn(A)));
        assert!(e.source().is_some());
        assert!(e.to_string().contains(A));
    }

    #[test]
    fn concurrent_orders_never_oversell() {
        const STOCK: u32 = 100;
        const THREADS: u32 = 16;
        const ORDERS_PER_THREAD: u32 = 20;

        let s = Arc::new(store(STOCK, STOCK));
        let succeeded = Arc::new(AtomicU32::new(0));
        let order = cart(&[(A, 1), (B, 1)]);

        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                let s = Arc::clone(&s);
                let succeeded = Arc::clone(&succeeded);
                let order = order.clone();
                thread::spawn(move || {
                    for _ in 0..ORDERS_PER_THREAD {
                        match s.place_order(&order) {
                            Ok(total) => {
                                assert_eq!(total, 1250);
                                succeeded.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(OrderError::Stock(_)) => {}
                            Err(e) => panic!("unexpected error: {e}"),
                        }
                    }
                })
            })
            .collect();

        // Dashboard reading stock concurrently: it only ever goes down.
        let reader = {
            let s = Arc::clone(&s);
            thread::spawn(move || {
                let mut last = STOCK;
                for _ in 0..1000 {
                    let a = s.stock_of(&isbn(A));
                    assert!(a <= last, "stock went up");
                    last = a;
                }
            })
        };

        for w in workers {
            w.join().unwrap();
        }
        reader.join().unwrap();

        // 320 attempts against 100 copies: exactly 100 succeed.
        assert_eq!(succeeded.load(Ordering::Relaxed), STOCK);
        assert_eq!(s.stock_of(&isbn(A)), 0);
        assert_eq!(s.stock_of(&isbn(B)), 0);
    }
}
