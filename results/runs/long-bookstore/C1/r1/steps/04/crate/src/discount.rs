//! Discounts: the [`Discount`] trait and the built-in discount types.

use std::error::Error;
use std::fmt;

use crate::cart::Cart;
use crate::catalog::Catalog;

/// A rule that takes some amount off a cart's price.
///
/// Implement this trait to define a new kind of discount, then register it
/// with [`PriceCalculator::add_discount`](crate::PriceCalculator::add_discount).
///
/// Implementations must be `Send + Sync` so that a calculator can be shared
/// between threads, for example by a web server handling concurrent requests.
///
/// # Examples
///
/// ```
/// use bookshop::{Cart, Catalog, Discount};
///
/// /// Takes a flat 200 cents off any non-empty cart.
/// struct FlatDiscount;
///
/// impl Discount for FlatDiscount {
///     fn amount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
///         if cart.is_empty() { 0 } else { 200 }
///     }
/// }
/// ```
pub trait Discount: Send + Sync {
    /// Returns how many cents this discount takes off `cart`, or 0 if it does
    /// not apply.
    ///
    /// When called by [`PriceCalculator`](crate::PriceCalculator), every ISBN
    /// in `cart` is guaranteed to be in `catalog`, and the result is capped at
    /// the cart's subtotal, so implementations need not handle missing books
    /// or clamp their result.
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

impl<D: Discount + ?Sized> Discount for Box<D> {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        (**self).amount_cents(cart, catalog)
    }
}

/// Takes a percentage off every copy of books by one author.
///
/// The author must match [`Book::author`](crate::Book::author) exactly
/// (case-sensitive). The discount is computed on the combined price of all
/// that author's copies in the cart and rounded down to a whole cent.
/// Books whose ISBN is not in the catalog are ignored.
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
    /// Panics if `percent` is greater than 100. Use
    /// [`AuthorDiscount::try_new`] to handle that case instead.
    pub fn new(author: impl Into<String>, percent: u8) -> Self {
        Self::try_new(author, percent).unwrap_or_else(|error| panic!("{error}"))
    }

    /// Creates a discount of `percent`% on books by `author`.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPercentError`] if `percent` is greater than 100.
    pub fn try_new(author: impl Into<String>, percent: u8) -> Result<Self, InvalidPercentError> {
        check_percent(percent)?;
        Ok(Self {
            author: author.into(),
            percent,
        })
    }

    /// Returns the author this discount applies to.
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the percentage taken off.
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let author_total: u128 = cart
            .lines()
            .iter()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author)
                    .then(|| u128::from(book.price_cents()) * u128::from(line.quantity()))
            })
            .sum();
        percent_of(author_total, self.percent)
    }
}

/// Takes a percentage off the whole subtotal when the cart holds at least a
/// minimum number of copies.
///
/// The copy count is [`Cart::item_count`]. The discount is rounded down to a
/// whole cent. It is 0 if the subtotal cannot be computed (an ISBN is missing
/// from the catalog, or the subtotal overflows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates a discount of `percent`% off carts with at least `min_items`
    /// copies.
    ///
    /// # Panics
    ///
    /// Panics if `percent` is greater than 100. Use [`BulkDiscount::try_new`]
    /// to handle that case instead.
    pub fn new(min_items: u32, percent: u8) -> Self {
        Self::try_new(min_items, percent).unwrap_or_else(|error| panic!("{error}"))
    }

    /// Creates a discount of `percent`% off carts with at least `min_items`
    /// copies.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPercentError`] if `percent` is greater than 100.
    pub fn try_new(min_items: u32, percent: u8) -> Result<Self, InvalidPercentError> {
        check_percent(percent)?;
        Ok(Self { min_items, percent })
    }

    /// Returns the minimum number of copies for the discount to apply.
    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    /// Returns the percentage taken off.
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for BulkDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        cart.subtotal_cents(catalog)
            .map_or(0, |subtotal| percent_of(u128::from(subtotal), self.percent))
    }
}

/// Returned when a discount is created with a percentage above 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidPercentError {
    percent: u8,
}

impl InvalidPercentError {
    /// Returns the rejected percentage.
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl fmt::Display for InvalidPercentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "discount percent must be at most 100, got {}",
            self.percent
        )
    }
}

impl Error for InvalidPercentError {}

fn check_percent(percent: u8) -> Result<(), InvalidPercentError> {
    if percent > 100 {
        return Err(InvalidPercentError { percent });
    }
    Ok(())
}

/// Returns `percent`% of `amount`, rounded down, saturating at `u64::MAX`.
fn percent_of(amount: u128, percent: u8) -> u64 {
    // `amount` is a sum of u64 * u32 products over a Vec, so it is far below
    // u128::MAX / 100 and the multiplication cannot overflow.
    let discount = amount * u128::from(percent) / 100;
    u64::try_from(discount).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isbn::Isbn;

    const ISBN_A: &str = "9780306406157";
    const ISBN_B: &str = "9781566199094";
    const ISBN_C: &str = "9780000000040";

    fn isbn(text: &str) -> Isbn {
        Isbn::parse(text).unwrap()
    }

    /// ISBN_A and ISBN_B are by "A. Writer"; ISBN_C is by "B. Writer".
    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "One", "A. Writer", 1999).unwrap();
        catalog.add(isbn(ISBN_B), "Two", "A. Writer", 1001).unwrap();
        catalog
            .add(isbn(ISBN_C), "Three", "B. Writer", 500)
            .unwrap();
        catalog
    }

    fn cart(lines: &[(&str, u32)]) -> Cart {
        let mut cart = Cart::new();
        for &(text, quantity) in lines {
            cart.add(isbn(text), quantity).unwrap();
        }
        cart
    }

    #[test]
    fn author_discount_applies_to_every_copy_by_author() {
        let discount = AuthorDiscount::new("A. Writer", 10);
        let cart = cart(&[(ISBN_A, 2), (ISBN_B, 1), (ISBN_C, 4)]);
        // 10% of (2 * 1999 + 1001) = 10% of 4999 = 499.9, rounded down.
        assert_eq!(discount.amount_cents(&cart, &catalog()), 499);
    }

    #[test]
    fn author_discount_is_zero_without_matching_books() {
        let discount = AuthorDiscount::new("A. Writer", 50);
        assert_eq!(discount.amount_cents(&cart(&[(ISBN_C, 3)]), &catalog()), 0);
        assert_eq!(discount.amount_cents(&Cart::new(), &catalog()), 0);
    }

    #[test]
    fn author_discount_matches_author_exactly() {
        let discount = AuthorDiscount::new("a. writer", 50);
        assert_eq!(discount.amount_cents(&cart(&[(ISBN_A, 1)]), &catalog()), 0);
    }

    #[test]
    fn author_discount_ignores_books_missing_from_catalog() {
        let mut catalog = Catalog::new();
        catalog.add(isbn(ISBN_A), "One", "A. Writer", 1000).unwrap();
        let discount = AuthorDiscount::new("A. Writer", 10);
        let cart = cart(&[(ISBN_A, 1), (ISBN_B, 1)]);
        assert_eq!(discount.amount_cents(&cart, &catalog), 100);
    }

    #[test]
    fn author_discount_does_not_overflow() {
        let mut catalog = Catalog::new();
        catalog
            .add(isbn(ISBN_A), "One", "A. Writer", u64::MAX)
            .unwrap();
        let discount = AuthorDiscount::new("A. Writer", 100);
        let cart = cart(&[(ISBN_A, 3)]);
        assert_eq!(discount.amount_cents(&cart, &catalog), u64::MAX);
    }

    #[test]
    fn bulk_discount_applies_at_threshold() {
        let discount = BulkDiscount::new(5, 15);
        let cart = cart(&[(ISBN_A, 2), (ISBN_C, 3)]);
        // 15% of (2 * 1999 + 3 * 500) = 15% of 5498 = 824.7, rounded down.
        assert_eq!(discount.amount_cents(&cart, &catalog()), 824);
    }

    #[test]
    fn bulk_discount_does_not_apply_below_threshold() {
        let discount = BulkDiscount::new(5, 15);
        let cart = cart(&[(ISBN_A, 2), (ISBN_C, 2)]);
        assert_eq!(discount.amount_cents(&cart, &catalog()), 0);
    }

    #[test]
    fn bulk_discount_with_zero_minimum_applies_to_any_cart() {
        let discount = BulkDiscount::new(0, 10);
        assert_eq!(discount.amount_cents(&cart(&[(ISBN_C, 1)]), &catalog()), 50);
        assert_eq!(discount.amount_cents(&Cart::new(), &catalog()), 0);
    }

    #[test]
    fn bulk_discount_is_zero_when_subtotal_fails() {
        let discount = BulkDiscount::new(1, 10);
        assert_eq!(
            discount.amount_cents(&cart(&[(ISBN_A, 1)]), &Catalog::new()),
            0
        );
    }

    #[test]
    fn zero_and_hundred_percent() {
        let cart = cart(&[(ISBN_A, 1)]);
        assert_eq!(
            AuthorDiscount::new("A. Writer", 0).amount_cents(&cart, &catalog()),
            0
        );
        assert_eq!(
            AuthorDiscount::new("A. Writer", 100).amount_cents(&cart, &catalog()),
            1999
        );
        assert_eq!(
            BulkDiscount::new(1, 100).amount_cents(&cart, &catalog()),
            1999
        );
    }

    #[test]
    fn try_new_rejects_percent_above_100() {
        assert_eq!(
            AuthorDiscount::try_new("A. Writer", 101),
            Err(InvalidPercentError { percent: 101 })
        );
        assert_eq!(
            BulkDiscount::try_new(1, 255),
            Err(InvalidPercentError { percent: 255 })
        );
        assert!(AuthorDiscount::try_new("A. Writer", 100).is_ok());
        assert!(BulkDiscount::try_new(1, 100).is_ok());
    }

    #[test]
    #[should_panic(expected = "discount percent must be at most 100, got 101")]
    fn author_new_panics_on_percent_above_100() {
        AuthorDiscount::new("A. Writer", 101);
    }

    #[test]
    #[should_panic(expected = "discount percent must be at most 100, got 101")]
    fn bulk_new_panics_on_percent_above_100() {
        BulkDiscount::new(1, 101);
    }

    #[test]
    fn accessors() {
        let author = AuthorDiscount::new("A. Writer", 10);
        assert_eq!(author.author(), "A. Writer");
        assert_eq!(author.percent(), 10);
        let bulk = BulkDiscount::new(3, 20);
        assert_eq!(bulk.min_items(), 3);
        assert_eq!(bulk.percent(), 20);
        assert_eq!(InvalidPercentError { percent: 120 }.percent(), 120);
    }

    #[test]
    fn boxed_discount_delegates() {
        let boxed: Box<dyn Discount> = Box::new(BulkDiscount::new(1, 10));
        assert_eq!(boxed.amount_cents(&cart(&[(ISBN_C, 1)]), &catalog()), 50);
    }
}
