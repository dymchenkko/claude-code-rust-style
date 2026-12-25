/// Declares a unit type wrapping an `f64`.
///
/// Generates `new`, `value`, `Display` (`"<value> <symbol>"`), equality and
/// ordering, `+`/`-` with the same unit, and `*`/`/` by `f64`.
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
            /// The unit's symbol, as used when printing.
            pub const SYMBOL: &'static str = $symbol;

            /// Creates a quantity of this unit.
            #[must_use]
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            /// Returns the raw numeric value in this unit.
            #[must_use]
            pub const fn value(self) -> f64 {
                self.0
            }
        }

        impl ::core::fmt::Display for $name {
            /// Formats as `"<value> <symbol>"`; format options such as
            /// precision apply to the value (`{:.2}` gives `"3.50 m"`).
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

/// Implements `From` in both directions between two units, where
/// `1 $big == $factor $small`.
macro_rules! convert {
    ($big:ident = $factor:literal $small:ident) => {
        impl From<$big> for $small {
            fn from(v: $big) -> Self {
                $small::new(v.value() * $factor)
            }
        }

        impl From<$small> for $big {
            fn from(v: $small) -> Self {
                $big::new(v.value() / $factor)
            }
        }
    };
}
