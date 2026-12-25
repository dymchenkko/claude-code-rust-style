//! Internal macros used to define unit types.

/// Defines a unit type wrapping an [`f64`].
///
/// The generated type gets `new`, `value`, the common traits, `+`/`-` with
/// itself, `*`/`/` by an `f64`, and a [`Display`](core::fmt::Display)
/// implementation printing `"<value> <symbol>"`.
///
/// Adding a new unit is a single invocation:
///
/// ```ignore
/// define_unit! {
///     /// A length in meters.
///     Meters, "m", "meters"
/// }
/// ```
macro_rules! define_unit {
    (
        $(#[$meta:meta])*
        $name:ident, $symbol:literal, $plural:literal
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            /// The symbol used when displaying this unit.
            pub const SYMBOL: &'static str = $symbol;

            #[doc = concat!("Creates a value of `value` ", $plural, ".")]
            ///
            /// # Examples
            ///
            /// ```
            #[doc = concat!("let x = units::", stringify!($name), "::new(3.5);")]
            /// assert_eq!(x.value(), 3.5);
            /// ```
            #[must_use]
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            #[doc = concat!("Returns the raw number of ", $plural, ".")]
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
            /// Formats the value followed by the unit symbol, e.g. `3.5 m`.
            ///
            /// Formatting options such as precision apply to the number.
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                ::core::fmt::Display::fmt(&self.0, f)?;
                write!(f, " {}", Self::SYMBOL)
            }
        }
    };
}
