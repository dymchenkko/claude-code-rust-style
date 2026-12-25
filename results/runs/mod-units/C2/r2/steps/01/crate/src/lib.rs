//! Strongly typed units of measure.
//!
//! Each unit is a distinct newtype around an [`f64`], so the compiler rejects code that
//! mixes up quantities, for example adding a distance to a duration. Units support
//! arithmetic with themselves, scaling by plain numbers, comparison, and printing with
//! their symbol.
//!
//! # Examples
//!
//! ```
//! use units::{Kilometers, Meters, MetersPerSecond, Seconds};
//!
//! let distance = Meters::from(Kilometers::new(1.5)) + Meters::new(500.0);
//! let speed: MetersPerSecond = distance / Seconds::new(100.0);
//!
//! assert_eq!(speed, MetersPerSecond::new(20.0));
//! assert_eq!(speed.to_string(), "20 m/s");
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
//! # Organization
//!
//! Units are grouped by physical quantity into modules such as [`length`] and [`time`].
//! Every unit is also re-exported from the crate root, so `units::Meters` and
//! `units::length::Meters` name the same type.

#[macro_use]
mod macros;

pub mod force;
pub mod length;
pub mod mass;
pub mod time;
pub mod velocity;

pub use force::Newtons;
pub use length::{Kilometers, Meters};
pub use mass::Kilograms;
pub use time::{Hours, Seconds};
pub use velocity::MetersPerSecond;
