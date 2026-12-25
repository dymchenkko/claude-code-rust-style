//! The [`Discount`] trait and built-in discounts.

use crate::{Cart, Catalog};

/// A rule that takes some amount off a cart's price.
///
/// Implement this trait to define new kinds of discount, then register them
/// with [`PriceCalculator::add_discount`](crate::PriceCalculator::add_discount).
///
/// The `Send + Sync` bound lets a calculator be shared between threads.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Discount};
///
/// /// Takes a flat 500 cents off any non-empty cart.
/// struct FiveDollarsOff;
///
/// impl Discount for FiveDollarsOff {
///     fn discount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
///         if cart.item_count() > 0 { 500 } else { 0 }
///     }
/// }
/// ```
pub trait Discount: Send + Sync {
    /// Returns how many cents this discount takes off `cart`, or 0 if it does
    /// not apply.
    ///
    /// [`PriceCalculator`](crate::PriceCalculator) only calls this when every
    /// ISBN in `cart` is in `catalog` and the subtotal fits in a `u64`. It
    /// caps the result at the subtotal, so returning more than the subtotal is
    /// harmless.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Returns `percent`% of `amount`, rounded down.
fn percent_of(amount: u128, percent: u8) -> u128 {
    amount * u128::from(percent) / 100
}

/// Converts to `u64`, saturating at `u64::MAX`.
fn saturate(amount: u128) -> u64 {
    u64::try_from(amount).unwrap_or(u64::MAX)
}

/// Panics unless `percent` is in `0..=100`.
fn check_percent(percent: u8) {
    assert!(
        percent <= 100,
        "discount percent must be at most 100, got {percent}"
    );
}

/// Takes a percentage off every copy of every book by one author.
///
/// The discount on each copy is rounded down to a whole cent, so 10% off a
/// 999-cent book is 99 cents per copy. Authors are matched exactly
/// (case-sensitive), as in [`Catalog::books_by`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Creates a discount of `percent`% on books by `author`.
    ///
    /// # Panics
    ///
    /// Panics if `percent` is greater than 100.
    pub fn new(author: impl Into<String>, percent: u8) -> Self {
        check_percent(percent);
        Self {
            author: author.into(),
            percent,
        }
    }
}

impl Discount for AuthorDiscount {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let total: u128 = cart
            .lines()
            .iter()
            .filter_map(|line| {
                // ISBNs missing from the catalog are not by this author.
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author).then(|| {
                    let per_copy = percent_of(u128::from(book.price_cents()), self.percent);
                    per_copy * u128::from(line.quantity())
                })
            })
            .sum();
        saturate(total)
    }
}

/// Takes a percentage off the whole subtotal when the cart holds at least a
/// minimum number of copies.
///
/// The discount is rounded down to a whole cent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates a discount of `percent`% on carts with at least `min_items`
    /// copies in total.
    ///
    /// # Panics
    ///
    /// Panics if `percent` is greater than 100.
    pub fn new(min_items: u32, percent: u8) -> Self {
        check_percent(percent);
        Self { min_items, percent }
    }
}

impl Discount for BulkDiscount {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        // If the subtotal cannot be computed there is nothing to discount.
        cart.subtotal_cents(catalog).map_or(0, |subtotal| {
            saturate(percent_of(u128::from(subtotal), self.percent))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Isbn;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9783161484100";
    const ISBN_C: &str = "9781861972712";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// Alice wrote A (999 cents) and C (2000 cents); Bob wrote B (500 cents).
    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Alice", 999).unwrap();
        catalog.add(isbn(ISBN_B), "B", "Bob", 500).unwrap();
        catalog.add(isbn(ISBN_C), "C", "Alice", 2000).unwrap();
        catalog
    }

    fn cart(items: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in items {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    #[test]
    fn author_discount_applies_only_to_that_author() {
        let discount = AuthorDiscount::new("Alice", 10);
        let cart = cart(&[(ISBN_A, 1), (ISBN_B, 4), (ISBN_C, 2)]);
        // 99 (rounded down from 99.9) + 2 * 200.
        assert_eq!(discount.discount_cents(&cart, &catalog()), 99 + 400);
    }

    #[test]
    fn author_discount_rounds_down_per_copy() {
        let discount = AuthorDiscount::new("Alice", 10);
        let cart = cart(&[(ISBN_A, 3)]);
        // 3 * 99, not 299 (rounded down from 299.7).
        assert_eq!(discount.discount_cents(&cart, &catalog()), 297);
    }

    #[test]
    fn author_discount_is_zero_without_matching_books() {
        let catalog = catalog();
        let cart = cart(&[(ISBN_B, 2)]);
        assert_eq!(
            AuthorDiscount::new("Alice", 50).discount_cents(&cart, &catalog),
            0
        );
        // Matching is case-sensitive.
        assert_eq!(
            AuthorDiscount::new("bob", 50).discount_cents(&cart, &catalog),
            0
        );
        assert_eq!(
            AuthorDiscount::new("Bob", 0).discount_cents(&cart, &catalog),
            0
        );
    }

    #[test]
    fn author_discount_ignores_isbns_missing_from_catalog() {
        let cart = cart(&[(ISBN_C, 1), ("9790000000001", 5)]);
        let discount = AuthorDiscount::new("Alice", 25);
        assert_eq!(discount.discount_cents(&cart, &catalog()), 500);
    }

    #[test]
    fn author_discount_of_100_percent_is_full_price() {
        let cart = cart(&[(ISBN_A, 2)]);
        let discount = AuthorDiscount::new("Alice", 100);
        assert_eq!(discount.discount_cents(&cart, &catalog()), 1998);
    }

    #[test]
    #[should_panic(expected = "at most 100")]
    fn author_discount_rejects_percent_over_100() {
        AuthorDiscount::new("Alice", 101);
    }

    #[test]
    fn bulk_discount_requires_min_items() {
        let discount = BulkDiscount::new(5, 10);
        let catalog = catalog();
        assert_eq!(discount.discount_cents(&cart(&[(ISBN_B, 4)]), &catalog), 0);
        // Subtotal 999 + 4 * 500 = 2999; 10% is 299.9, rounded down.
        let cart = cart(&[(ISBN_A, 1), (ISBN_B, 4)]);
        assert_eq!(discount.discount_cents(&cart, &catalog), 299);
    }

    #[test]
    fn bulk_discount_with_zero_min_items_always_applies() {
        let discount = BulkDiscount::new(0, 50);
        assert_eq!(
            discount.discount_cents(&cart(&[(ISBN_B, 1)]), &catalog()),
            250
        );
        assert_eq!(discount.discount_cents(&Cart::new(), &catalog()), 0);
    }

    #[test]
    fn bulk_discount_is_zero_when_subtotal_fails() {
        let cart = cart(&[("9790000000001", 10)]);
        assert_eq!(
            BulkDiscount::new(1, 10).discount_cents(&cart, &catalog()),
            0
        );
    }

    #[test]
    #[should_panic(expected = "at most 100")]
    fn bulk_discount_rejects_percent_over_100() {
        BulkDiscount::new(1, 255);
    }

    #[test]
    fn discounts_handle_maximum_prices_without_overflow() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "A", "Alice", u64::MAX).unwrap();
        let cart = cart(&[(ISBN_A, 1)]);
        assert_eq!(
            AuthorDiscount::new("Alice", 100).discount_cents(&cart, &catalog),
            u64::MAX
        );
        assert_eq!(
            BulkDiscount::new(1, 50).discount_cents(&cart, &catalog),
            u64::MAX / 2
        );
    }
}
