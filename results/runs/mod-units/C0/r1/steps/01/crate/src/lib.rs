//! Units of measure.
//!
//! Each unit is a distinct type wrapping an `f64`, so quantities of different
//! units cannot be mixed by accident:
//!
//! ```
//! use units::{Meters, Seconds, MetersPerSecond, Kilometers};
//!
//! let d = Meters::new(100.0) + Kilometers::new(0.5).into();
//! let v: MetersPerSecond = d / Seconds::new(20.0);
//! assert_eq!(v, MetersPerSecond::new(30.0));
//! assert_eq!(v.to_string(), "30 m/s");
//! ```
//!
//! Adding different units does not compile:
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//! let _ = Meters::new(1.0) + Seconds::new(1.0);
//! ```
//!
//! Neither does comparing them, or mixing a unit with a bare `f64` in `+`:
//!
//! ```compile_fail
//! use units::{Meters, Seconds};
//! let _ = Meters::new(1.0) == Seconds::new(1.0);
//! ```
//!
//! ```compile_fail
//! use units::Meters;
//! let _ = Meters::new(1.0) + 1.0;
//! ```
//!
//! # Adding a unit
//!
//! 1. Declare it with `unit! { /// docs \n Name, "symbol" }` in the module for its
//!    dimension (create a new module if needed and add it below).
//! 2. Add same-dimension conversions with `convert!(Big = factor Small)`.
//! 3. Implement any cross-unit arithmetic (like `Meters / Seconds`) next to the
//!    resulting unit.
//! 4. Re-export it from the crate root and from [`prelude`].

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

/// Every unit type, for glob import: `use units::prelude::*;`
pub mod prelude {
    pub use crate::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};
}
