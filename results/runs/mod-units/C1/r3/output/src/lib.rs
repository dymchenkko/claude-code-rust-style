//! Units of measure.
//!
//! Each unit is a distinct newtype around `f64`, so quantities of different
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
//! # Adding a unit
//!
//! 1. Declare it with `define_unit!` in the module for its quantity (for
//!    example, `length.rs`), creating a new module if needed.
//! 2. Add any conversions (`From`) or cross-unit operators in that module.
//! 3. Re-export it from this file.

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

/// Checks that mixing different units is rejected at compile time.
///
/// Subtracting different units does not compile:
///
/// ```compile_fail
/// let _ = units::Meters::new(1.0) - units::Kilometers::new(1.0);
/// ```
///
/// Comparing different units does not compile:
///
/// ```compile_fail
/// let _ = units::Kilograms::new(1.0) == units::Newtons::new(1.0);
/// ```
///
/// ```compile_fail
/// let _ = units::Hours::new(1.0) < units::Seconds::new(1.0);
/// ```
///
/// Units cannot be added to a plain `f64`:
///
/// ```compile_fail
/// let _ = units::Meters::new(1.0) + 1.0;
/// ```
///
/// Units cannot be passed where a different unit is expected:
///
/// ```compile_fail
/// fn takes_meters(_: units::Meters) {}
/// takes_meters(units::Seconds::new(1.0));
/// ```
#[cfg(doctest)]
struct CompileFailTests;
