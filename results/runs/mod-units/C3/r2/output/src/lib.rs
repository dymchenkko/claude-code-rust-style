//! Strongly typed units of measure.
//!
//! Each unit is its own type wrapping an `f64`, so the compiler rejects
//! physically meaningless arithmetic such as adding a length to a duration.
//! All unit types are available directly from the crate root:
//!
//! ```
//! use units::{Hours, Kilometers, Meters, MetersPerSecond, Seconds};
//!
//! let distance = Meters::from(Kilometers::new(1.5)) + Meters::new(500.0);
//! let time = Seconds::from(Hours::new(0.5));
//! let speed: MetersPerSecond = distance / time;
//!
//! assert_eq!(distance.to_string(), "2000 m");
//! assert!(speed > MetersPerSecond::new(1.0));
//! assert!((speed * time - distance).value().abs() < 1e-9);
//! ```
//!
//! # Supported operations
//!
//! Every unit supports:
//!
//! - `new(f64)` and `value()` to enter and leave the typed world,
//! - `+` and `-` with the same unit,
//! - `*` and `/` by a plain `f64`, keeping the unit,
//! - `==`, `<`, `>` (and the other comparisons) with the same unit,
//! - `Display`, printing the value followed by the unit symbol, e.g. `3.5 m`.
//!   Formatting flags apply to the number, so `{:.1}` prints `3.5 m`.
//!
//! Cross-unit operations:
//!
//! - [`Meters`] `/` [`Seconds`] gives [`MetersPerSecond`],
//! - [`MetersPerSecond`] `*` [`Seconds`] gives [`Meters`],
//! - `From` converts between [`Kilometers`] and [`Meters`], and between
//!   [`Hours`] and [`Seconds`], in both directions.
//!
//! Mixing different units does not compile:
//!
//! ```compile_fail,E0308
//! use units::{Meters, Seconds};
//!
//! let _ = Meters::new(1.0) + Seconds::new(1.0);
//! ```
//!
//! ```compile_fail,E0308
//! use units::{Kilometers, Meters};
//!
//! // Convert explicitly with `Meters::from` instead.
//! let _ = Meters::new(1.0) + Kilometers::new(1.0);
//! ```
//!
//! ```compile_fail,E0308
//! use units::{Meters, Seconds};
//!
//! let _ = Meters::new(1.0) == Seconds::new(1.0);
//! ```
//!
//! # Floating point semantics
//!
//! Values follow `f64` semantics: `NaN` compares unequal to everything,
//! division by zero yields infinity, and conversions may introduce rounding.

mod force;
mod length;
mod mass;
mod time;
mod unit;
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
