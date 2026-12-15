use super::enu::Enu;

/// Topocentric azimuth/elevation/range coordinates relative to a local frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aer {
    /// Azimuth [º], clockwise from north.
    pub azimuth: f64,
    /// Elevation [º], above the horizon.
    pub elevation: f64,
    /// Slant range [m].
    pub range: f64,
}

impl Aer {
    /// Creates topocentric azimuth/elevation/range coordinates.
    pub const fn new(azimuth: f64, elevation: f64, range: f64) -> Self {
        Self {
            azimuth,
            elevation,
            range,
        }
    }

    /// Converts these coordinates to local East-North-Up coordinates.
    pub fn to_enu(self) -> Enu {
        let azimuth = self.azimuth.to_radians();
        let elevation = self.elevation.to_radians();
        let horizontal = self.range * elevation.cos();

        Enu::new(
            horizontal * azimuth.sin(),
            horizontal * azimuth.cos(),
            self.range * elevation.sin(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cardinal_directions_map_to_the_expected_enu_axes() {
        let north = Aer::new(0.0, 0.0, 10.0).to_enu();
        assert!(north.east.abs() < 1e-9);
        assert!((north.north - 10.0).abs() < 1e-9);
        assert!(north.up.abs() < 1e-9);

        let east = Aer::new(90.0, 0.0, 10.0).to_enu();
        assert!((east.east - 10.0).abs() < 1e-9);
        assert!(east.north.abs() < 1e-9);
        assert!(east.up.abs() < 1e-9);

        let zenith = Aer::new(0.0, 90.0, 10.0).to_enu();
        assert!(zenith.east.abs() < 1e-9);
        assert!(zenith.north.abs() < 1e-9);
        assert!((zenith.up - 10.0).abs() < 1e-9);
    }

    #[test]
    fn coordinates_round_trip_through_enu() {
        for azimuth in [0.0, 45.0, 180.0, 270.0, 359.0] {
            for elevation in [-45.0, 0.0, 45.0, 90.0] {
                let aer = Aer::new(azimuth, elevation, 1_000.0);
                let round_trip = aer.to_enu().to_aer();

                assert!((round_trip.azimuth - azimuth).abs() < 1e-9);
                assert!((round_trip.elevation - elevation).abs() < 1e-9);
                assert!((round_trip.range - aer.range).abs() < 1e-9);
            }
        }
    }
}
