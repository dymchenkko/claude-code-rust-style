//! Tests for the bookstore, including concurrent use.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::thread;

use bookshop::{
    AuthorDiscount, Bookstore, Cart, Catalog, Discount, Inventory, Isbn, PriceCalculator,
};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const A: &str = "9780306406157";
const B: &str = "9780262033848";

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(text, quantity) in items {
        cart.add(isbn(text), quantity).unwrap();
    }
    cart
}

/// A at 1000 by Ann, B at 500 by Bob; `stock` copies of each; 10% off Ann.
fn store(stock: u32) -> Bookstore {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Alpha", "Ann", 1_000).unwrap();
    catalog.add(isbn(B), "Beta", "Bob", 500).unwrap();
    let mut inventory = Inventory::new();
    inventory.restock(isbn(A), stock).unwrap();
    inventory.restock(isbn(B), stock).unwrap();
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(AuthorDiscount::new("Ann", 10));
    Bookstore::new(catalog, inventory, calculator)
}

#[test]
fn place_order_returns_discounted_total_and_removes_stock() {
    let store = store(10);
    // 2*1000 + 3*500 = 3500, minus 10% of Ann's 2000 = 200.
    let total = store.place_order(&cart(&[(A, 2), (B, 3)])).unwrap();
    assert_eq!(total, 3_300);
    assert_eq!(store.stock_of(&isbn(A)), 8);
    assert_eq!(store.stock_of(&isbn(B)), 7);
}

#[test]
fn total_cents_quotes_without_ordering() {
    let store = store(10);
    let cart = cart(&[(A, 2), (B, 3)]);
    assert_eq!(store.total_cents(&cart).unwrap(), 3_300);
    assert_eq!(store.stock_of(&isbn(A)), 10);
    assert_eq!(store.place_order(&cart).unwrap(), 3_300);
}

#[test]
fn out_of_stock_order_changes_nothing() {
    let store = store(2);
    let err = store.place_order(&cart(&[(A, 1), (B, 5)])).unwrap_err();

    assert!(err.is_stock());
    assert!(!err.is_pricing());
    let shortage = err.stock_error().unwrap();
    assert_eq!(shortage.isbn(), &isbn(B));
    assert_eq!(shortage.requested(), 5);
    assert_eq!(shortage.available(), 2);
    assert!(err.to_string().contains(B));

    assert_eq!(store.stock_of(&isbn(A)), 2);
    assert_eq!(store.stock_of(&isbn(B)), 2);
}

#[test]
fn unpriceable_order_changes_nothing() {
    let unknown = isbn("9780131103627");
    let store = store(5);
    store.restock(unknown, 5).unwrap(); // in stock but not in the catalog

    let mut cart = cart(&[(A, 1)]);
    cart.add(unknown, 1).unwrap();
    let err = store.place_order(&cart).unwrap_err();

    assert!(err.is_pricing());
    assert_eq!(err.pricing_error().unwrap().missing_isbn(), Some(&unknown));
    assert!(err.stock_error().is_none());
    assert_eq!(store.stock_of(&isbn(A)), 5);
    assert_eq!(store.stock_of(&unknown), 5);
}

#[test]
fn error_source_is_the_underlying_error() {
    use std::error::Error;
    let err = store(0).place_order(&cart(&[(A, 1)])).unwrap_err();
    let source = err.source().unwrap();
    assert!(source.to_string().contains("not enough stock"));
}

#[test]
fn restock_and_catalog_are_available() {
    let store = store(0);
    store.restock(isbn(A), 3).unwrap();
    assert_eq!(store.stock_of(&isbn(A)), 3);
    assert_eq!(store.catalog().get(&isbn(A)).unwrap().title(), "Alpha");
    assert_eq!(store.stock_of(&isbn("9780131103627")), 0);
}

#[test]
fn clones_share_the_same_stock() {
    let store = store(5);
    let handle = store.clone();
    handle.place_order(&cart(&[(A, 2)])).unwrap();
    assert_eq!(store.stock_of(&isbn(A)), 3);
}

#[test]
fn bookstore_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Bookstore>();
}

#[test]
fn concurrent_orders_never_oversell() {
    const STOCK: u32 = 100;
    const THREADS: u32 = 16;
    const ORDERS_PER_THREAD: u32 = 20; // 320 attempts for 100 copies

    let store = store(STOCK);
    let succeeded = AtomicU32::new(0);
    let revenue = AtomicU64::new(0);

    thread::scope(|s| {
        for _ in 0..THREADS {
            let store = store.clone();
            let (succeeded, revenue) = (&succeeded, &revenue);
            s.spawn(move || {
                let cart = cart(&[(A, 1), (B, 1)]);
                for _ in 0..ORDERS_PER_THREAD {
                    match store.place_order(&cart) {
                        Ok(total) => {
                            succeeded.fetch_add(1, Ordering::Relaxed);
                            revenue.fetch_add(total, Ordering::Relaxed);
                        }
                        Err(e) => assert!(e.is_stock(), "unexpected error: {e}"),
                    }
                }
            });
        }
        // Dashboard reading concurrently: with no restocking, stock must
        // only ever go down.
        s.spawn(|| {
            let mut last = STOCK;
            for _ in 0..1_000 {
                let a = store.stock_of(&isbn(A));
                assert!(a <= last, "stock went up from {last} to {a}");
                last = a;
            }
        });
    });

    assert_eq!(succeeded.load(Ordering::Relaxed), STOCK);
    assert_eq!(store.stock_of(&isbn(A)), 0);
    assert_eq!(store.stock_of(&isbn(B)), 0);
    // Each order: 1000 + 500 - 100 = 1400.
    assert_eq!(revenue.load(Ordering::Relaxed), u64::from(STOCK) * 1_400);
}

#[test]
fn concurrent_restock_and_orders_balance() {
    let store = store(0);
    thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                for _ in 0..50 {
                    store.restock(isbn(A), 2).unwrap();
                }
            });
        }
    });
    assert_eq!(store.stock_of(&isbn(A)), 400);

    thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..25 {
                    store.place_order(&cart(&[(A, 2)])).unwrap();
                }
            });
        }
    });
    assert_eq!(store.stock_of(&isbn(A)), 0);
}

/// A discount that panics, to check pricing failures cannot poison stock.
struct Exploding;

impl Discount for Exploding {
    fn amount_cents(&self, _cart: &Cart, _catalog: &Catalog) -> u64 {
        panic!("discount bug");
    }
}

#[test]
fn panicking_discount_does_not_poison_stock() {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Alpha", "Ann", 1_000).unwrap();
    let mut inventory = Inventory::new();
    inventory.restock(isbn(A), 3).unwrap();
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(Exploding);
    let store = Bookstore::new(catalog, inventory, calculator);

    let result = thread::scope(|s| s.spawn(|| store.place_order(&cart(&[(A, 1)]))).join());
    assert!(result.is_err(), "the discount should have panicked");

    // Stock is untouched and still readable from other threads.
    assert_eq!(store.stock_of(&isbn(A)), 3);
}
