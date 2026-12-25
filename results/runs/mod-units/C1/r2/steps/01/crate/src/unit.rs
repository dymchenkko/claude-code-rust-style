//! The [`unit!`] macro, which defines a unit type and its common operations.

/// Defines a unit type wrapping an `f64`.
///
/// The generated type supports:
///
/// - `new(value)` and `value()`,
/// - `+` and `-` with the same unit,
/// - `==`, `<`, `>` (and the other comparisons) with the same unit,
/// - `* f64` and `/ f64`, giving the same unit,
/// - `Display`, printing the value followed by `symbol`, as in `3.5 m`.
///
/// Usage:
///
/// ```ignore
/// unit! {
///     /// A length in meters.
///     Meters, "m"
/// }
/// ```
macro_rules! unit {
    ($(#[$attr:meta])* $name:ident, $symbol:literal) => {
        $(#[$attr])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            /// The symbol used when printing this unit.
            pub const SYMBOL: &'static str = $symbol;

            /// Creates a quantity of `value` in this unit.
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            /// Returns the numeric value in this unit.
            pub const fn value(self) -> f64 {
                self.0
            }
        }

        impl ::core::ops::Add for $name {
            type Output = Self;

            fn add(self, rhs: Self) -> Self {
                Self(self.0 + rhs.0)
            }
        }

        impl ::core::ops::Sub for $name {
            type Output = Self;

            fn sub(self, rhs: Self) -> Self {
                Self(self.0 - rhs.0)
            }
        }

        impl ::core::ops::Mul<f64> for $name {
            type Output = Self;

            fn mul(self, rhs: f64) -> Self {
                Self(self.0 * rhs)
            }
        }

        impl ::core::ops::Div<f64> for $name {
            type Output = Self;

            fn div(self, rhs: f64) -> Self {
                Self(self.0 / rhs)
            }
        }

        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                // Forward formatting options such as precision to the value.
                ::core::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", Self::SYMBOL)
            }
        }
    };
}
