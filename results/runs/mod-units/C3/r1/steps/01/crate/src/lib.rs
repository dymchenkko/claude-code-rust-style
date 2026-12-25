//! Strongly typed units of measure for physics code.
//!
//! Every unit is its own type wrapping an `f64`, so the compiler rejects
//! code that mixes up quantities, such as adding a distance to a duration.
//! All units are available directly from the crate root:
//!
//! ```
//! use units::{Kilometers, Meters, MetersPerSecond, Seconds};
//!
//! let distance = Meters::from(Kilometers::new(1.5));
//! let speed: MetersPerSecond = distance / Seconds::new(60.0);
//!
//! assert_eq!(speed, MetersPerSecond::new(25.0));
//! assert_eq!(speed.to_string(), "25 m/s");
//! ```
//!
//! # Operations
//!
//! Every unit supports:
//!
//! - construction with `new(f64)` and extraction with `value()`,
//! - `+` and `-` with the same unit,
//! - `*` and `/` by a plain `f64` scale factor, keeping the unit,
//! - comparison (`==`, `<`, `>`, ...) with the same unit,
//! - printing via [`Display`](std::fmt::Display) as the value followed by
//!   the unit symbol, e.g. `3.5 m`. Format options such as precision apply
//!   to the value: `format!("{:.1}", Meters::new(2.25))` gives `2.2 m`.
//!
//! Some units combine into others:
//!
//! - [`Meters`] `/` [`Seconds`] gives [`MetersPerSecond`],
//! - [`MetersPerSecond`] `*` [`Seconds`] gives [`Meters`].
//!
//! Units of the same dimension convert with [`From`]:
//! [`Kilometers`] ↔ [`Meters`] and [`Hours`] ↔ [`Seconds`].
//!
//! # Type safety
//!
//! Combining different units without a defined meaning does not compile:
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//!
//! let nonsense = Meters::new(1.0) + Seconds::new(1.0);
//! ```

mod macros;

mod force;
mod length;
mod mass;
mod speed;
mod time;

#[doc(inline)]
pub use force::Newtons;
#[doc(inline)]
pub use length::{Kilometers, Meters};
#[doc(inline)]
pub use mass::Kilograms;
#[doc(inline)]
pub use speed::MetersPerSecond;
#[doc(inline)]
pub use time::{Hours, Seconds};
