//! Internal helper for declaring unit types.

/// Declares a unit type wrapping an `f64`, together with its common operations.
///
/// `define_unit!(Name, "symbol")`, optionally preceded by doc comments,
/// generates `pub struct Name(f64)` with:
///
/// - `SYMBOL`, `new` and `value`,
/// - derived `Debug`, `Clone`, `Copy`, `Default`, `PartialEq`, `PartialOrd`,
/// - `Add` and `Sub` with `Name`, `Mul<f64>` and `Div<f64>`, all returning `Name`,
/// - `Display`, rendering as `<value> <symbol>`.
///
/// Conversions and cross-unit arithmetic are not generated; write them next
/// to the unit definitions.
macro_rules! define_unit {
    ($(#[$attr:meta])* $name:ident, $symbol:literal) => {
        $(#[$attr])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            #[doc = concat!("Symbol printed after the value, `", $symbol, "`.")]
            pub const SYMBOL: &'static str = $symbol;

            #[doc = concat!("Creates a quantity of `value` ", $symbol, ".")]
            #[must_use]
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            #[doc = concat!("Returns the numeric value in ", $symbol, ".")]
            #[must_use]
            pub const fn value(self) -> f64 {
                self.0
            }
        }

        impl ::std::ops::Add for $name {
            type Output = Self;

            fn add(self, rhs: Self) -> Self {
                Self(self.0 + rhs.0)
            }
        }

        impl ::std::ops::Sub for $name {
            type Output = Self;

            fn sub(self, rhs: Self) -> Self {
                Self(self.0 - rhs.0)
            }
        }

        impl ::std::ops::Mul<f64> for $name {
            type Output = Self;

            fn mul(self, rhs: f64) -> Self {
                Self(self.0 * rhs)
            }
        }

        impl ::std::ops::Div<f64> for $name {
            type Output = Self;

            fn div(self, rhs: f64) -> Self {
                Self(self.0 / rhs)
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                // Forward to `f64` so precision and other flags apply to the value.
                ::std::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", $symbol)
            }
        }
    };
}

pub(crate) use define_unit;
