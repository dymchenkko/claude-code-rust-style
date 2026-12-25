use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

/// An inventory operation failed; the inventory was left unchanged.
///
/// Use the `is_*` methods to find out what went wrong, and [`Error::sku`] to see which
/// item the failed operation referred to.
///
/// # Examples
///
/// ```
/// use stockroom::Inventory;
///
/// let mut inventory = Inventory::new();
/// let err = inventory.restock("NOPE", 1).unwrap_err();
/// assert!(err.is_unknown_sku());
/// assert_eq!(err.sku(), "NOPE");
/// ```
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    sku: String,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    DuplicateSku,
    UnknownSku,
    InsufficientStock { requested: u32, available: u32 },
    Overflow,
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

    /// Returns the SKU the failed operation referred to.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns `true` if an item with the same SKU was already registered.
    #[must_use]
    pub fn is_duplicate_sku(&self) -> bool {
        matches!(self.kind, ErrorKind::DuplicateSku)
    }

    /// Returns `true` if no item with the given SKU is registered.
    #[must_use]
    pub fn is_unknown_sku(&self) -> bool {
        matches!(self.kind, ErrorKind::UnknownSku)
    }

    /// Returns `true` if a sale asked for more units than were in stock.
    ///
    /// [`Error::requested`] and [`Error::available`] give the exact amounts.
    #[must_use]
    pub fn is_insufficient_stock(&self) -> bool {
        matches!(self.kind, ErrorKind::InsufficientStock { .. })
    }

    /// Returns `true` if a restock would overflow the item's quantity or the total value.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(self.kind, ErrorKind::Overflow)
    }

    /// Returns the quantity a failed sale asked for, if this is an insufficient-stock error.
    #[must_use]
    pub fn requested(&self) -> Option<u32> {
        match self.kind {
            ErrorKind::InsufficientStock { requested, .. } => Some(requested),
            _ => None,
        }
    }

    /// Returns the quantity that was in stock, if this is an insufficient-stock error.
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
            ErrorKind::DuplicateSku => write!(f, "an item with SKU `{sku}` already exists")?,
            ErrorKind::UnknownSku => write!(f, "no item with SKU `{sku}` exists")?,
            ErrorKind::InsufficientStock {
                requested,
                available,
            } => write!(
                f,
                "cannot sell {requested} of SKU `{sku}`: only {available} in stock"
            )?,
            ErrorKind::Overflow => write!(
                f,
                "restocking SKU `{sku}` would overflow its quantity or the total stock value"
            )?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
