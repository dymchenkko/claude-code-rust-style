//! Discounts and cart pricing.

use std::backtrace::Backtrace;
use std::fmt::{self, Debug, Display, Formatter};

use crate::error::write_backtrace;
use crate::{Cart, Catalog, SubtotalError};

/// A rule that takes some amount off the price of a cart.
///
/// Implement this trait to define your own kinds of discount, then register
/// them with [`PriceCalculator::add_discount`].
///
/// # Examples
///
/// A discount that takes a flat 5 dollars off any cart with at least one book:
///
/// ```
/// use bookshop::{Cart, Catalog, Discount, Isbn, PriceCalculator};
///
/// struct FiveOff;
///
/// impl Discount for FiveOff {
///     fn amount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
///         if cart.is_empty() { 0 } else { 500 }
///     }
/// }
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "Ann", 2_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 1)?;
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(FiveOff);
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 1_500);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub trait Discount {
    /// Returns how many cents this discount takes off `cart`, priced from `catalog`.
    ///
    /// Return 0 if the discount does not apply. When called through
    /// [`PriceCalculator`], every ISBN in the cart is in the catalog and the
    /// subtotal fits in a `u64`; when called directly, neither is guaranteed.
    /// The calculator caps any amount larger than the subtotal at the
    /// subtotal.
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Takes a percentage off every copy of every book by one author.
///
/// The discount is computed per copy and rounded down to a whole cent,
/// then multiplied by the number of copies. Authors are matched exactly
/// (case-sensitive), as in [`Catalog::books_by`]. Books missing from the
/// catalog are ignored.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, Cart, Catalog, Discount, Isbn};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "Ann", 999)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 3)?;
///
/// // 15% of 999 is 149.85, rounded down to 149 per copy.
/// let discount = AuthorDiscount::new("Ann", 15);
/// assert_eq!(discount.amount_cents(&cart, &catalog), 3 * 149);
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
    /// Panics if `percent` is greater than 100. Use
    /// [`try_new`](Self::try_new) for values that are not known to be valid.
    #[must_use]
    pub fn new(author: impl Into<String>, percent: u8) -> Self {
        assert!(
            percent <= 100,
            "discount percent must be at most 100, got {percent}"
        );
        Self {
            author: author.into(),
            percent,
        }
    }

    /// Creates a discount of `percent`% on books by `author`, checking `percent`.
    ///
    /// # Errors
    ///
    /// Returns a [`PercentError`] if `percent` is greater than 100.
    pub fn try_new(author: impl Into<String>, percent: u8) -> Result<Self, PercentError> {
        check_percent(percent)?;
        Ok(Self::new(author, percent))
    }

    /// Returns the author this discount applies to.
    #[must_use]
    pub fn author(&self) -> &str {
        &self.author
    }

    /// Returns the percentage taken off, between 0 and 100.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        let total: u128 = cart
            .lines()
            .filter_map(|(isbn, quantity)| {
                let book = catalog.get(isbn)?;
                (book.author() == self.author).then(|| {
                    percent_of(u128::from(book.price_cents()), self.percent) * u128::from(quantity)
                })
            })
            .sum();
        saturate(total)
    }
}

/// Takes a percentage off the whole subtotal once a cart has enough copies.
///
/// Applies when [`Cart::item_count`] is at least `min_items`. The discount
/// is rounded down to a whole cent. Books missing from the catalog do not
/// contribute to the discounted amount, but their copies still count
/// towards `min_items`.
///
/// # Examples
///
/// ```
/// use bookshop::{BulkDiscount, Cart, Catalog, Discount, Isbn};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "Ann", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 4)?;
///
/// let discount = BulkDiscount::new(5, 10);
/// assert_eq!(discount.amount_cents(&cart, &catalog), 0);
/// cart.add(isbn, 1)?;
/// assert_eq!(discount.amount_cents(&cart, &catalog), 500);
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
    /// Panics if `percent` is greater than 100. Use
    /// [`try_new`](Self::try_new) for values that are not known to be valid.
    #[must_use]
    pub const fn new(min_items: u32, percent: u8) -> Self {
        assert!(percent <= 100, "discount percent must be at most 100");
        Self { min_items, percent }
    }

    /// Creates a discount of `percent`% for carts with at least `min_items` copies, checking `percent`.
    ///
    /// # Errors
    ///
    /// Returns a [`PercentError`] if `percent` is greater than 100.
    pub fn try_new(min_items: u32, percent: u8) -> Result<Self, PercentError> {
        check_percent(percent)?;
        Ok(Self::new(min_items, percent))
    }

    /// Returns the minimum number of copies needed for the discount to apply.
    #[must_use]
    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    /// Returns the percentage taken off, between 0 and 100.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for BulkDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        let subtotal: u128 = cart
            .lines()
            .filter_map(|(isbn, quantity)| {
                let book = catalog.get(isbn)?;
                Some(u128::from(book.price_cents()) * u128::from(quantity))
            })
            .sum();
        saturate(percent_of(subtotal, self.percent))
    }
}

/// Computes `percent`% of `amount`, rounded down.
///
/// `u128` is used throughout discount arithmetic: a cart holds at most
/// `u32::MAX` copies, each priced at most `u64::MAX`, so every intermediate
/// value here stays far below `u128::MAX`.
fn percent_of(amount: u128, percent: u8) -> u128 {
    amount * u128::from(percent) / 100
}

/// Converts a discount amount to `u64`, saturating if it is too large.
///
/// Saturation only happens when the subtotal itself overflows `u64`, which
/// [`PriceCalculator`] reports as an error before discounts are consulted.
fn saturate(amount: u128) -> u64 {
    u64::try_from(amount).unwrap_or(u64::MAX)
}

fn check_percent(percent: u8) -> Result<(), PercentError> {
    if percent > 100 {
        return Err(PercentError {
            percent,
            backtrace: Backtrace::capture(),
        });
    }
    Ok(())
}

/// An error returned when a discount percentage is greater than 100.
#[derive(Debug)]
pub struct PercentError {
    percent: u8,
    backtrace: Backtrace,
}

impl PercentError {
    /// Returns the rejected percentage.
    #[must_use]
    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Display for PercentError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "discount percent must be at most 100, got {}",
            self.percent
        )?;
        write_backtrace(f, &self.backtrace)
    }
}

impl std::error::Error for PercentError {}

/// Prices carts, applying the single largest applicable discount.
///
/// Discounts do not stack: [`total_cents`](Self::total_cents) subtracts only
/// the largest amount offered by any registered discount, capped at the
/// subtotal so the total never goes below zero.
///
/// The calculator is `Send` and `Sync`, so one instance can be shared
/// between threads; registered discounts must therefore be `Send + Sync`.
///
/// # Examples
///
/// ```
/// use bookshop::{AuthorDiscount, BulkDiscount, Cart, Catalog, Isbn, PriceCalculator};
///
/// let isbn = Isbn::parse("9780306406157")?;
/// let mut catalog = Catalog::new();
/// catalog.add(isbn, "Signals", "Ann", 1_000)?;
/// let mut cart = Cart::new();
/// cart.add(isbn, 10)?;
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(AuthorDiscount::new("Ann", 10)); // 1_000 off
/// calculator.add_discount(BulkDiscount::new(10, 25)); // 2_500 off
///
/// // Only the larger discount applies.
/// assert_eq!(calculator.total_cents(&cart, &catalog)?, 7_500);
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

    /// Registers a discount, built-in or user-defined.
    pub fn add_discount(&mut self, discount: impl Discount + Send + Sync + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// Returns the largest discount that applies to `cart`, in cents.
    ///
    /// The result is capped at the cart's subtotal, and is 0 when no
    /// discount is registered or none applies.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] under the same conditions as
    /// [`Cart::subtotal_cents`]. Discounts are not consulted in that case.
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(self.best_discount(cart, catalog, subtotal))
    }

    /// Returns the cart's subtotal minus the largest applicable discount, in cents.
    ///
    /// # Errors
    ///
    /// Returns a [`SubtotalError`] under the same conditions as
    /// [`Cart::subtotal_cents`]: an ISBN in the cart is missing from
    /// `catalog`, or the subtotal does not fit in a `u64`.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(subtotal - self.best_discount(cart, catalog, subtotal))
    }

    /// Returns the number of registered discounts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.discounts.len()
    }

    /// Returns `true` if no discounts are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.discounts.is_empty()
    }

    fn best_discount(&self, cart: &Cart, catalog: &Catalog, subtotal: u64) -> u64 {
        self.discounts
            .iter()
            .map(|d| d.amount_cents(cart, catalog))
            .max()
            .unwrap_or(0)
            .min(subtotal)
    }
}

impl Debug for PriceCalculator {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        // User-defined discounts are not required to implement `Debug`.
        f.debug_struct("PriceCalculator")
            .field("discounts", &self.discounts.len())
            .finish()
    }
}
