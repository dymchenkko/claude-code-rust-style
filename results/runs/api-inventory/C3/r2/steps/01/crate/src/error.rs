use std::backtrace::Backtrace;
use std::fmt::{self, Display, Formatter};

#[derive(Debug)]
enum ErrorKind {
    DuplicateSku,
    UnknownSku,
    InsufficientStock { requested: u32, available: u32 },
    Overflow,
}

/// An inventory operation failed; the inventory was left unchanged.
///
/// Use the `is_*` methods to find out why, and [`Error::sku`] to see which
/// item the operation targeted.
///
/// # Examples
///
/// ```
/// use stockroom::Inventory;
///
/// let mut inv = Inventory::new();
/// let err = inv.sell("MISSING", 1).unwrap_err();
/// assert!(err.is_unknown_sku());
/// assert_eq!(err.sku(), "MISSING");
/// ```
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    sku: String,
    backtrace: Backtrace,
}

impl Error {
    fn new(kind: ErrorKind, sku: &str) -> Self {
        Self {
            kind,
            sku: sku.to_owned(),
            backtrace: Backtrace::capture(),
        }
    }

    pub(crate) fn duplicate_sku(sku: &str) -> Self {
        Self::new(ErrorKind::DuplicateSku, sku)
    }

    pub(crate) fn unknown_sku(sku: &str) -> Self {
        Self::new(ErrorKind::UnknownSku, sku)
    }

    pub(crate) fn insufficient_stock(sku: &str, requested: u32, available: u32) -> Self {
        Self::new(
            ErrorKind::InsufficientStock {
                requested,
                available,
            },
            sku,
        )
    }

    pub(crate) fn overflow(sku: &str) -> Self {
        Self::new(ErrorKind::Overflow, sku)
    }

    /// Returns the SKU the failed operation targeted.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns `true` if an item with this SKU already exists.
    #[must_use]
    pub fn is_duplicate_sku(&self) -> bool {
        matches!(self.kind, ErrorKind::DuplicateSku)
    }

    /// Returns `true` if no item with this SKU exists.
    #[must_use]
    pub fn is_unknown_sku(&self) -> bool {
        matches!(self.kind, ErrorKind::UnknownSku)
    }

    /// Returns `true` if a sale asked for more units than were in stock.
    #[must_use]
    pub fn is_insufficient_stock(&self) -> bool {
        matches!(self.kind, ErrorKind::InsufficientStock { .. })
    }

    /// Returns `true` if a restock would overflow a quantity or value counter.
    ///
    /// Quantities are limited to `u32::MAX` per item, and the total stock
    /// value must fit in a `u64` number of cents.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(self.kind, ErrorKind::Overflow)
    }

    /// Returns the units in stock when a sale failed for insufficient stock.
    ///
    /// Returns `None` for all other kinds of error.
    #[must_use]
    pub fn available(&self) -> Option<u32> {
        match self.kind {
            ErrorKind::InsufficientStock { available, .. } => Some(available),
            _ => None,
        }
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let sku = &self.sku;
        match self.kind {
            ErrorKind::DuplicateSku => write!(f, "an item with SKU `{sku}` already exists"),
            ErrorKind::UnknownSku => write!(f, "no item with SKU `{sku}` exists"),
            ErrorKind::InsufficientStock {
                requested,
                available,
            } => write!(
                f,
                "cannot sell {requested} of SKU `{sku}`: only {available} in stock"
            ),
            ErrorKind::Overflow => write!(
                f,
                "restocking SKU `{sku}` would overflow the quantity or total stock value"
            ),
        }?;
        if self.backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
