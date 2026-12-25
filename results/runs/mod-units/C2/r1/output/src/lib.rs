//! Strongly typed units of measure.
//!
//! Each unit is a distinct type wrapping an `f64`, so the compiler rejects
//! code that mixes up quantities, such as adding a length to a duration.
//! All unit types are available directly from the crate root.
//!
//! # Examples
//!
//! ```
//! use units::{Hours, Kilometers, Meters, MetersPerSecond, Seconds};
//!
//! let distance = Meters::from(Kilometers::new(1.5)) + Meters::new(500.0);
//! let time = Seconds::new(100.0);
//!
//! let speed: MetersPerSecond = distance / time;
//! assert_eq!(speed, MetersPerSecond::new(20.0));
//! assert_eq!(speed.to_string(), "20 m/s");
//!
//! let travelled: Meters = speed * Seconds::from(Hours::new(0.5));
//! assert_eq!(travelled.to_string(), "36000 m");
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
//! ```compile_fail
//! use units::{Kilometers, Meters};
//!
//! let _ = Meters::new(1.0) == Kilometers::new(1.0);
//! ```
//!
//! ```compile_fail
//! use units::Meters;
//!
//! let _: f64 = Meters::new(1.0) + 1.0;
//! ```
//!
//! # Adding a unit
//!
//! Declare it with the internal `unit!` macro in the module for its quantity
//! (or a new module), add `From` conversions with `scale_conversion!` where
//! useful, and re-export it below.

mod macros;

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
