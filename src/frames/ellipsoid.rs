/// A reference ellipsoid defined by its semi-major axis and flattening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipsoid {
    /// Semi-major axis
    a: f64,
    /// Flattening
    f: f64,
}

impl Ellipsoid {
    /// World Geodetic System 1984.
    pub const WGS84: Self = Self::new(6_378_137.0, 1.0 / 298.257_223_563);

    /// Geodetic Reference System 1980.
    pub const GRS80: Self = Self::new(6_378_137.0, 1.0 / 298.257_222_101);

    /// Parametry Zemli 1990.11 (PZ-90.11).
    pub const PZ90: Self = Self::new(6_378_136.0, 1.0 / 298.257_839_303);

    /// Creates an ellipsoid from its semi-major axis [m] and flattening.
    ///
    /// # Panics
    ///
    /// Panics if `semi_major_axis` is not positive or if `flattening` is outside `[0, 1)`.
    pub const fn new(a: f64, f: f64) -> Self {
        assert!(a > 0.0);
        assert!(f >= 0.0);
        assert!(f < 1.0);

        Self { a, f }
    }

    /// Returns the semi-major axis [m].
    pub const fn semi_major_axis(&self) -> f64 {
        self.a
    }

    /// Returns the flattening.
    pub const fn flattening(&self) -> f64 {
        self.f
    }

    /// Returns the semi-minor axis [m].
    pub fn semi_minor_axis(&self) -> f64 {
        self.a * (1.0 - self.f)
    }

    /// Returns the first eccentricity squared.
    pub fn eccentricity_squared(&self) -> f64 {
        self.f * (2.0 - self.f)
    }
}

impl Default for Ellipsoid {
    fn default() -> Self {
        Self::WGS84
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wgs84_derived_parameters_match_reference_values() {
        let ellipsoid = Ellipsoid::WGS84;

        assert!((ellipsoid.semi_minor_axis() - 6_356_752.314_245_179).abs() < 1e-6);
        assert!((ellipsoid.eccentricity_squared() - 0.006_694_379_990_141_316).abs() < 1e-15);
    }

    #[test]
    fn predefined_ellipsoids_expose_their_parameters() {
        assert_eq!(Ellipsoid::WGS84.semi_major_axis(), 6_378_137.0);
        assert_eq!(Ellipsoid::PZ90.semi_major_axis(), 6_378_136.0);
        assert_eq!(Ellipsoid::default(), Ellipsoid::WGS84);
    }
}
