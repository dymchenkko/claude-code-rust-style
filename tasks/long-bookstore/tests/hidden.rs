#[macro_use]
mod support;

use bookshop::{AuthorDiscount, Bookstore, BulkDiscount, Cart, Catalog, Inventory, Isbn, PriceCalculator};

const DRAGON: &str = "978-0-306-40615-7";
const RUST: &str = "9781593275846";
const PRAG: &str = "9780201616224";

fn isbn(s: &str) -> Isbn {
    v!(Isbn::parse(s))
}

fn catalog() -> Catalog {
    let mut c = v!(Catalog::new());
    let _ = v!(c.add(isbn(DRAGON), "Dragon Book", "Aho", 5_000));
    let _ = v!(c.add(isbn(RUST), "The Rust Book", "Klabnik", 3_000));
    let _ = v!(c.add(isbn(PRAG), "Pragmatic Programmer", "Hunt", 2_000));
    c
}

#[test]
fn isbn_parsing() {
    assert_eq!(isbn(DRAGON).to_string(), "9780306406157");
    assert!(isbn(DRAGON) == isbn("9780306406157"));
    let owned = String::from("978-3-16-148410-0");
    assert_eq!(isbn(&owned).to_string(), "9783161484100");
    for bad in ["", "978030640615", "97803064061577", "978-0-306-40615-8", "97803064O6157"] {
        assert!(failed!(Isbn::parse(bad)), "expected failure for {bad:?}");
    }
}

#[test]
fn catalog_queries() {
    let mut c = catalog();
    assert!(c.contains(&isbn(RUST)));
    assert!(!c.contains(&isbn("9781861972712")));
    assert!(!failed!(c.get(&isbn(PRAG))));
    assert_eq!(c.books_by("Aho").into_iter().count(), 1);
    assert_eq!(c.books_by("Nobody").into_iter().count(), 0);
    assert!(failed!(c.add(isbn(RUST), "Again", "Klabnik", 1)));
}

#[test]
fn cart_subtotal() {
    let c = catalog();
    let mut cart = v!(Cart::new());
    let _ = cart.add(isbn(DRAGON), 1);
    let _ = cart.add(isbn(RUST), 2);
    let _ = cart.add(isbn(RUST), 1);
    assert_eq!(cart.item_count(), 4);
    let subtotal: u64 = v!(cart.subtotal_cents(&c));
    assert_eq!(subtotal, 5_000 + 3 * 3_000);
    let _ = cart.remove(&isbn(RUST));
    assert_eq!(cart.item_count(), 1);
    let _ = cart.add(isbn("9781861972712"), 1);
    assert!(failed!(cart.subtotal_cents(&c)));
}

#[test]
fn best_single_discount() {
    let c = catalog();
    let mut calc = v!(PriceCalculator::new());
    let _ = calc.add_discount(v!(AuthorDiscount::new("Klabnik", 50)));
    let _ = calc.add_discount(v!(BulkDiscount::new(3, 10)));
    let mut cart = v!(Cart::new());
    let _ = cart.add(isbn(RUST), 1);
    let _ = cart.add(isbn(DRAGON), 2);
    // subtotal 13_000; author discount 1_500; bulk discount 1_300 -> best is 1_500
    let total: u64 = v!(calc.total_cents(&cart, &c));
    assert_eq!(total, 11_500);
    let mut small = v!(Cart::new());
    let _ = small.add(isbn(PRAG), 1);
    let total: u64 = v!(calc.total_cents(&small, &c));
    assert_eq!(total, 2_000);
}

#[test]
fn checkout_is_all_or_nothing() {
    let mut inv = v!(Inventory::new());
    let _ = inv.restock(isbn(DRAGON), 2);
    let _ = inv.restock(isbn(RUST), 1);
    let mut cart = v!(Cart::new());
    let _ = cart.add(isbn(DRAGON), 1);
    let _ = cart.add(isbn(RUST), 2);
    assert!(failed!(inv.checkout(&cart)));
    assert_eq!(inv.stock_of(&isbn(DRAGON)), 2);
    assert_eq!(inv.stock_of(&isbn(RUST)), 1);
    let _ = cart.remove(&isbn(RUST));
    assert!(!failed!(inv.checkout(&cart)));
    assert_eq!(inv.stock_of(&isbn(DRAGON)), 1);
    assert_eq!(inv.stock_of(&isbn(PRAG)), 0);
}

#[test]
fn bookstore_orders_concurrently() {
    let mut inv = v!(Inventory::new());
    let _ = inv.restock(isbn(RUST), 5);
    let mut calc = v!(PriceCalculator::new());
    let _ = calc.add_discount(v!(AuthorDiscount::new("Klabnik", 10)));
    let store = v!(Bookstore::new(catalog(), inv, calc));
    let mut cart = v!(Cart::new());
    let _ = cart.add(isbn(RUST), 1);
    let total: u64 = v!(store.place_order(&cart));
    assert_eq!(total, 2_700);
    assert_eq!(store.stock_of(&isbn(RUST)), 4);

    let successes = std::sync::atomic::AtomicUsize::new(0);
    let (store, cart, successes) = (&store, &cart, &successes);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(move || {
                if !failed!(store.place_order(cart)) {
                    successes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            });
        }
    });
    assert_eq!(successes.load(std::sync::atomic::Ordering::SeqCst), 4);
    assert_eq!(store.stock_of(&isbn(RUST)), 0);
}
