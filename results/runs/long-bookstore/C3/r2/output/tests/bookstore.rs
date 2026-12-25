//! Tests for the bookstore, including concurrent use.

use std::error::Error;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;

use bookshop::{
    AuthorDiscount, Bookstore, BulkDiscount, Cart, Catalog, Inventory, Isbn, PriceCalculator,
};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

const A: &str = "9780306406157";
const B: &str = "9781861972712";
const UNLISTED: &str = "9780140449136";

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(text, quantity) in items {
        cart.add(isbn(text), quantity);
    }
    cart
}

/// A store selling A (10.00, by Ann) and B (5.00, by Bob), with stock
/// for A, B and an ISBN missing from the catalog.
fn store(stock_a: u32, stock_b: u32) -> Bookstore {
    let mut catalog = Catalog::new();
    catalog.add(isbn(A), "Signals", "Ann", 1_000).unwrap();
    catalog.add(isbn(B), "Noise", "Bob", 500).unwrap();
    let mut inventory = Inventory::new();
    inventory.restock(isbn(A), stock_a);
    inventory.restock(isbn(B), stock_b);
    inventory.restock(isbn(UNLISTED), 10);
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(AuthorDiscount::new("Ann", 10));
    calculator.add_discount(BulkDiscount::new(5, 20));
    Bookstore::new(catalog, inventory, calculator)
}

#[test]
fn bookstore_is_a_shareable_handle() {
    fn assert_traits<T: Send + Sync + Clone + 'static>() {}
    assert_traits::<Bookstore>();
}

#[test]
fn successful_order_returns_discounted_total_and_takes_stock() {
    let store = store(10, 10);
    // Subtotal 2 * 1_000 + 500 = 2_500; Ann's 10% (200) is the only discount.
    assert_eq!(store.place_order(&cart(&[(A, 2), (B, 1)])).unwrap(), 2_300);
    assert_eq!(store.stock_of(&isbn(A)), 8);
    assert_eq!(store.stock_of(&isbn(B)), 9);
}

#[test]
fn best_discount_applies() {
    let store = store(10, 10);
    // Subtotal 5_000 with 6 copies: bulk 20% (1_000) beats Ann's 10% (400).
    assert_eq!(store.place_order(&cart(&[(A, 4), (B, 2)])).unwrap(), 4_000);
}

#[test]
fn unpriceable_cart_changes_nothing() {
    let store = store(10, 10);
    let err = store
        .place_order(&cart(&[(A, 1), (UNLISTED, 1)]))
        .unwrap_err();
    assert!(err.is_pricing() && !err.is_stock());
    assert_eq!(err.pricing_error().unwrap().missing(), [isbn(UNLISTED)]);
    assert!(err.source().is_some());
    assert_eq!(store.stock_of(&isbn(A)), 10);
    assert_eq!(store.stock_of(&isbn(UNLISTED)), 10);
}

#[test]
fn out_of_stock_cart_changes_nothing() {
    let store = store(10, 1);
    let err = store.place_order(&cart(&[(A, 3), (B, 2)])).unwrap_err();
    assert!(err.is_stock() && !err.is_pricing());
    let shortage = err.stock_error().unwrap().shortages()[0];
    assert_eq!(shortage.isbn(), &isbn(B));
    assert_eq!((shortage.requested(), shortage.available()), (2, 1));
    assert!(err.to_string().contains("requested 2, available 1"));
    assert_eq!(store.stock_of(&isbn(A)), 10);
    assert_eq!(store.stock_of(&isbn(B)), 1);
}

#[test]
fn pricing_is_checked_before_stock() {
    let store = store(0, 0);
    let err = store
        .place_order(&cart(&[(A, 1), (UNLISTED, 100)]))
        .unwrap_err();
    assert!(err.is_pricing());
}

#[test]
fn clones_share_state() {
    let store = store(5, 0);
    let other = store.clone();
    other.place_order(&cart(&[(A, 2)])).unwrap();
    assert_eq!(store.stock_of(&isbn(A)), 3);
    assert_eq!(store.catalog().get(&isbn(A)).unwrap().title(), "Signals");
}

#[test]
fn concurrent_orders_never_oversell() {
    const STOCK: u32 = 100;
    const THREADS: u32 = 16;
    const ORDERS_PER_THREAD: u32 = 20;

    let store = store(STOCK, 0);
    let sold = AtomicU32::new(0);
    let done = AtomicBool::new(false);

    thread::scope(|s| {
        // Dashboard: reads stock while orders run; it must never go up.
        let reader = s.spawn(|| {
            let mut last = STOCK;
            while !done.load(Ordering::Relaxed) {
                let now = store.stock_of(&isbn(A));
                assert!(now <= last, "stock rose from {last} to {now}");
                last = now;
            }
        });

        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                s.spawn(|| {
                    let cart = cart(&[(A, 1)]);
                    for _ in 0..ORDERS_PER_THREAD {
                        match store.place_order(&cart) {
                            Ok(total) => {
                                assert_eq!(total, 900);
                                sold.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(e) => assert!(e.is_stock(), "{e}"),
                        }
                    }
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        done.store(true, Ordering::Relaxed);
        reader.join().unwrap();
    });

    assert_eq!(sold.load(Ordering::Relaxed), STOCK);
    assert_eq!(store.stock_of(&isbn(A)), 0);
}

#[test]
fn concurrent_multi_book_orders_are_all_or_nothing() {
    // Every order needs one A and one B; B runs out first. If an order ever
    // took A without B, A would end below STOCK_A - STOCK_B.
    const STOCK_A: u32 = 60;
    const STOCK_B: u32 = 25;

    let store = store(STOCK_A, STOCK_B);
    thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                let cart = cart(&[(A, 1), (B, 1)]);
                for _ in 0..20 {
                    let _ = store.place_order(&cart);
                }
            });
        }
    });

    assert_eq!(store.stock_of(&isbn(B)), 0);
    assert_eq!(store.stock_of(&isbn(A)), STOCK_A - STOCK_B);
}
