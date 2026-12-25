use bookshop::{Cart, Catalog, Isbn, QuantityOverflow, SubtotalError};

fn isbn(s: &str) -> Isbn {
    Isbn::parse(s).unwrap()
}

const ODYSSEY: &str = "9780140449136";
const MATHS: &str = "9780306406157";
const RUST: &str = "9781492052593";

fn catalog() -> Catalog {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(ODYSSEY), "The Odyssey", "Homer", 1299)
        .unwrap();
    catalog.add(isbn(MATHS), "Maths", "Someone", 500).unwrap();
    catalog
}

fn lines(cart: &Cart) -> Vec<(String, u32)> {
    cart.lines()
        .map(|l| (l.isbn().to_string(), l.quantity()))
        .collect()
}

#[test]
fn new_cart_is_empty() {
    let cart = Cart::new();
    assert!(cart.is_empty());
    assert_eq!(cart.item_count(), 0);
    assert_eq!(cart.lines().len(), 0);
    assert_eq!(cart.subtotal_cents(&Catalog::new()), Ok(0));
}

#[test]
fn add_accumulates_quantity_and_keeps_first_added_order() {
    let mut cart = Cart::new();
    cart.add(isbn(MATHS), 2).unwrap();
    cart.add(isbn(ODYSSEY), 1).unwrap();
    cart.add(isbn("978-0-306-40615-7"), 3).unwrap();
    assert_eq!(
        lines(&cart),
        [(MATHS.to_string(), 5), (ODYSSEY.to_string(), 1)]
    );
    assert_eq!(cart.item_count(), 6);
}

#[test]
fn adding_zero_copies_does_nothing() {
    let mut cart = Cart::new();
    cart.add(isbn(MATHS), 0).unwrap();
    assert!(cart.is_empty());
    cart.add(isbn(MATHS), 1).unwrap();
    cart.add(isbn(MATHS), 0).unwrap();
    assert_eq!(lines(&cart), [(MATHS.to_string(), 1)]);
}

#[test]
fn remove_drops_the_whole_line() {
    let mut cart = Cart::new();
    cart.add(isbn(MATHS), 2).unwrap();
    cart.add(isbn(ODYSSEY), 4).unwrap();
    assert!(cart.remove(&isbn(MATHS)));
    assert_eq!(lines(&cart), [(ODYSSEY.to_string(), 4)]);
    assert_eq!(cart.item_count(), 4);
    assert!(!cart.remove(&isbn(MATHS)));
    assert!(!cart.remove(&isbn(RUST)));

    // Re-adding a removed ISBN puts it at the end.
    cart.add(isbn(MATHS), 1).unwrap();
    assert_eq!(
        lines(&cart),
        [(ODYSSEY.to_string(), 4), (MATHS.to_string(), 1)]
    );
}

#[test]
fn subtotal_is_price_times_quantity() {
    let mut cart = Cart::new();
    cart.add(isbn(ODYSSEY), 2).unwrap();
    cart.add(isbn(MATHS), 3).unwrap();
    assert_eq!(cart.subtotal_cents(&catalog()), Ok(2 * 1299 + 3 * 500));
}

#[test]
fn subtotal_reports_unknown_isbn() {
    let mut cart = Cart::new();
    cart.add(isbn(ODYSSEY), 1).unwrap();
    cart.add(isbn(RUST), 1).unwrap();
    let err = cart.subtotal_cents(&catalog()).unwrap_err();
    assert_eq!(err, SubtotalError::UnknownIsbn(isbn(RUST)));
    assert!(err.to_string().contains(RUST));
}

#[test]
fn subtotal_reports_first_unknown_isbn_in_line_order() {
    let mut cart = Cart::new();
    cart.add(isbn(RUST), 1).unwrap();
    cart.add(isbn(MATHS), 1).unwrap();
    assert_eq!(
        cart.subtotal_cents(&Catalog::new()),
        Err(SubtotalError::UnknownIsbn(isbn(RUST)))
    );
}

#[test]
fn subtotal_overflow_is_an_error() {
    let mut catalog = Catalog::new();
    catalog
        .add(isbn(RUST), "Pricey", "Author", u64::MAX / 2)
        .unwrap();
    let mut cart = Cart::new();
    cart.add(isbn(RUST), 3).unwrap();
    assert_eq!(cart.subtotal_cents(&catalog), Err(SubtotalError::Overflow));
}

#[test]
fn quantity_overflow_is_rejected_and_cart_unchanged() {
    let mut cart = Cart::new();
    cart.add(isbn(MATHS), u32::MAX - 1).unwrap();
    assert_eq!(cart.add(isbn(ODYSSEY), 2), Err(QuantityOverflow));
    assert_eq!(cart.add(isbn(MATHS), 2), Err(QuantityOverflow));
    assert_eq!(lines(&cart), [(MATHS.to_string(), u32::MAX - 1)]);
    cart.add(isbn(ODYSSEY), 1).unwrap();
    assert_eq!(cart.item_count(), u32::MAX);
}
