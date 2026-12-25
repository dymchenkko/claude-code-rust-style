use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

/// An inventory operation failed; the inventory was left unchanged.
///
/// Use the `is_*` methods to find out why, and [`Error::sku`] to see which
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
pub(crate) enum ErrorKind {
    DuplicateSku,
    UnknownSku,
    InsufficientStock { available: u32, requested: u32 },
    Overflow,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, sku: impl Into<String>) -> Self {
        Self {
            kind,
            sku: sku.into(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the SKU the failed operation referred to.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns `true` if an item with this SKU was already registered.
    #[must_use]
    pub fn is_duplicate_sku(&self) -> bool {
        self.kind == ErrorKind::DuplicateSku
    }

    /// Returns `true` if no item with this SKU is registered.
    #[must_use]
    pub fn is_unknown_sku(&self) -> bool {
        self.kind == ErrorKind::UnknownSku
    }

    /// Returns `true` if a sale asked for more units than were in stock.
    ///
    /// [`Error::available`] and [`Error::requested`] give the details.
    #[must_use]
    pub fn is_insufficient_stock(&self) -> bool {
        matches!(self.kind, ErrorKind::InsufficientStock { .. })
    }

    /// Returns `true` if a restock would exceed the quantity or value limits.
    ///
    /// An item's quantity may not exceed `u32::MAX`, and the total stock
    /// value may not exceed `u64::MAX` cents.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == ErrorKind::Overflow
    }

    /// Returns the units in stock at the time of a failed sale.
    ///
    /// Returns `None` unless [`Error::is_insufficient_stock`] is `true`.
    #[must_use]
    pub fn available(&self) -> Option<u32> {
        match self.kind {
            ErrorKind::InsufficientStock { available, .. } => Some(available),
            _ => None,
        }
    }

    /// Returns the units a failed sale asked for.
    ///
    /// Returns `None` unless [`Error::is_insufficient_stock`] is `true`.
    #[must_use]
    pub fn requested(&self) -> Option<u32> {
        match self.kind {
            ErrorKind::InsufficientStock { requested, .. } => Some(requested),
            _ => None,
        }
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let sku = &self.sku;
        match self.kind {
            ErrorKind::DuplicateSku => write!(f, "SKU '{sku}' is already registered")?,
            ErrorKind::UnknownSku => write!(f, "SKU '{sku}' is not registered")?,
            ErrorKind::InsufficientStock {
                available,
                requested,
            } => write!(
                f,
                "cannot sell {requested} of SKU '{sku}': only {available} in stock"
            )?,
            ErrorKind::Overflow => write!(
                f,
                "restocking SKU '{sku}' would exceed the inventory's quantity or value limits"
            )?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nBacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
