//! Internal macro that generates the common surface of every unit type.

/// Defines a unit newtype over `f64` together with its same-unit operations.
///
/// The generated type gets `new`, `value`, a `SYMBOL` constant, `Display`
/// (`<value> <symbol>`), `+`/`-` (and their assigning forms) with itself,
/// unary `-`, `* f64`, `/ f64`, and the derived comparison traits.
///
/// Cross-unit operations and conversions are not generated; write them by
/// hand next to the unit they produce.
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

            #[doc = concat!("Returns the raw number of ", stringify!($name), ".")]
            #[must_use]
            pub const fn value(self) -> f64 {
                self.0
            }
        }

        impl ::core::fmt::Display for $name {
            /// Formats as `<value> <symbol>`; precision and width flags apply to the value.
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(&self.0, f)?;
                f.write_str(" ")?;
                f.write_str($symbol)
            }
        }

        impl ::core::ops::Add for $name {
            type Output = Self;

            fn add(self, rhs: Self) -> Self {
                Self(self.0 + rhs.0)
            }
        }

        impl ::core::ops::AddAssign for $name {
            fn add_assign(&mut self, rhs: Self) {
                self.0 += rhs.0;
            }
        }

        impl ::core::ops::Sub for $name {
            type Output = Self;

            fn sub(self, rhs: Self) -> Self {
                Self(self.0 - rhs.0)
            }
        }

        impl ::core::ops::SubAssign for $name {
            fn sub_assign(&mut self, rhs: Self) {
                self.0 -= rhs.0;
            }
        }

        impl ::core::ops::Neg for $name {
            type Output = Self;

            fn neg(self) -> Self {
                Self(-self.0)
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

pub(crate) use unit;
