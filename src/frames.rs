//! Conversions between geodetic, Earth-fixed, and local reference frames.
//!
//! Angles are expressed in degrees at the public API boundary and linear quantities in metres.
//! Changing the ellipsoid changes the geodetic model used for the conversion; it does not perform
//! a datum transformation.

pub mod format;

mod aer;
mod ecef;
mod ellipsoid;
mod enu;
mod lla;
mod local;

pub use aer::Aer;
pub use ecef::Ecef;
pub use ellipsoid::Ellipsoid;
pub use enu::Enu;
pub use format::{AngleStyle, LatLonFormat, format_latitude, format_longitude};
pub use lla::Lla;
pub use local::LocalFrame;
