/// Defines a unit type wrapping an `f64`, with the operations common to all units:
///
/// - `new` / `value`
/// - `+` and `-` with the same unit
/// - `==`, `<`, `>` (via `PartialEq` / `PartialOrd`) with the same unit
/// - `* f64` and `/ f64`, yielding the same unit
/// - `Display` as `<value> <symbol>` (formatting flags such as `{:.2}` apply to the value)
///
/// ```ignore
/// unit! {
///     /// Length in meters.
///     Meters, "m"
/// }
/// ```
macro_rules! unit {
    ($(#[$attr:meta])* $name:ident, $symbol:literal) => {
        $(#[$attr])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            /// The unit's symbol, as used when printing.
            pub const SYMBOL: &'static str = $symbol;

            /// Creates a quantity of this unit.
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            /// Returns the raw numeric value in this unit.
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
                ::core::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", Self::SYMBOL)
            }
        }
    };
}
