//! Discounts and the calculator that applies them to a cart.

use std::fmt;
use std::sync::Arc;

use crate::{Cart, Catalog, SubtotalError};

/// Something that takes an amount of cents off a cart.
///
/// Implement this trait to define your own kind of discount and pass it to
/// [`PriceCalculator::add_discount`]. A discount that does not apply to a cart
/// returns 0.
///
/// A [`PriceCalculator`] only consults discounts after it has computed the
/// cart's subtotal, so every ISBN in the cart is then known to be in the
/// catalog. Implementations called directly should still tolerate missing
/// books, for example by ignoring them.
///
/// # Examples
///
/// A discount that takes a fixed 5 euros off orders over 50 euros:
///
/// ```
/// use bookshop::{Cart, Catalog, Discount};
///
/// struct FiveOffFifty;
///
/// impl Discount for FiveOffFifty {
///     fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
///         match cart.subtotal_cents(catalog) {
///             Ok(subtotal) if subtotal >= 5_000 => 500,
///             _ => 0,
///         }
///     }
/// }
/// ```
pub trait Discount {
    /// Returns how many cents this discount takes off `cart`, priced with `catalog`.
    ///
    /// The returned amount may exceed the cart's subtotal; the calculator caps
    /// the discount so the total never drops below zero.
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Returns `percent`% of `amount`, rounded down, saturating at `u64::MAX`.
fn percent_of(amount: u128, percent: u8) -> u64 {
    u64::try_from(amount * u128::from(percent) / 100).unwrap_or(u64::MAX)
}

/// Panics if `percent` is above 100; shared by the built-in constructors.
fn check_percent(percent: u8) {
    assert!(
        percent <= 100,
        "discount percent must be at most 100, got {percent}"
    );
}

/// Takes a percentage off every copy of books by one author.
///
/// The percentage is applied to the combined price of all the author's copies
/// in the cart, and the result is rounded down to whole cents. The author must
/// match [`Book::author`](crate::Book::author) exactly, as with
/// [`Catalog::books_by`]. Books missing from the catalog are ignored.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, Cart, Catalog, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Title", "Ada", 1_999)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 2)?;
///
/// // 20% of 3_998 is 799.6, rounded down.
/// assert_eq!(AuthorDiscount::new("Ada", 20).discount_cents(&cart, &catalog), 799);
/// # Ok(())
/// # }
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
    /// If `percent` is greater than 100.
    pub fn new(author: impl Into<String>, percent: u8) -> Self {
        check_percent(percent);
        Self {
            author: author.into(),
            percent,
        }
    }

    /// Returns the author this discount applies to.
    #[must_use]
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the percentage taken off.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }

    /// Returns how many cents this discount takes off `cart`.
    #[must_use]
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let amount: u128 = cart
            .lines()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author)
                    .then(|| u128::from(book.price_cents()) * u128::from(line.quantity()))
            })
            .sum();
        percent_of(amount, self.percent)
    }
}

impl Discount for AuthorDiscount {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        Self::discount_cents(self, cart, catalog)
    }
}

/// Takes a percentage off the whole subtotal of carts with enough copies.
///
/// Applies when [`Cart::item_count`] is at least `min_items`. The discount is
/// rounded down to whole cents. If the subtotal cannot be computed (see
/// [`Cart::subtotal_cents`]), the discount is 0.
///
/// # Examples
///
/// ```
/// use bookshop::{BulkDiscount, Cart, Catalog, Isbn};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Title", "Ada", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 2)?;
///
/// let bulk = BulkDiscount::new(3, 10);
/// assert_eq!(bulk.discount_cents(&cart, &catalog), 0);
/// cart.add(isbn, 1)?;
/// assert_eq!(bulk.discount_cents(&cart, &catalog), 300);
/// # Ok(())
/// # }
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
    /// If `percent` is greater than 100.
    #[must_use]
    pub const fn new(min_items: u32, percent: u8) -> Self {
        assert!(percent <= 100, "discount percent must be at most 100");
        Self { min_items, percent }
    }

    /// Returns the number of copies a cart needs for this discount to apply.
    #[must_use]
    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    /// Returns the percentage taken off.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }

    /// Returns how many cents this discount takes off `cart`.
    #[must_use]
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        cart.subtotal_cents(catalog)
            .map_or(0, |subtotal| percent_of(u128::from(subtotal), self.percent))
    }
}

impl Discount for BulkDiscount {
    fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        Self::discount_cents(self, cart, catalog)
    }
}

/// Prices carts, applying the single largest of its discounts.
///
/// Discounts do not stack: [`total_cents`](Self::total_cents) subtracts only
/// the best one. Cloning a calculator is cheap; clones share the discounts.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Title", "Ada", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 3)?;
///
/// let mut pricing = PriceCalculator::new();
/// pricing.add_discount(BulkDiscount::new(3, 10)); // 300 off
/// pricing.add_discount(AuthorDiscount::new("Ada", 25)); // 750 off
/// assert_eq!(pricing.total_cents(&cart, &catalog)?, 2_250);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Default)]
pub struct PriceCalculator {
    // `Arc` keeps clones cheap; `Send + Sync` keeps the calculator usable
    // across threads, e.g. shared between request handlers.
    discounts: Vec<Arc<dyn Discount + Send + Sync>>,
}

impl PriceCalculator {
    /// Creates a calculator with no discounts.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `discount` to the discounts this calculator considers.
    pub fn add_discount(&mut self, discount: impl Discount + Send + Sync + 'static) {
        self.discounts.push(Arc::new(discount));
    }

    /// Returns the largest discount in cents that applies to `cart`.
    ///
    /// The result is capped at the cart's subtotal and is 0 if the calculator
    /// has no discounts.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if the cart's subtotal cannot be computed,
    /// as described for [`Cart::subtotal_cents`].
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(self.best_discount(cart, catalog).min(subtotal))
    }

    /// Returns the cart's subtotal minus the largest applicable discount.
    ///
    /// The total never drops below zero, even if a discount exceeds the subtotal.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] if the cart's subtotal cannot be computed,
    /// as described for [`Cart::subtotal_cents`].
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(subtotal.saturating_sub(self.best_discount(cart, catalog)))
    }

    fn best_discount(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        self.discounts
            .iter()
            .map(|d| d.discount_cents(cart, catalog))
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
