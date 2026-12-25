//! Strongly typed units of measure.
//!
//! Physics code that passes plain [`f64`]s around makes it easy to add a
//! distance to a duration, or to hand kilometers to a function expecting
//! meters. This crate wraps each quantity in its own type so that such
//! mistakes are caught by the compiler.
//!
//! Every unit is available directly from the crate root, for example
//! [`units::Meters`](crate::Meters).
//!
//! # Examples
//!
//! ```
//! use units::{Kilometers, Meters, MetersPerSecond, Seconds};
//!
//! let distance = Meters::from(Kilometers::new(1.5));
//! let speed: MetersPerSecond = distance / Seconds::new(300.0);
//!
//! assert_eq!(speed, MetersPerSecond::new(5.0));
//! assert_eq!(speed.to_string(), "5 m/s");
//! ```
//!
//! Mixing different units does not compile:
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//!
//! let _ = Meters::new(1.0) + Seconds::new(1.0);
//! ```
//!
//! # Supported operations
//!
//! Every unit supports:
//!
//! - construction with `new` and extraction with `value`,
//! - `+` and `-` with the same unit,
//! - `==`, `<`, `>` (and the other comparison operators) with the same unit,
//! - `*` and `/` by an [`f64`] scalar, yielding the same unit,
//! - [`Display`](core::fmt::Display), printing the value followed by the
//!   unit symbol, e.g. `3.5 m`.

#[macro_use]
mod macros;

mod force;
mod length;
mod mass;
mod time;
mod velocity;

#[doc(inline)]
pub use force::Newtons;
#[doc(inline)]
pub use length::{Kilometers, Meters};
#[doc(inline)]
pub use mass::Kilograms;
#[doc(inline)]
pub use time::{Hours, Seconds};
#[doc(inline)]
pub use velocity::MetersPerSecond;

/// Compile-time checks that different units cannot be mixed.
///
/// ```compile_fail
/// let _ = units::Meters::new(1.0) + units::Seconds::new(1.0);
/// ```
///
/// ```compile_fail
/// let _ = units::Meters::new(1.0) - units::Kilometers::new(1.0);
/// ```
///
/// ```compile_fail
/// let _ = units::Kilograms::new(1.0) == units::Newtons::new(1.0);
/// ```
///
/// ```compile_fail
/// let _ = units::Hours::new(1.0) < units::Seconds::new(1.0);
/// ```
///
/// ```compile_fail
/// let _ = units::Meters::new(1.0) * units::Meters::new(1.0);
/// ```
///
/// ```compile_fail
/// let _: f64 = units::Meters::new(1.0);
/// ```
#[cfg(doctest)]
struct MixingUnitsDoesNotCompile;
