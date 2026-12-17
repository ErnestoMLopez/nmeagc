use super::aer::Aer;
use super::ecef::Ecef;
use super::ellipsoid::Ellipsoid;
use super::enu::Enu;
use super::lla::Lla;

/// A local East-North-Up frame anchored at a geodetic origin.
///
/// Geodetic coordinates converted through this frame are interpreted using the ellipsoid it was
/// created with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalFrame {
    ellipsoid: Ellipsoid,
    origin: Ecef,
    sin_latitude: f64,
    cos_latitude: f64,
    sin_longitude: f64,
    cos_longitude: f64,
}

impl LocalFrame {
    /// Creates a local frame at `origin` using the given ellipsoid.
    pub fn new(origin: Lla, ellipsoid: Ellipsoid) -> Self {
        let origin_ecef = origin.to_ecef(ellipsoid);
        let latitude = origin.latitude.to_radians();
        let longitude = origin.longitude.to_radians();

        Self {
            ellipsoid,
            origin: origin_ecef,
            sin_latitude: latitude.sin(),
            cos_latitude: latitude.cos(),
            sin_longitude: longitude.sin(),
            cos_longitude: longitude.cos(),
        }
    }

    /// Converts Earth-Centered, Earth-Fixed coordinates to local ENU.
    pub fn ecef_to_enu(&self, ecef: Ecef) -> Enu {
        let dx = ecef.x - self.origin.x;
        let dy = ecef.y - self.origin.y;
        let dz = ecef.z - self.origin.z;

        Enu::new(
            -self.sin_longitude * dx + self.cos_longitude * dy,
            -self.sin_latitude * self.cos_longitude * dx
                - self.sin_latitude * self.sin_longitude * dy
                + self.cos_latitude * dz,
            self.cos_latitude * self.cos_longitude * dx
                + self.cos_latitude * self.sin_longitude * dy
                + self.sin_latitude * dz,
        )
    }

    /// Converts local ENU coordinates to Earth-Centered, Earth-Fixed coordinates.
    pub fn enu_to_ecef(&self, enu: Enu) -> Ecef {
        let dx = -self.sin_longitude * enu.east
            - self.sin_latitude * self.cos_longitude * enu.north
            + self.cos_latitude * self.cos_longitude * enu.up;
        let dy = self.cos_longitude * enu.east - self.sin_latitude * self.sin_longitude * enu.north
            + self.cos_latitude * self.sin_longitude * enu.up;
        let dz = self.cos_latitude * enu.north + self.sin_latitude * enu.up;

        Ecef::new(self.origin.x + dx, self.origin.y + dy, self.origin.z + dz)
    }

    /// Converts geodetic coordinates to local ENU.
    pub fn lla_to_enu(&self, lla: Lla) -> Enu {
        self.ecef_to_enu(lla.to_ecef(self.ellipsoid))
    }

    /// Converts local ENU coordinates to geodetic coordinates.
    pub fn enu_to_lla(&self, enu: Enu) -> Lla {
        self.enu_to_ecef(enu).to_lla(self.ellipsoid)
    }

    /// Converts geodetic coordinates to azimuth/elevation/range.
    pub fn lla_to_aer(&self, lla: Lla) -> Aer {
        self.lla_to_enu(lla).to_aer()
    }

    /// Converts azimuth/elevation/range to geodetic coordinates.
    pub fn aer_to_lla(&self, aer: Aer) -> Lla {
        self.enu_to_lla(aer.to_enu())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_maps_to_zero_enu() {
        let origin = Lla::new(0.0, 0.0, 0.0);
        let frame = LocalFrame::new(origin, Ellipsoid::WGS84);
        let enu = frame.ecef_to_enu(origin.to_ecef(Ellipsoid::WGS84));

        assert!(enu.east.abs() < 1e-9);
        assert!(enu.north.abs() < 1e-9);
        assert!(enu.up.abs() < 1e-9);
    }

    #[test]
    fn ecef_axes_map_to_the_expected_enu_axes_at_the_equator() {
        let origin = Lla::new(0.0, 0.0, 0.0);
        let frame = LocalFrame::new(origin, Ellipsoid::WGS84);
        let origin_ecef = origin.to_ecef(Ellipsoid::WGS84);

        let east = frame.ecef_to_enu(Ecef::new(origin_ecef.x, origin_ecef.y + 1.0, origin_ecef.z));
        let north = frame.ecef_to_enu(Ecef::new(origin_ecef.x, origin_ecef.y, origin_ecef.z + 1.0));
        let up = frame.ecef_to_enu(Ecef::new(origin_ecef.x + 1.0, origin_ecef.y, origin_ecef.z));

        assert!((east.east - 1.0).abs() < 1e-9);
        assert!(east.north.abs() < 1e-9);
        assert!(east.up.abs() < 1e-9);
        assert!(north.east.abs() < 1e-9);
        assert!((north.north - 1.0).abs() < 1e-9);
        assert!(north.up.abs() < 1e-9);
        assert!(up.east.abs() < 1e-9);
        assert!(up.north.abs() < 1e-9);
        assert!((up.up - 1.0).abs() < 1e-9);
    }

    #[test]
    fn enu_coordinates_round_trip_through_ecef() {
        let frame = LocalFrame::new(Lla::new(45.0, 7.0, 250.0), Ellipsoid::WGS84);
        let enu = Enu::new(12.0, -34.0, 56.0);
        let round_trip = frame.ecef_to_enu(frame.enu_to_ecef(enu));

        assert!((round_trip.east - enu.east).abs() < 1e-9);
        assert!((round_trip.north - enu.north).abs() < 1e-9);
        assert!((round_trip.up - enu.up).abs() < 1e-9);
    }

    #[test]
    fn lla_coordinates_round_trip_through_enu() {
        let frame = LocalFrame::new(Lla::new(45.0, 7.0, 250.0), Ellipsoid::WGS84);
        let lla = Lla::new(45.001, 7.002, 300.0);
        let round_trip = frame.enu_to_lla(frame.lla_to_enu(lla));

        assert!((round_trip.latitude - lla.latitude).abs() < 1e-8);
        assert!((round_trip.longitude - lla.longitude).abs() < 1e-8);
        assert!((round_trip.height - lla.height).abs() < 1e-4);
    }

    #[test]
    fn lla_coordinates_round_trip_through_aer() {
        let frame = LocalFrame::new(Lla::new(45.0, 7.0, 250.0), Ellipsoid::WGS84);
        let lla = Lla::new(45.001, 7.002, 300.0);
        let round_trip = frame.aer_to_lla(frame.lla_to_aer(lla));

        assert!((round_trip.latitude - lla.latitude).abs() < 1e-8);
        assert!((round_trip.longitude - lla.longitude).abs() < 1e-8);
        assert!((round_trip.height - lla.height).abs() < 1e-4);
    }

    #[test]
    fn local_frame_uses_the_selected_ellipsoid() {
        let origin = Lla::new(45.0, 7.0, 250.0);
        let frame = LocalFrame::new(origin, Ellipsoid::PZ90);
        let round_trip = frame.enu_to_lla(frame.lla_to_enu(origin));

        assert!((round_trip.latitude - origin.latitude).abs() < 1e-8);
        assert!((round_trip.longitude - origin.longitude).abs() < 1e-8);
        assert!((round_trip.height - origin.height).abs() < 1e-4);
    }
}
