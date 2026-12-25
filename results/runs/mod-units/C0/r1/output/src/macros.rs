//! The [`unit!`] macro, which generates a unit type and its same-unit operations.

/// Defines a unit-of-measure newtype over `f64`.
///
/// ```text
/// unit! {
///     /// Documentation for the unit.
///     Meters, "m"
/// }
/// ```
///
/// The generated type gets:
/// - `new(f64)`, `value(self) -> f64` and the `SYMBOL` constant
/// - `Debug`, `Clone`, `Copy`, `Default`, `PartialEq`, `PartialOrd`
/// - `+`, `-` (and `+=`, `-=`) with the same unit, and unary `-`
/// - `* f64`, `/ f64` (and `*=`, `/=`) giving the same unit
/// - `Display`, printing the value followed by the symbol (e.g. `3.5 m`)
macro_rules! unit {
    ($(#[$meta:meta])* $name:ident, $symbol:literal) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            #[doc = concat!("The symbol printed after the value: `", $symbol, "`.")]
            pub const SYMBOL: &'static str = $symbol;

            #[doc = concat!("Creates a quantity of `value` ", $symbol, ".")]
            #[inline]
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            #[doc = concat!("Returns the raw numeric value, in ", $symbol, ".")]
            #[inline]
            pub const fn value(self) -> f64 {
                self.0
            }
        }

        impl ::core::ops::Add for $name {
            type Output = Self;
            #[inline]
            fn add(self, rhs: Self) -> Self {
                Self(self.0 + rhs.0)
            }
        }

        impl ::core::ops::Sub for $name {
            type Output = Self;
            #[inline]
            fn sub(self, rhs: Self) -> Self {
                Self(self.0 - rhs.0)
            }
        }

        impl ::core::ops::AddAssign for $name {
            #[inline]
            fn add_assign(&mut self, rhs: Self) {
                self.0 += rhs.0;
            }
        }

        impl ::core::ops::SubAssign for $name {
            #[inline]
            fn sub_assign(&mut self, rhs: Self) {
                self.0 -= rhs.0;
            }
        }

        impl ::core::ops::Neg for $name {
            type Output = Self;
            #[inline]
            fn neg(self) -> Self {
                Self(-self.0)
            }
        }

        impl ::core::ops::Mul<f64> for $name {
            type Output = Self;
            #[inline]
            fn mul(self, rhs: f64) -> Self {
                Self(self.0 * rhs)
            }
        }

        impl ::core::ops::Div<f64> for $name {
            type Output = Self;
            #[inline]
            fn div(self, rhs: f64) -> Self {
                Self(self.0 / rhs)
            }
        }

        impl ::core::ops::MulAssign<f64> for $name {
            #[inline]
            fn mul_assign(&mut self, rhs: f64) {
                self.0 *= rhs;
            }
        }

        impl ::core::ops::DivAssign<f64> for $name {
            #[inline]
            fn div_assign(&mut self, rhs: f64) {
                self.0 /= rhs;
            }
        }

        impl ::core::fmt::Display for $name {
            /// Prints the value (honouring width/precision flags) followed by the symbol.
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", $symbol)
            }
        }
    };
}

/// Implements `From` in both directions between two units of the same dimension,
/// where one `$big` equals `$factor` `$small`.
macro_rules! convert {
    ($big:ident = $factor:literal $small:ident) => {
        impl From<$big> for $small {
            #[inline]
            fn from(q: $big) -> Self {
                Self::new(q.value() * $factor)
            }
        }

        impl From<$small> for $big {
            #[inline]
            fn from(q: $small) -> Self {
                Self::new(q.value() / $factor)
            }
        }
    };
}
