//! Discounts and the price calculator.

use std::fmt;

use crate::{Cart, Catalog, SubtotalError};

/// A kind of discount. Implement this to create your own.
///
/// `Send + Sync` is required so that a [`PriceCalculator`] can be shared
/// between threads (e.g. by a web server's request handlers).
///
/// ```
/// use bookshop::{Cart, Catalog, Discount, PriceCalculator};
///
/// /// 100 cents off any non-empty cart.
/// struct FlatDollarOff;
///
/// impl Discount for FlatDollarOff {
///     fn amount_cents(&self, cart: &Cart, _catalog: &Catalog) -> u64 {
///         if cart.is_empty() { 0 } else { 100 }
///     }
/// }
///
/// let mut calculator = PriceCalculator::new();
/// calculator.add_discount(FlatDollarOff);
/// ```
pub trait Discount: Send + Sync {
    /// How many cents this discount takes off `cart`; 0 if it does not apply.
    ///
    /// When called by [`PriceCalculator::total_cents`], every ISBN in `cart`
    /// is guaranteed to be in `catalog`. An amount larger than the cart's
    /// subtotal is allowed; the total is then 0.
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64;
}

/// Returned when a discount is created with a percentage above 100.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidPercent(pub u8);

impl fmt::Display for InvalidPercent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "discount percentage must be 0..=100, got {}", self.0)
    }
}

impl std::error::Error for InvalidPercent {}

fn check_percent(percent: u8) -> Result<u8, InvalidPercent> {
    if percent <= 100 {
        Ok(percent)
    } else {
        Err(InvalidPercent(percent))
    }
}

/// `percent`% of `cents`, rounded down. Never overflows, never exceeds `cents`.
fn percent_of(cents: u64, percent: u8) -> u64 {
    // percent <= 100, so the result is <= cents and fits in u64.
    (u128::from(cents) * u128::from(percent) / 100) as u64
}

/// Takes `percent`% off every copy of every book by one author.
///
/// The discount on each copy is rounded down to a whole cent. The author must
/// match [`Book::author`](crate::Book::author) exactly (case-sensitive).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorDiscount {
    author: String,
    percent: u8,
}

impl AuthorDiscount {
    /// Fails if `percent` is greater than 100.
    pub fn new(author: impl Into<String>, percent: u8) -> Result<Self, InvalidPercent> {
        Ok(AuthorDiscount {
            author: author.into(),
            percent: check_percent(percent)?,
        })
    }

    pub fn author(&self) -> &str {
        &self.author
    }

    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for AuthorDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        cart.lines()
            .filter_map(|line| {
                let book = catalog.get(line.isbn())?;
                (book.author() == self.author).then(|| {
                    percent_of(book.price_cents(), self.percent)
                        .saturating_mul(u64::from(line.quantity()))
                })
            })
            .fold(0, u64::saturating_add)
    }
}

/// Takes `percent`% off the whole subtotal when the cart holds at least
/// `min_items` copies in total. The amount is rounded down to a whole cent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkDiscount {
    min_items: u32,
    percent: u8,
}

impl BulkDiscount {
    /// Fails if `percent` is greater than 100.
    pub fn new(min_items: u32, percent: u8) -> Result<Self, InvalidPercent> {
        Ok(BulkDiscount {
            min_items,
            percent: check_percent(percent)?,
        })
    }

    pub fn min_items(&self) -> u32 {
        self.min_items
    }

    pub fn percent(&self) -> u8 {
        self.percent
    }
}

impl Discount for BulkDiscount {
    fn amount_cents(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        if cart.item_count() < self.min_items {
            return 0;
        }
        // Unknown ISBNs / overflow: no discount (total_cents reports those).
        cart.subtotal_cents(catalog)
            .map_or(0, |subtotal| percent_of(subtotal, self.percent))
    }
}

/// Computes what a customer pays: the cart subtotal minus the single largest
/// applicable discount. Discounts do not stack.
#[derive(Default)]
pub struct PriceCalculator {
    discounts: Vec<Box<dyn Discount>>,
}

impl fmt::Debug for PriceCalculator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PriceCalculator")
            .field("discounts", &self.discounts.len())
            .finish()
    }
}

impl PriceCalculator {
    pub fn new() -> PriceCalculator {
        PriceCalculator::default()
    }

    /// Adds a discount, built-in or user-defined.
    pub fn add_discount(&mut self, discount: impl Discount + 'static) {
        self.discounts.push(Box::new(discount));
    }

    /// The largest amount any single discount takes off `cart`, capped at the
    /// subtotal. 0 if there are no discounts or none apply.
    ///
    /// Fails for the same reasons as [`Cart::subtotal_cents`].
    pub fn discount_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(self.best_discount(cart, catalog).min(subtotal))
    }

    /// Subtotal minus the largest single discount; never below 0.
    ///
    /// Fails for the same reasons as [`Cart::subtotal_cents`], e.g. if the
    /// cart holds an ISBN that is not in `catalog`.
    pub fn total_cents(&self, cart: &Cart, catalog: &Catalog) -> Result<u64, SubtotalError> {
        let subtotal = cart.subtotal_cents(catalog)?;
        Ok(subtotal.saturating_sub(self.best_discount(cart, catalog)))
    }

    fn best_discount(&self, cart: &Cart, catalog: &Catalog) -> u64 {
        self.discounts
            .iter()
            .map(|d| d.amount_cents(cart, catalog))
            .max()
            .unwrap_or(0)
    }
}
