use std::backtrace::Backtrace;
use std::fmt;

/// The error returned when an [`Inventory`](crate::Inventory) operation fails.
///
/// A failed operation never modifies the inventory. Use the `is_*` methods to
/// find out why the operation failed.
///
/// # Examples
///
/// ```
/// use stockroom::{Category, Inventory};
///
/// let mut inventory = Inventory::new();
/// let err = inventory.restock("NOPE", 1).unwrap_err();
/// assert!(err.is_unknown_sku());
/// assert_eq!(err.sku(), "NOPE");
/// ```
#[derive(Debug)]
pub struct InventoryError {
    kind: ErrorKind,
    sku: String,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    DuplicateSku,
    UnknownSku,
    InsufficientStock { requested: u32, available: u32 },
    QuantityOverflow,
    ValueOverflow,
}

impl InventoryError {
    pub(crate) fn new(kind: ErrorKind, sku: impl Into<String>) -> Self {
        Self {
            kind,
            sku: sku.into(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the SKU the failed operation was performed on.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// Returns `true` if an item with this SKU already existed.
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
    ///
    /// See [`requested`](Self::requested) and [`available`](Self::available)
    /// for the quantities involved.
    #[must_use]
    pub fn is_insufficient_stock(&self) -> bool {
        matches!(self.kind, ErrorKind::InsufficientStock { .. })
    }

    /// Returns `true` if the operation would have overflowed an item's
    /// quantity or the inventory's total value.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(
            self.kind,
            ErrorKind::QuantityOverflow | ErrorKind::ValueOverflow
        )
    }

    /// For insufficient-stock errors, returns the quantity the sale asked for.
    #[must_use]
    pub fn requested(&self) -> Option<u32> {
        match self.kind {
            ErrorKind::InsufficientStock { requested, .. } => Some(requested),
            _ => None,
        }
    }

    /// For insufficient-stock errors, returns the quantity that was in stock.
    #[must_use]
    pub fn available(&self) -> Option<u32> {
        match self.kind {
            ErrorKind::InsufficientStock { available, .. } => Some(available),
            _ => None,
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// Backtraces are only captured when enabled through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sku = &self.sku;
        match self.kind {
            ErrorKind::DuplicateSku => write!(f, "an item with SKU `{sku}` already exists"),
            ErrorKind::UnknownSku => write!(f, "no item with SKU `{sku}` exists"),
            ErrorKind::InsufficientStock {
                requested,
                available,
            } => write!(
                f,
                "cannot sell {requested} of `{sku}`: only {available} in stock"
            ),
            ErrorKind::QuantityOverflow => {
                write!(f, "restocking `{sku}` would overflow its quantity")
            }
            ErrorKind::ValueOverflow => write!(
                f,
                "restocking `{sku}` would overflow the inventory's total value"
            ),
        }
    }
}

impl std::error::Error for InventoryError {}
