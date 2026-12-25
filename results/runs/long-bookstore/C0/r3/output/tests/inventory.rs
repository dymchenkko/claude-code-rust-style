use bookshop::{Cart, CheckoutError, Inventory, Isbn, StockOverflow};

fn isbn(s: &str) -> Isbn {
    Isbn::parse(s).unwrap()
}

const ODYSSEY: &str = "9780140449136";
const ILIAD: &str = "9780306406157";
const RUST: &str = "9781492052593";

fn cart(items: &[(&str, u32)]) -> Cart {
    let mut cart = Cart::new();
    for &(i, q) in items {
        cart.add(isbn(i), q).unwrap();
    }
    cart
}

fn stock(inv: &Inventory) -> [u32; 3] {
    [ODYSSEY, ILIAD, RUST].map(|i| inv.stock_of(&isbn(i)))
}

#[test]
fn unknown_isbn_has_zero_stock() {
    assert_eq!(Inventory::new().stock_of(&isbn(ODYSSEY)), 0);
}

#[test]
fn restock_accumulates() {
    let mut inv = Inventory::new();
    inv.restock(isbn(ODYSSEY), 3).unwrap();
    inv.restock(isbn("978-0-14-044913-6"), 2).unwrap();
    inv.restock(isbn(ILIAD), 0).unwrap();
    assert_eq!(stock(&inv), [5, 0, 0]);
}

#[test]
fn restock_overflow_is_rejected_and_stock_unchanged() {
    let mut inv = Inventory::new();
    inv.restock(isbn(RUST), u32::MAX).unwrap();
    assert_eq!(inv.restock(isbn(RUST), 1), Err(StockOverflow(isbn(RUST))));
    assert_eq!(inv.stock_of(&isbn(RUST)), u32::MAX);
}

#[test]
fn checkout_removes_stock_and_returns_order() {
    let mut inv = Inventory::new();
    inv.restock(isbn(ODYSSEY), 5).unwrap();
    inv.restock(isbn(ILIAD), 2).unwrap();
    inv.restock(isbn(RUST), 1).unwrap();

    let c = cart(&[(ILIAD, 2), (ODYSSEY, 3)]);
    let order = inv.checkout(&c).unwrap();

    let lines: Vec<(String, u32)> = order
        .lines()
        .map(|l| (l.isbn().to_string(), l.quantity()))
        .collect();
    assert_eq!(lines, [(ILIAD.to_string(), 2), (ODYSSEY.to_string(), 3)]);
    assert_eq!(order.item_count(), 5);
    assert_eq!(stock(&inv), [2, 0, 1]);
    // The cart is left as it was.
    assert_eq!(c.item_count(), 5);
}

#[test]
fn checkout_is_all_or_nothing() {
    let mut inv = Inventory::new();
    inv.restock(isbn(ODYSSEY), 5).unwrap();
    inv.restock(isbn(ILIAD), 2).unwrap();

    // ODYSSEY is fine, ILIAD is short; ODYSSEY must not be touched.
    let c = cart(&[(ODYSSEY, 4), (ILIAD, 3)]);
    assert_eq!(
        inv.checkout(&c),
        Err(CheckoutError::InsufficientStock {
            isbn: isbn(ILIAD),
            requested: 3,
            available: 2,
        })
    );
    assert_eq!(stock(&inv), [5, 2, 0]);
}

#[test]
fn checkout_reports_never_stocked_isbn() {
    let mut inv = Inventory::new();
    inv.restock(isbn(ODYSSEY), 1).unwrap();
    let err = inv.checkout(&cart(&[(ODYSSEY, 1), (RUST, 2)])).unwrap_err();
    assert_eq!(
        err,
        CheckoutError::InsufficientStock {
            isbn: isbn(RUST),
            requested: 2,
            available: 0,
        }
    );
    let msg = err.to_string();
    assert!(msg.contains(RUST) && msg.contains('2') && msg.contains('0'));
    assert_eq!(stock(&inv), [1, 0, 0]);
}

#[test]
fn checkout_reports_first_short_isbn_in_cart_order() {
    let mut inv = Inventory::new();
    let c = cart(&[(RUST, 1), (ODYSSEY, 1)]);
    assert!(matches!(
        inv.checkout(&c),
        Err(CheckoutError::InsufficientStock { isbn, .. }) if isbn == self::isbn(RUST)
    ));
}

#[test]
fn checkout_can_take_exactly_all_stock_then_fails() {
    let mut inv = Inventory::new();
    inv.restock(isbn(ILIAD), 2).unwrap();
    let c = cart(&[(ILIAD, 2)]);
    inv.checkout(&c).unwrap();
    assert_eq!(inv.stock_of(&isbn(ILIAD)), 0);
    assert_eq!(
        inv.checkout(&c),
        Err(CheckoutError::InsufficientStock {
            isbn: isbn(ILIAD),
            requested: 2,
            available: 0,
        })
    );
    inv.restock(isbn(ILIAD), 2).unwrap();
    assert!(inv.checkout(&c).is_ok());
}

#[test]
fn empty_cart_cannot_be_checked_out() {
    let mut inv = Inventory::new();
    inv.restock(isbn(ILIAD), 2).unwrap();
    assert_eq!(inv.checkout(&Cart::new()), Err(CheckoutError::EmptyCart));
    assert_eq!(inv.stock_of(&isbn(ILIAD)), 2);
}
