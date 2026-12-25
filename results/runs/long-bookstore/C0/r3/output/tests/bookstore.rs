use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::thread;

use bookshop::{
    AuthorDiscount, Bookstore, Cart, Catalog, CheckoutError, Inventory, Isbn, PlaceOrderError,
    PriceCalculator, SubtotalError,
};

fn isbn(s: &str) -> Isbn {
    Isbn::parse(s).unwrap()
}

const ODYSSEY: &str = "9780140449136"; // Homer, 1299
const ILIAD: &str = "9780306406157"; // Homer, 999
const RUST: &str = "9781492052593"; // Jim Blandy, 4999
const UNKNOWN: &str = "9790000000001";

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(i, q) in items {
        cart.add(isbn(i), q).unwrap();
    }
    cart
}

fn store(stock: &[(&str, u32)]) -> Bookstore {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(ODYSSEY), "The Odyssey", "Homer", 1299)
        .unwrap();
    catalog.add(isbn(ILIAD), "The Iliad", "Homer", 999).unwrap();
    catalog
        .add(isbn(RUST), "Programming Rust", "Jim Blandy", 4999)
        .unwrap();
    let mut inventory = Inventory::new();
    for &(i, q) in stock {
        inventory.restock(isbn(i), q).unwrap();
    }
    let mut calculator = PriceCalculator::new();
    calculator.add_discount(AuthorDiscount::new("Homer", 10).unwrap());
    Bookstore::new(catalog, inventory, calculator)
}

#[test]
fn bookstore_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Bookstore>();
}

#[test]
fn place_order_returns_discounted_total_and_removes_stock() {
    let store = store(&[(ODYSSEY, 5), (RUST, 2)]);
    // Subtotal 2 * 1299 + 4999 = 7597; Homer discount 2 * 129 = 258.
    let total = store
        .place_order(&cart(&[(ODYSSEY, 2), (RUST, 1)]))
        .unwrap();
    assert_eq!(total, 7597 - 258);
    assert_eq!(store.stock_of(&isbn(ODYSSEY)), 3);
    assert_eq!(store.stock_of(&isbn(RUST)), 1);
    assert_eq!(store.stock_of(&isbn(ILIAD)), 0);
}

#[test]
fn out_of_stock_changes_nothing() {
    let store = store(&[(ODYSSEY, 5), (RUST, 1)]);
    let err = store
        .place_order(&cart(&[(ODYSSEY, 2), (RUST, 2)]))
        .unwrap_err();
    assert_eq!(
        err,
        PlaceOrderError::Checkout(CheckoutError::InsufficientStock {
            isbn: isbn(RUST),
            requested: 2,
            available: 1,
        })
    );
    assert!(std::error::Error::source(&err).is_some());
    assert_eq!(store.stock_of(&isbn(ODYSSEY)), 5);
    assert_eq!(store.stock_of(&isbn(RUST)), 1);
}

#[test]
fn unpriceable_cart_changes_nothing_even_if_stocked() {
    // The unknown ISBN is in stock but not in the catalog.
    let store = store(&[(ODYSSEY, 5), (UNKNOWN, 5)]);
    let err = store
        .place_order(&cart(&[(ODYSSEY, 1), (UNKNOWN, 1)]))
        .unwrap_err();
    assert_eq!(
        err,
        PlaceOrderError::Pricing(SubtotalError::UnknownIsbn(isbn(UNKNOWN)))
    );
    assert!(err.to_string().contains(UNKNOWN));
    assert_eq!(store.stock_of(&isbn(ODYSSEY)), 5);
    assert_eq!(store.stock_of(&isbn(UNKNOWN)), 5);
}

#[test]
fn empty_cart_is_rejected() {
    let store = store(&[]);
    assert_eq!(
        store.place_order(&Cart::new()),
        Err(PlaceOrderError::Checkout(CheckoutError::EmptyCart))
    );
}

#[test]
fn concurrent_orders_never_oversell() {
    const STOCK: u32 = 100;
    const THREADS: u32 = 16;
    const ATTEMPTS_PER_THREAD: u32 = 20; // 320 attempts for 100 copies

    let store = store(&[(RUST, STOCK)]);
    let succeeded = AtomicU32::new(0);
    let revenue = AtomicU64::new(0);
    let one_rust = cart(&[(RUST, 1)]);

    thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| {
                for _ in 0..ATTEMPTS_PER_THREAD {
                    match store.place_order(&one_rust) {
                        Ok(total) => {
                            succeeded.fetch_add(1, Ordering::Relaxed);
                            revenue.fetch_add(total, Ordering::Relaxed);
                        }
                        Err(PlaceOrderError::Checkout(CheckoutError::InsufficientStock {
                            requested: 1,
                            available: 0,
                            ..
                        })) => {}
                        Err(e) => panic!("unexpected error: {e}"),
                    }
                }
            });
        }
        // An "admin dashboard" reading stock while orders run: stock only
        // ever goes down and never below zero.
        s.spawn(|| {
            let mut last = STOCK;
            while last > 0 {
                let now = store.stock_of(&isbn(RUST));
                assert!(now <= last, "stock went up from {last} to {now}");
                last = now;
                thread::yield_now();
            }
        });
    });

    assert_eq!(succeeded.load(Ordering::Relaxed), STOCK);
    assert_eq!(revenue.load(Ordering::Relaxed), u64::from(STOCK) * 4999);
    assert_eq!(store.stock_of(&isbn(RUST)), 0);
}

#[test]
fn concurrent_multi_book_orders_are_all_or_nothing() {
    // Two kinds of order compete for ILIAD; ODYSSEY must only be removed
    // together with ILIAD, never on its own.
    let store = store(&[(ODYSSEY, 1000), (ILIAD, 50)]);
    let both = cart(&[(ODYSSEY, 1), (ILIAD, 1)]);
    let iliad_only = cart(&[(ILIAD, 1)]);
    let both_ok = AtomicU32::new(0);
    let iliad_ok = AtomicU32::new(0);

    thread::scope(|s| {
        for t in 0..8 {
            let (c, counter) = if t % 2 == 0 {
                (&both, &both_ok)
            } else {
                (&iliad_only, &iliad_ok)
            };
            let store = &store;
            s.spawn(move || {
                for _ in 0..20 {
                    if store.place_order(c).is_ok() {
                        counter.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });

    let both_ok = both_ok.load(Ordering::Relaxed);
    let iliad_ok = iliad_ok.load(Ordering::Relaxed);
    assert_eq!(both_ok + iliad_ok, 50);
    assert_eq!(store.stock_of(&isbn(ILIAD)), 0);
    assert_eq!(store.stock_of(&isbn(ODYSSEY)), 1000 - both_ok);
}
