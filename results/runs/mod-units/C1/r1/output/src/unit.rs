//! The `define_unit!` macro, which generates a unit-of-measure type.

/// Defines a unit-of-measure newtype around `f64`.
///
/// The generated type has `new` and `value`, supports `+` and `-` with
/// itself, `*` and `/` by `f64`, equality and ordering with itself, and
/// prints as the value followed by `symbol` (for example `3.5 m`).
///
/// Adding a unit takes one invocation:
///
/// ```ignore
/// define_unit! {
///     /// A length in meters.
///     Meters, "m"
/// }
/// ```
macro_rules! define_unit {
    ($(#[$attr:meta])* $name:ident, $symbol:literal) => {
        $(#[$attr])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            /// The symbol printed after the value.
            pub const SYMBOL: &'static str = $symbol;

            /// Creates a quantity of `value` in this unit.
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            /// Returns the raw number in this unit.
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
                // Forward to `f64` so that format options like `{:.2}` apply.
                ::core::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", Self::SYMBOL)
            }
        }
    };
}

pub(crate) use define_unit;
