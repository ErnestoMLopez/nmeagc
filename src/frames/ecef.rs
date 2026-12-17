use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use super::ellipsoid::Ellipsoid;
use super::lla::Lla;

/// Earth-Centered, Earth-Fixed cartesian coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ecef {
    /// X coordinate [m].
    pub x: f64,
    /// Y coordinate [m].
    pub y: f64,
    /// Z coordinate [m].
    pub z: f64,
}

impl Ecef {
    /// Creates Earth-Centered, Earth-Fixed coordinates.
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Converts these coordinates to geodetic coordinates on the given ellipsoid.
    ///
    /// The conversion is performed using the Bowring method. The ECEF origin is reported as
    /// latitude/longitude zero with height `-b`.
    pub fn to_lla(self, ellipsoid: Ellipsoid) -> Lla {
        let a = ellipsoid.semi_major_axis();
        let b = ellipsoid.semi_minor_axis();
        let e2 = ellipsoid.eccentricity_squared();
        let p = self.x.hypot(self.y);
        let longitude = self.y.atan2(self.x);

        if p < f64::EPSILON {
            let latitude = if self.z > 0.0 {
                FRAC_PI_2
            } else if self.z < 0.0 {
                -FRAC_PI_2
            } else {
                0.0
            };

            return Lla::new(
                latitude.to_degrees(),
                longitude.to_degrees(),
                self.z.abs() - b,
            );
        }

        let ep2 = e2 / (1.0 - e2);
        let theta = (self.z * a).atan2(p * b);
        let latitude =
            (self.z + ep2 * b * theta.sin().powi(3)).atan2(p - e2 * a * theta.cos().powi(3));
        let sin_lat = latitude.sin();
        let n = a / (1.0 - e2 * sin_lat.powi(2)).sqrt();
        let height = if latitude.abs() < FRAC_PI_4 {
            p / latitude.cos() - n
        } else {
            self.z / sin_lat - n * (1.0 - e2)
        };

        Lla::new(latitude.to_degrees(), longitude.to_degrees(), height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frames::Ellipsoid;

    #[test]
    fn origin_is_below_the_ellipsoid() {
        let lla = Ecef::new(0.0, 0.0, 0.0).to_lla(Ellipsoid::WGS84);

        assert_eq!(lla.latitude, 0.0);
        assert_eq!(lla.longitude, 0.0);
        assert!((lla.height + Ellipsoid::WGS84.semi_minor_axis()).abs() < 1e-9);
    }

    #[test]
    fn equator_and_prime_meridian_map_to_zero_latitude_and_longitude() {
        let lla = Ecef::new(6_378_137.0, 0.0, 0.0).to_lla(Ellipsoid::WGS84);

        assert!(lla.latitude.abs() < 1e-9);
        assert!(lla.longitude.abs() < 1e-9);
        assert!(lla.height.abs() < 1e-9);
    }

    #[test]
    fn north_pole_maps_to_ninety_degrees_latitude() {
        let semi_minor_axis = Ellipsoid::WGS84.semi_minor_axis();
        let lla = Ecef::new(0.0, 0.0, semi_minor_axis).to_lla(Ellipsoid::WGS84);

        assert!((lla.latitude - 90.0).abs() < 1e-9);
        assert_eq!(lla.longitude, 0.0);
        assert!(lla.height.abs() < 1e-9);
    }

    #[test]
    fn near_pole_coordinates_round_trip() {
        let lla = Lla::new(89.999, 123.0, 100.0);
        let round_trip = lla.to_ecef(Ellipsoid::WGS84).to_lla(Ellipsoid::WGS84);

        assert!((round_trip.latitude - lla.latitude).abs() < 1e-8);
        assert!((round_trip.longitude - lla.longitude).abs() < 1e-8);
        assert!((round_trip.height - lla.height).abs() < 1e-4);
    }
}
