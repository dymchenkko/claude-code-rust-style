//! Units of measure.
//!
//! Each unit is a distinct type wrapping an `f64`, so quantities in different
//! units cannot be mixed by accident. All units are available from the crate
//! root:
//!
//! ```
//! use units::{Meters, MetersPerSecond, Seconds};
//!
//! let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(9.58);
//! assert!(speed > MetersPerSecond::new(10.0));
//! assert_eq!(Meters::new(3.5).to_string(), "3.5 m");
//! ```
//!
//! Combining different units without a defined relationship does not compile:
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
//! let _ = Meters::new(1.0) - Kilometers::new(1.0);
//! ```
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//!
//! let _ = Meters::new(1.0) == Seconds::new(1.0);
//! ```
//!
//! ```compile_fail
//! use units::{Kilograms, Newtons};
//!
//! let _ = Kilograms::new(1.0) < Newtons::new(1.0);
//! ```
//!
//! ```compile_fail
//! use units::Meters;
//!
//! let _ = Meters::new(1.0) + 1.0;
//! ```
//!
//! # Adding a unit
//!
//! Invoke `define_unit!` in the module for the unit's quantity (or a new
//! module), add any conversions or cross-unit operations next to it, and
//! re-export the type below.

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
