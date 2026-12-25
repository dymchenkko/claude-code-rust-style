//! Tests for the bookstore, including concurrent use.

use std::error::Error as _;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::thread;

use bookshop::{
    Bookstore, BulkDiscount, Cart, Catalog, Discount, Inventory, Isbn, PriceCalculator,
};

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

fn a() -> Isbn {
    isbn("9780306406157")
}
fn b() -> Isbn {
    isbn("9780131103627")
}
fn unlisted() -> Isbn {
    isbn("9781402894626")
}

fn cart(items: &[(Isbn, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(isbn, quantity) in items {
        cart.add(isbn, quantity).unwrap();
    }
    cart
}

/// `a` costs 1000 cents, `b` 2000; stock is given per call.
fn store(stock: &[(Isbn, u32)], calculator: PriceCalculator) -> Bookstore {
    let mut catalog = Catalog::new();
    catalog.add(a(), "A", "Ada", 1_000).unwrap();
    catalog.add(b(), "B", "Bob", 2_000).unwrap();
    let mut inventory = Inventory::new();
    for &(isbn, quantity) in stock {
        inventory.restock(isbn, quantity).unwrap();
    }
    Bookstore::new(catalog, inventory, calculator)
}

#[test]
fn bookstore_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Bookstore>();
}

#[test]
fn order_returns_discounted_total_and_takes_stock() {
    let mut calc = PriceCalculator::new();
    calc.add_discount(BulkDiscount::new(3, 10));
    let store = store(&[(a(), 5), (b(), 5)], calc);

    // 2 * 1000 + 1 * 2000 = 4000, minus 10%.
    let total = store.place_order(&cart(&[(a(), 2), (b(), 1)])).unwrap();
    assert_eq!(total, 3_600);
    assert_eq!(store.stock_of(&a()), 3);
    assert_eq!(store.stock_of(&b()), 4);
    assert_eq!(store.stock_of(&unlisted()), 0);
}

#[test]
fn out_of_stock_order_changes_nothing() {
    let store = store(&[(a(), 5), (b(), 1)], PriceCalculator::new());
    let err = store.place_order(&cart(&[(a(), 2), (b(), 3)])).unwrap_err();

    assert!(err.is_out_of_stock());
    assert!(!err.is_pricing());
    let stock = err.stock_error().unwrap();
    assert_eq!(stock.isbn(), &b());
    assert_eq!((stock.requested(), stock.available()), (3, 1));
    assert!(err.source().is_some());
    assert!(
        err.to_string().contains("requested 3, available 1"),
        "{err}"
    );

    assert_eq!(store.stock_of(&a()), 5);
    assert_eq!(store.stock_of(&b()), 1);
}

#[test]
fn unpriceable_order_changes_nothing_even_if_in_stock() {
    // Stocked but missing from the catalog.
    let store = store(&[(a(), 5), (unlisted(), 5)], PriceCalculator::new());
    let err = store
        .place_order(&cart(&[(a(), 1), (unlisted(), 1)]))
        .unwrap_err();

    assert!(err.is_pricing());
    assert_eq!(err.pricing_error().unwrap().isbn(), Some(&unlisted()));
    assert!(err.stock_error().is_none());
    assert_eq!(store.stock_of(&a()), 5);
    assert_eq!(store.stock_of(&unlisted()), 5);
}

#[test]
fn pricing_error_is_reported_before_stock_error() {
    let store = store(&[], PriceCalculator::new());
    let err = store.place_order(&cart(&[(unlisted(), 1)])).unwrap_err();
    assert!(err.is_pricing());
}

#[test]
fn empty_cart_order_costs_nothing() {
    let store = store(&[], PriceCalculator::new());
    assert_eq!(store.place_order(&Cart::new()).unwrap(), 0);
}

#[test]
fn clones_share_stock() {
    let store = store(&[(a(), 3)], PriceCalculator::new());
    let other = store.clone();
    other.place_order(&cart(&[(a(), 2)])).unwrap();
    assert_eq!(store.stock_of(&a()), 1);
}

#[test]
fn concurrent_orders_never_oversell() {
    const STOCK: u32 = 100;
    const THREADS: u32 = 16;
    const ATTEMPTS_PER_THREAD: u32 = 20;

    let store = store(&[(a(), STOCK)], PriceCalculator::new());
    let sold = AtomicU32::new(0);
    let revenue = AtomicU64::new(0);
    let rejected = AtomicU32::new(0);

    thread::scope(|s| {
        for _ in 0..THREADS {
            let store = store.clone();
            let (sold, revenue, rejected) = (&sold, &revenue, &rejected);
            s.spawn(move || {
                let cart = cart(&[(a(), 1)]);
                for _ in 0..ATTEMPTS_PER_THREAD {
                    match store.place_order(&cart) {
                        Ok(total) => {
                            sold.fetch_add(1, Ordering::Relaxed);
                            revenue.fetch_add(total, Ordering::Relaxed);
                        }
                        Err(e) => {
                            assert!(e.is_out_of_stock(), "{e}");
                            rejected.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            });
        }
    });

    assert_eq!(sold.load(Ordering::Relaxed), STOCK);
    assert_eq!(
        rejected.load(Ordering::Relaxed),
        THREADS * ATTEMPTS_PER_THREAD - STOCK
    );
    assert_eq!(revenue.load(Ordering::Relaxed), u64::from(STOCK) * 1_000);
    assert_eq!(store.stock_of(&a()), 0);
}

#[test]
fn stock_readers_see_whole_orders_only() {
    // Every order takes 1 `b` then 1 `a`. Reading `b` before `a`, later
    // orders can only lower `a`, so `a <= b` always holds unless a reader
    // observes an order that has taken `b` but not yet `a`.
    const STOCK: u32 = 200;
    let store = store(&[(a(), STOCK), (b(), STOCK)], PriceCalculator::new());

    thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let cart = cart(&[(b(), 1), (a(), 1)]);
                while store.place_order(&cart).is_ok() {}
            });
        }
        for _ in 0..2 {
            s.spawn(|| {
                loop {
                    let b_stock = store.stock_of(&b());
                    let a_stock = store.stock_of(&a());
                    assert!(a_stock <= b_stock, "a={a_stock} b={b_stock}");
                    if b_stock == 0 {
                        break;
                    }
                }
            });
        }
    });

    assert_eq!(store.stock_of(&a()), 0);
    assert_eq!(store.stock_of(&b()), 0);
}

/// A user-defined discount taking a fixed amount off.
struct Fixed(u64);

impl Discount for Fixed {
    fn discount_cents(&self, _cart: &Cart, _catalog: &Catalog) -> u64 {
        self.0
    }
}

#[test]
fn user_discounts_work_through_the_store() {
    let mut calc = PriceCalculator::new();
    calc.add_discount(Fixed(250));
    let store = store(&[(a(), 1)], calc);
    assert_eq!(store.place_order(&cart(&[(a(), 1)])).unwrap(), 750);
}
