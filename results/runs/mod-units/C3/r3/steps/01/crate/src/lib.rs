//! Strongly typed units of measure for physics code.
//!
//! Each unit is a distinct `Copy` newtype over `f64`, so the compiler rejects
//! code that mixes quantities of different units, such as adding meters to
//! seconds or passing a mass where a force is expected.
//!
//! All unit types live at the crate root:
//!
//! | Type                | Quantity | Symbol |
//! | ------------------- | -------- | ------ |
//! | [`Meters`]          | length   | `m`    |
//! | [`Kilometers`]      | length   | `km`   |
//! | [`Seconds`]         | time     | `s`    |
//! | [`Hours`]           | time     | `h`    |
//! | [`MetersPerSecond`] | velocity | `m/s`  |
//! | [`Kilograms`]       | mass     | `kg`   |
//! | [`Newtons`]         | force    | `N`    |
//!
//! # Operations
//!
//! Every unit supports:
//!
//! - construction with `new(f64)` and extraction with `value()`,
//! - `+` and `-` (and `+=`, `-=`) with the same unit, and unary `-`,
//! - `* f64` and `/ f64`, which keep the unit,
//! - `==`, `<`, `>` (and the rest of [`PartialOrd`]) with the same unit,
//! - [`Display`](core::fmt::Display) as `<value> <symbol>`, e.g. `3.5 m`.
//!   Formatting flags such as precision apply to the value: `{:.1}` prints `3.5 m`.
//!
//! Cross-unit operations:
//!
//! - `Meters / Seconds` gives [`MetersPerSecond`],
//! - `MetersPerSecond * Seconds` (either order) gives [`Meters`].
//!
//! Conversions via [`From`] exist between [`Kilometers`] and [`Meters`], and
//! between [`Hours`] and [`Seconds`]. Comparing quantities of different units
//! requires converting one of them first.
//!
//! Comparison follows `f64` semantics: units are [`PartialEq`] and
//! [`PartialOrd`] but not `Eq` or `Ord`, since a `NaN` value is not equal to
//! itself.
//!
//! # Examples
//!
//! ```
//! use units::{Hours, Kilometers, Meters, MetersPerSecond, Seconds};
//!
//! let distance = Meters::from(Kilometers::new(36.0));
//! let duration = Seconds::from(Hours::new(1.0));
//!
//! let speed = distance / duration;
//! assert_eq!(speed, MetersPerSecond::new(10.0));
//! assert_eq!(speed.to_string(), "10 m/s");
//!
//! let covered = speed * Seconds::new(30.0);
//! assert!(covered < Meters::new(500.0));
//! ```
//!
//! # Type safety
//!
//! Mixing different units does not compile:
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//!
//! let _ = Meters::new(1.0) + Seconds::new(1.0);
//! ```
//!
//! ```compile_fail
//! use units::{Kilometers, Meters};
//!
//! // Must convert first: `Meters::from(Kilometers::new(1.0))`.
//! let _ = Meters::new(1.0) - Kilometers::new(1.0);
//! ```
//!
//! ```compile_fail
//! use units::{Kilograms, Newtons};
//!
//! let _ = Kilograms::new(1.0) == Newtons::new(1.0);
//! ```
//!
//! Neither is a plain `f64` accepted where a unit is expected:
//!
//! ```compile_fail
//! use units::Meters;
//!
//! let _ = Meters::new(1.0) + 2.0;
//! ```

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
