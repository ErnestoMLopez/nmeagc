use super::ecef::Ecef;
use super::ellipsoid::Ellipsoid;

/// Geodetic coordinates on a reference ellipsoid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lla {
    /// Geodetic latitude [º], north positive.
    pub latitude: f64,
    /// Geodetic longitude [º], east positive.
    pub longitude: f64,
    /// Ellipsoidal height [m].
    pub height: f64,
}

impl Lla {
    /// Creates geodetic coordinates.
    pub const fn new(latitude: f64, longitude: f64, height: f64) -> Self {
        Self {
            latitude,
            longitude,
            height,
        }
    }

    /// Converts these coordinates to Earth-Centered, Earth-Fixed coordinates.
    pub fn to_ecef(self, ellipsoid: Ellipsoid) -> Ecef {
        let a = ellipsoid.semi_major_axis();
        let e2 = ellipsoid.eccentricity_squared();

        let lat = self.latitude.to_radians();
        let lon = self.longitude.to_radians();
        let sin_lat = lat.sin();
        let cos_lat = lat.cos();
        let sin_lon = lon.sin();
        let cos_lon = lon.cos();
        let n = a / (1.0 - e2 * sin_lat.powi(2)).sqrt();

        Ecef::new(
            (n + self.height) * cos_lat * cos_lon,
            (n + self.height) * cos_lat * sin_lon,
            (n * (1.0 - e2) + self.height) * sin_lat,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frames::Ellipsoid;

    #[test]
    fn equator_and_prime_meridian_map_to_the_semi_major_axis() {
        let ecef = Lla::new(0.0, 0.0, 0.0).to_ecef(Ellipsoid::WGS84);

        assert!((ecef.x - 6_378_137.0).abs() < 1e-9);
        assert!(ecef.y.abs() < 1e-9);
        assert!(ecef.z.abs() < 1e-9);
    }

    #[test]
    fn height_is_added_along_the_ellipsoid_normal() {
        let ecef = Lla::new(0.0, 0.0, 100.0).to_ecef(Ellipsoid::WGS84);

        assert!((ecef.x - (6_378_137.0 + 100.0)).abs() < 1e-9);
        assert!(ecef.y.abs() < 1e-9);
        assert!(ecef.z.abs() < 1e-9);
    }

    #[test]
    fn north_pole_maps_to_the_semi_minor_axis() {
        let ecef = Lla::new(90.0, 0.0, 0.0).to_ecef(Ellipsoid::WGS84);

        assert!(ecef.x.abs() < 1e-6);
        assert!(ecef.y.abs() < 1e-6);
        assert!((ecef.z - Ellipsoid::WGS84.semi_minor_axis()).abs() < 1e-6);
    }

    #[test]
    fn coordinates_round_trip_through_ecef() {
        let ellipsoid = Ellipsoid::WGS84;

        for latitude in [-80.0, -45.0, 0.0, 45.0, 80.0] {
            for longitude in [-180.0, -90.0, 0.0, 90.0, 180.0] {
                for height in [0.0, 1_000.0] {
                    let lla = Lla::new(latitude, longitude, height);
                    let round_trip = lla.to_ecef(ellipsoid).to_lla(ellipsoid);

                    assert!((round_trip.latitude - latitude).abs() < 1e-8);
                    assert!((round_trip.longitude - longitude).abs() < 1e-8);
                    assert!((round_trip.height - height).abs() < 1e-4);
                }
            }
        }
    }

    #[test]
    fn coordinates_round_trip_on_another_ellipsoid() {
        let ellipsoid = Ellipsoid::PZ90;
        let lla = Lla::new(53.361_336_666_7, -6.505_62, 116.9);
        let round_trip = lla.to_ecef(ellipsoid).to_lla(ellipsoid);

        assert!((round_trip.latitude - lla.latitude).abs() < 1e-8);
        assert!((round_trip.longitude - lla.longitude).abs() < 1e-8);
        assert!((round_trip.height - lla.height).abs() < 1e-4);
    }
}
