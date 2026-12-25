//! Macros for defining units.

/// Defines a unit as a newtype around `f64`.
///
/// The generated type supports construction with `new`, access with `value`,
/// addition and subtraction with itself, multiplication and division by
/// `f64`, comparison with itself, and display with the given symbol.
///
/// ```text
/// define_unit!(
///     /// A length in meters.
///     Meters,
///     "m"
/// );
/// ```
macro_rules! define_unit {
    ($(#[$attr:meta])* $name:ident, $symbol:literal) => {
        $(#[$attr])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            /// The symbol used when displaying this unit.
            pub const SYMBOL: &'static str = $symbol;

            /// Creates a quantity with the given value in this unit.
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
            /// Formats the value followed by the unit symbol, such as
            /// `3.5 m`. Format options like precision apply to the value.
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", Self::SYMBOL)
            }
        }
    };
}

pub(crate) use define_unit;
