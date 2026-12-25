//! Units of measure.
//!
//! Each unit is a distinct newtype over `f64`, so quantities of different
//! units cannot be mixed by accident:
//!
//! ```
//! use units::{Meters, Seconds, MetersPerSecond};
//!
//! let speed: MetersPerSecond = Meters::new(100.0) / Seconds::new(9.58);
//! assert!(speed > MetersPerSecond::new(10.0));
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
//! Every unit is available from the crate root (`units::Meters`), from its
//! quantity module (`units::length::Meters`), and from [`prelude`]
//! (`use units::prelude::*;`).
//!
//! # Adding a unit
//!
//! 1. Declare it with the `unit!` macro in the module for its quantity
//!    (or create a new module, e.g. `src/energy.rs`, and declare it in this file).
//! 2. Add it to the `pub use` list below so it is reachable from the root and
//!    the prelude.
//! 3. Implement any conversions (`From`) or cross-unit arithmetic next to it.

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

/// Glob-importable set of every unit: `use units::prelude::*;`
pub mod prelude {
    pub use crate::{Hours, Kilograms, Kilometers, Meters, MetersPerSecond, Newtons, Seconds};
}

// Compile-fail checks: mixing different units must be rejected.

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
/// let _ = units::Meters::new(1.0) + 1.0;
/// ```
///
/// ```compile_fail
/// let _: units::Meters = units::Meters::new(1.0) / units::Hours::new(1.0);
/// ```
///
/// Control case (must compile, guards against the checks above failing for an unrelated reason):
///
/// ```
/// let _ = units::Meters::new(1.0) + units::Meters::new(1.0);
/// ```
#[cfg(doctest)]
pub struct CompileFailTests;
