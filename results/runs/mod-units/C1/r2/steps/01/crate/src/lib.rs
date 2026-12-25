//! Units of measure.
//!
//! Each unit is a distinct type wrapping an `f64`, so quantities of different
//! units cannot be mixed by accident:
//!
//! ```
//! use units::{Meters, MetersPerSecond, Seconds};
//!
//! let distance = Meters::new(100.0);
//! let time = Seconds::new(20.0);
//! let speed: MetersPerSecond = distance / time;
//! assert_eq!(speed, MetersPerSecond::new(5.0));
//! assert_eq!(speed.to_string(), "5 m/s");
//! ```
//!
//! Adding quantities of different units does not compile:
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//!
//! let _ = Meters::new(1.0) + Seconds::new(1.0);
//! ```
//!
//! Neither does comparing them:
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//!
//! let _ = Meters::new(1.0) == Seconds::new(1.0);
//! ```
//!
//! Neither does mixing a unit with a bare `f64`:
//!
//! ```compile_fail
//! use units::Meters;
//!
//! let _ = Meters::new(1.0) + 1.0;
//! ```
//!
//! # Adding a unit
//!
//! 1. Declare it with the `unit!` macro in the module for its quantity (for example
//!    `length.rs`), or in a new module if it is a new quantity.
//! 2. Add any conversions or cross-unit operations next to it.
//! 3. Re-export it below.

#[macro_use]
mod unit;

mod force;
mod length;
mod mass;
mod time;
mod velocity;

pub use force::Newtons;
pub use length::{Kilometers, Meters};
pub use mass::Kilograms;
pub use time::{Hours, Seconds};
pub use velocity::MetersPerSecond;
