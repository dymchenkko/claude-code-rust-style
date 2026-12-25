//! Internal helpers for defining units.

/// Defines a unit type wrapping an `f64`.
///
/// The generated type gets `new`, `value`, a `SYMBOL` constant, `+`/`-` with itself,
/// `*`/`/` by `f64`, comparisons, and a `Display` implementation that prints the value
/// followed by the symbol.
///
/// Adding a unit is a single invocation:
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
        #[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            #[doc = concat!("The symbol printed after the value, `", $symbol, "`.")]
            pub const SYMBOL: &'static str = $symbol;

            #[doc = concat!("Creates a quantity of `value` ", stringify!($name), ".")]
            #[must_use]
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            #[doc = concat!("Returns the numeric value in ", stringify!($name), ".")]
            #[must_use]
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
                // Forward to f64 so format options such as `{:.2}` apply to the number.
                ::core::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", Self::SYMBOL)
            }
        }
    };
}
