//! The [`unit!`] macro that generates a unit type and its standard operations.

/// Defines a unit type wrapping an `f64`.
///
/// The generated type gets `new`, `value`, a `SYMBOL` constant, `Display`
/// (`"<value> <symbol>"`), comparison with itself, `+`/`-` with itself and
/// `*`/`/` by `f64`.
///
/// ```ignore
/// unit! {
///     /// A length in meters.
///     Meters, "m"
/// }
/// ```
macro_rules! unit {
    ($(#[$meta:meta])* $name:ident, $symbol:literal) => {
        $(#[$meta])*
        ///
        /// # Examples
        ///
        /// ```
        #[doc = concat!("use units::", stringify!($name), ";")]
        ///
        #[doc = concat!("let a = ", stringify!($name), "::new(1.5);")]
        #[doc = concat!("let b = ", stringify!($name), "::new(2.0);")]
        ///
        #[doc = concat!("assert_eq!(a + b, ", stringify!($name), "::new(3.5));")]
        /// assert_eq!((a * 2.0).value(), 3.0);
        #[doc = concat!("assert_eq!(b.to_string(), \"2 ", $symbol, "\");")]
        /// ```
        #[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            #[doc = concat!("The symbol used when printing this unit: `", $symbol, "`.")]
            pub const SYMBOL: &'static str = $symbol;

            #[doc = concat!("Creates a quantity of `value` ", stringify!($name), ".")]
            #[must_use]
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            #[doc = concat!("Returns the raw number of ", stringify!($name), ".")]
            #[must_use]
            pub const fn value(self) -> f64 {
                self.0
            }
        }

        impl ::core::fmt::Display for $name {
            /// Formats as `"<value> <symbol>"`; format options such as
            /// precision apply to the numeric value.
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(&self.0, f)?;
                f.write_str(" ")?;
                f.write_str(Self::SYMBOL)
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
    };
}

/// Implements `From` in both directions between two units of the same
/// quantity, where `1 $larger == $factor $smaller`.
macro_rules! scale_conversion {
    ($larger:ident, $smaller:ident, $factor:expr) => {
        impl ::core::convert::From<$larger> for $smaller {
            fn from(value: $larger) -> Self {
                Self::new(value.value() * $factor)
            }
        }

        impl ::core::convert::From<$smaller> for $larger {
            fn from(value: $smaller) -> Self {
                Self::new(value.value() / $factor)
            }
        }
    };
}

pub(crate) use scale_conversion;
pub(crate) use unit;
