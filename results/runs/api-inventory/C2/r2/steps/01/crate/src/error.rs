use std::backtrace::Backtrace;
use std::fmt;

/// An error returned by a fallible [`Inventory`](crate::Inventory) operation.
///
/// Whenever an operation returns this error, the inventory is left exactly as
/// it was before the call.
///
/// Use the `is_*` methods to find out what went wrong, and [`sku`](Self::sku)
/// to see which item the failed operation referred to.
#[derive(Debug)]
pub struct InventoryError {
    kind: ErrorKind,
    sku: String,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    DuplicateSku,
    UnknownSku,
    InsufficientStock { requested: u32, available: u32 },
    QuantityOverflow,
    ValueOverflow,
}

impl InventoryError {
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

    pub(crate) fn quantity_overflow(sku: &str) -> Self {
        Self::new(ErrorKind::QuantityOverflow, sku)
    }

    pub(crate) fn value_overflow(sku: &str) -> Self {
        Self::new(ErrorKind::ValueOverflow, sku)
    }

    /// Returns `true` if an item with the given SKU was already registered.
    #[must_use]
    pub fn is_duplicate_sku(&self) -> bool {
        self.kind == ErrorKind::DuplicateSku
    }

    /// Returns `true` if no item with the given SKU exists.
    #[must_use]
    pub fn is_unknown_sku(&self) -> bool {
        self.kind == ErrorKind::UnknownSku
    }

    /// Returns `true` if a sale asked for more units than are in stock.
    #[must_use]
    pub fn is_insufficient_stock(&self) -> bool {
        matches!(self.kind, ErrorKind::InsufficientStock { .. })
    }

    /// Returns `true` if a restock was rejected because a quantity or the
    /// inventory's total value would no longer fit its numeric type.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        matches!(
            self.kind,
            ErrorKind::QuantityOverflow | ErrorKind::ValueOverflow
        )
    }

    /// Returns the SKU the failed operation referred to.
    #[must_use]
    pub fn sku(&self) -> &str {
        &self.sku
    }

    /// For an insufficient-stock error, returns `(requested, available)`.
    ///
    /// Returns `None` for every other kind of error.
    #[must_use]
    pub fn stock_shortfall(&self) -> Option<(u32, u32)> {
        match self.kind {
            ErrorKind::InsufficientStock {
                requested,
                available,
            } => Some((requested, available)),
            _ => None,
        }
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled through `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for InventoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sku = &self.sku;
        match self.kind {
            ErrorKind::DuplicateSku => write!(f, "an item with SKU {sku:?} already exists"),
            ErrorKind::UnknownSku => write!(f, "no item with SKU {sku:?} exists"),
            ErrorKind::InsufficientStock {
                requested,
                available,
            } => write!(
                f,
                "cannot sell {requested} of SKU {sku:?}: only {available} in stock"
            ),
            ErrorKind::QuantityOverflow => {
                write!(f, "restocking SKU {sku:?} would overflow its quantity")
            }
            ErrorKind::ValueOverflow => write!(
                f,
                "restocking SKU {sku:?} would overflow the inventory's total value"
            ),
        }?;
        if self.backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for InventoryError {}
