//! Checks that code outside the crate can define and use its own discounts.

use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Discount, Isbn, PriceCalculator};

/// Buy-two-get-one-free on a single title: every third copy of `isbn` is free.
struct ThreeForTwo {
    isbn: Isbn,
}

impl Discount for ThreeForTwo {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let Some(line) = cart.lines().iter().find(|line| line.isbn() == &self.isbn) else {
            return 0;
        };
        let Some(book) = catalog.get(&self.isbn) else {
            return 0;
        };
        u64::from(line.quantity() / 3) * book.price_cents()
    }
}

fn isbn(text: &str) -> Isbn {
    Isbn::parse(text).unwrap()
}

fn setup() -> (Catalog, Isbn, Isbn) {
    let novel = isbn("978-0-306-40615-7");
    let poems = isbn("978-1-56619-909-4");
    let mut catalog = Catalog::new();
    catalog
        .add(novel.clone(), "Novel", "A. Writer", 1000)
        .unwrap();
    catalog
        .add(poems.clone(), "Poems", "B. Writer", 400)
        .unwrap();
    (catalog, novel, poems)
}

#[test]
fn custom_discount_is_applied_when_largest() {
    let (catalog, novel, poems) = setup();
    let mut cart = Cart::new();
    cart.add(novel.clone(), 3).unwrap();
    cart.add(poems, 1).unwrap();

    let mut calculator = PriceCalculator::new();
    calculator.add_discount(ThreeForTwo {
        isbn: novel.clone(),
    }); // 1000
    calculator.add_discount(BulkDiscount::new(4, 10)); // 340
    calculator.add_discount(AuthorDiscount::new("A. Writer", 20)); // 600

    assert_eq!(calculator.total_cents(&cart, &catalog), Ok(3400 - 1000));
}

#[test]
fn built_in_discount_wins_when_custom_does_not_apply() {
    let (catalog, novel, poems) = setup();
    let mut cart = Cart::new();
    cart.add(novel.clone(), 2).unwrap();
    cart.add(poems, 2).unwrap();

    let mut calculator = PriceCalculator::new();
    calculator.add_discount(ThreeForTwo { isbn: novel }); // 0: only 2 copies
    calculator.add_discount(BulkDiscount::new(4, 10)); // 280

    assert_eq!(calculator.total_cents(&cart, &catalog), Ok(2800 - 280));
}
