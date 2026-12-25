//! Shared definition of the operations every unit supports.

/// Defines a unit newtype over `f64` together with its standard operations.
///
/// The generated type gets `new`, `value`, `+`/`-` with itself, `*`/`/` by
/// `f64`, comparisons with itself, and a `Display` impl that prints the value
/// followed by `$symbol` (e.g. `3.5 m`). Operations that combine *different*
/// units (e.g. `Meters / Seconds`) and conversions are written by hand next to
/// the units they relate.
macro_rules! unit {
    ($(#[$meta:meta])* $name:ident, $symbol:literal) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            #[doc = concat!("The symbol printed after the value, `", $symbol, "`.")]
            pub const SYMBOL: &'static str = $symbol;

            #[doc = concat!("Creates a quantity of `value` ", stringify!($name), ".")]
            ///
            /// # Examples
            ///
            /// ```
            #[doc = concat!("let q = units::", stringify!($name), "::new(2.5);")]
            /// assert_eq!(q.value(), 2.5);
            /// ```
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
                // Delegate to `f64` so width/precision flags like `{:.2}` apply to the number.
                ::core::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", $symbol)
            }
        }
    };
}

pub(crate) use unit;
