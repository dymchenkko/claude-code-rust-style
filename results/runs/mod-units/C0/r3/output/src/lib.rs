//! Units of measure.
//!
//! Each unit is a distinct newtype over `f64`, so quantities of different units
//! cannot be mixed by accident:
//!
//! ```
//! use units::{Meters, Seconds, MetersPerSecond};
//!
//! let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(20.0);
//! assert_eq!(speed, MetersPerSecond::new(5.0));
//! assert_eq!(speed.to_string(), "5 m/s");
//! ```
//!
//! Adding two different units does not compile:
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//!
//! let _ = Meters::new(1.0) + Seconds::new(1.0);
//! ```
//!
//! Neither does mixing a unit with a bare `f64`, comparing different units,
//! or adding units of the same quantity without converting first:
//!
//! ```compile_fail
//! let _ = units::Meters::new(1.0) + 1.0;
//! ```
//!
//! ```compile_fail
//! let _ = units::Kilograms::new(1.0) == units::Newtons::new(1.0);
//! ```
//!
//! ```compile_fail
//! let _ = units::Meters::new(1.0) + units::Kilometers::new(1.0);
//! ```
//!
//! ```
//! use units::{Kilometers, Meters};
//!
//! let total = Meters::new(1.0) + Meters::from(Kilometers::new(1.0));
//! assert_eq!(total, Meters::new(1001.0));
//! ```
//!
//! # Adding a new unit
//!
//! 1. Declare it with `unit!` (see `src/macros.rs`) in the module for its quantity under
//!    `src/units/` (create a new module there for a new quantity).
//! 2. Add any conversions or cross-unit operations next to it.
//! 3. Re-export it from `src/units/mod.rs`; it is then available at the crate
//!    root and in [`prelude`].

#[macro_use]
mod macros;

mod units;

pub use units::*;

/// Glob-importable set of every unit: `use units::prelude::*;`
pub mod prelude {
    pub use crate::units::*;
}
