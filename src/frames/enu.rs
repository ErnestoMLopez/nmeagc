use super::aer::Aer;

/// Local East-North-Up coordinates relative to a [`LocalFrame`](crate::frames::LocalFrame).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Enu {
    /// East component [m].
    pub east: f64,
    /// North component [m].
    pub north: f64,
    /// Up component [m].
    pub up: f64,
}

impl Enu {
    /// Creates local East-North-Up coordinates.
    pub const fn new(east: f64, north: f64, up: f64) -> Self {
        Self { east, north, up }
    }

    /// Converts these coordinates to azimuth/elevation/range.
    pub fn to_aer(self) -> Aer {
        let horizontal = self.east.hypot(self.north);
        let range = horizontal.hypot(self.up);
        let azimuth = self.east.atan2(self.north).to_degrees().rem_euclid(360.0);
        let elevation = self.up.atan2(horizontal).to_degrees();

        Aer::new(azimuth, elevation, range)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cardinal_directions_have_the_expected_azimuth() {
        assert!(Enu::new(0.0, 10.0, 0.0).to_aer().azimuth.abs() < 1e-9);
        assert!((Enu::new(10.0, 0.0, 0.0).to_aer().azimuth - 90.0).abs() < 1e-9);
        assert!((Enu::new(0.0, -10.0, 0.0).to_aer().azimuth - 180.0).abs() < 1e-9);
        assert!((Enu::new(-10.0, 0.0, 0.0).to_aer().azimuth - 270.0).abs() < 1e-9);
    }

    #[test]
    fn zenith_has_ninety_degrees_elevation() {
        let aer = Enu::new(0.0, 0.0, 10.0).to_aer();

        assert!(aer.azimuth.abs() < 1e-9);
        assert!((aer.elevation - 90.0).abs() < 1e-9);
        assert!((aer.range - 10.0).abs() < 1e-9);
    }

    #[test]
    fn range_is_the_slant_distance() {
        let aer = Enu::new(3.0, 4.0, 0.0).to_aer();

        assert!((aer.range - 5.0).abs() < 1e-9);
    }

    #[test]
    fn zero_vector_maps_to_zero_angles_and_range() {
        let aer = Enu::new(0.0, 0.0, 0.0).to_aer();

        assert_eq!(aer.azimuth, 0.0);
        assert_eq!(aer.elevation, 0.0);
        assert_eq!(aer.range, 0.0);
    }
}
