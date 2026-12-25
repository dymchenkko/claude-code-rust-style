//! Discounts and final pricing.

use std::fmt;

use crate::{Cart, Catalog, SubtotalError};

/// A rule that takes some amount off the price of a cart.
///
/// Implement this trait to define your own kinds of discount and register
/// them with [`PriceCalculator::add_discount`]. A discount that does not
/// apply to a cart returns 0.
///
/// [`PriceCalculator`] only asks discounts for an amount after the cart's
/// subtotal has been computed successfully, so every ISBN in the cart is in
/// the catalog at that point. Amounts larger than the subtotal are capped
/// at the subtotal.
///
/// # Examples
///
/// A discount taking a flat amount off carts above a threshold:
///
/// ```
/// use bookshop::{Cart, Catalog, Discount, Isbn, PriceCalculator};
///
/// struct FlatOff { over_cents: u64, off_cents: u64 }
///
/// impl Discount for FlatOff {
///     fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
///         match cart.subtotal_cents(catalog) {
///             Ok(subtotal) if subtotal > self.over_cents => self.off_cents,
///             _ => 0,
///         }
///     }
/// }
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "A. Writer", 6_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 1);
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(FlatOff { over_cents: 5_000, off_cents: 500 });
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 5_500);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub trait Discount {
    /// Returns how many cents this discount takes off `cart`, priced from `catalog`.
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Returns `percent`% of `cents`, rounded down, saturating at `u64::MAX`.
fn percent_of(cents: u128, percent: u8) -> u64 {
    u64::try_from(cents.saturating_mul(u128::from(percent)) / 100).unwrap_or(u64::MAX)
}

fn check_percent(percent: u8) {
    assert!(
        percent <= 100,
        "discount percent must be at most 100, got {percent}"
    );
}

/// Takes a percentage off every copy of books by one author.
///
/// The percentage is applied to the combined price of all the author's
/// copies in the cart, and the result is rounded down to whole cents.
/// The author must match [`Book::author`](crate::Book::author) exactly
/// (case-sensitive). ISBNs not in the catalog are ignored.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, Cart, Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "A. Writer", 1_999)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 2);
///
/// // 10% of 3_998 is 399.8, rounded down to 399.
/// assert_eq!(AuthorDiscount::new("A. Writer", 10).amount_cents(&cart, &catalog), 399);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
    #[must_use]
    pub fn new(author: impl Into<String>, percent: u8) -> Self {
        check_percent(percent);
        Self {
            author: author.into(),
            percent,
        }
    }

    /// Returns the author whose books are discounted.
    #[must_use]
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the discount percentage.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }

    /// Returns how many cents this discount takes off `cart`.
    #[must_use]
    pub fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let eligible: u128 = cart
            .lines()
            .iter()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author)
                    .then(|| u128::from(book.price_cents()) * u128::from(line.quantity()))
            })
            .sum();
        percent_of(eligible, self.percent)
    }
}

impl Discount for AuthorDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        Self::amount_cents(self, cart, catalog)
    }
}

/// Takes a percentage off the whole subtotal of carts with enough copies.
///
/// Applies when [`Cart::item_count`] is at least `min_items`. The amount is
/// rounded down to whole cents. If the subtotal cannot be computed, the
/// discount is 0.
///
/// # Examples
///
/// ```
/// use bookshop::{BulkDiscount, Cart, Catalog, Isbn};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "A. Writer", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 4);
///
/// let discount = BulkDiscount::new(5, 20);
/// assert_eq!(discount.amount_cents(&cart, &catalog), 0);
/// cart.add(isbn, 1);
/// assert_eq!(discount.amount_cents(&cart, &catalog), 1_000);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Creates a discount of `percent`% for carts with at least `min_items` copies.
    ///
    /// # Panics
    ///
    /// Panics if `percent` is greater than 100.
    #[must_use]
    pub fn new(min_items: u32, percent: u8) -> Self {
        check_percent(percent);
        Self { min_items, percent }
    }

    /// Returns the minimum number of copies for the discount to apply.
    #[must_use]
    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    /// Returns the discount percentage.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }

    /// Returns how many cents this discount takes off `cart`.
    #[must_use]
    pub fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        cart.subtotal_cents(catalog)
            .map_or(0, |subtotal| percent_of(subtotal.into(), self.percent))
    }
}

impl Discount for BulkDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        Self::amount_cents(self, cart, catalog)
    }
}

/// Computes what a customer pays for a cart, after discounts.
///
/// Discounts do not stack: only the single largest applicable discount is
/// taken off the subtotal, and never more than the subtotal itself.
///
/// The calculator is `Send` and `Sync`, so one instance can be shared
/// between threads.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "A. Writer", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 3);
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(AuthorDiscount::new("A. Writer", 10));
/// calculator.add_discount(BulkDiscount::new(3, 25));
///
/// // The bulk discount (750) beats the author discount (300).
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 2_250);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount + Send + Sync>>,
}

impl PriceCalculator {
    /// Creates a calculator with no discounts.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `discount`, built-in or user-defined.
    pub fn add_discount(&mut self, discount: impl Discount + Send + Sync + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the largest applicable discount for `cart`, in cents.
    ///
    /// The result is capped at the cart's subtotal, and is 0 when no
    /// discounts are registered.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if the subtotal cannot be computed, as
    /// described in [`Cart::subtotal_cents`].
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(self.best_discount(cart, catalog).min(subtotal))
    }

    /// Returns the subtotal of `cart` minus the largest applicable discount, in cents.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if the subtotal cannot be computed, as
    /// described in [`Cart::subtotal_cents`].
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(subtotal - self.best_discount(cart, catalog).min(subtotal))
    }

    fn best_discount(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        self.discounts
            .iter()
            .map(|d| d.amount_cents(cart, catalog))
            .max()
            .unwrap_or(0)
    }
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PriceCalculator")
            .field("discounts", &self.discounts.len())
            .finish()
    }
}
