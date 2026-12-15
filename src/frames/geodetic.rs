use std::fmt;

use super::format::LatLonFormat;
use super::lla::Lla;

/// Geodetic latitude [degrees], north positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Latitude(f64);

impl Latitude {
    /// Creates a latitude in degrees.
    pub const fn new(degrees: f64) -> Self {
        Self(degrees)
    }

    /// Returns the latitude in degrees.
    pub const fn degrees(self) -> f64 {
        self.0
    }

    /// Returns the latitude in radians.
    pub const fn radians(self) -> f64 {
        self.0.to_radians()
    }
}

impl From<f64> for Latitude {
    fn from(degrees: f64) -> Self {
        Self::new(degrees)
    }
}

impl fmt::Display for Latitude {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&LatLonFormat::default().latitude(self.0))
    }
}

/// Geodetic longitude [degrees], east positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Longitude(f64);

impl Longitude {
    /// Creates a longitude in degrees.
    pub const fn new(degrees: f64) -> Self {
        Self(degrees)
    }

    /// Returns the longitude in degrees.
    pub const fn degrees(self) -> f64 {
        self.0
    }

    /// Returns the longitude in radians.
    pub const fn radians(self) -> f64 {
        self.0.to_radians()
    }
}

impl From<f64> for Longitude {
    fn from(degrees: f64) -> Self {
        Self::new(degrees)
    }
}

impl fmt::Display for Longitude {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&LatLonFormat::default().longitude(self.0))
    }
}

/// A height tagged by its vertical datum.
///
/// All values are metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Height {
    /// Height above the reference ellipsoid [m].
    Ellipsoidal(f64),
    /// Height above mean sea level [m].
    MeanSeaLevel(f64),
}

impl Height {
    /// Returns the numeric height [m] in its own datum.
    pub const fn value(self) -> f64 {
        match self {
            Self::Ellipsoidal(value) | Self::MeanSeaLevel(value) => value,
        }
    }
}

impl Default for Height {
    fn default() -> Self {
        Self::Ellipsoidal(0.0)
    }
}

impl fmt::Display for Height {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let precision = f.precision().unwrap_or(3);
        let (value, datum) = match self {
            Self::Ellipsoidal(value) => (value, "ellipsoidal"),
            Self::MeanSeaLevel(value) => (value, "MSL"),
        };

        write!(f, "{value:.precision$} m ({datum})")
    }
}

/// A geodetic position with a tagged height and an optional geoid separation.
///
/// All linear quantities are metres. The geoid separation is the offset from mean sea level to
/// the reference ellipsoid and is used when converting between the two height datums.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeodeticPosition {
    latitude: Latitude,
    longitude: Longitude,
    height: Height,
    geoid_separation: Option<f64>,
}

impl GeodeticPosition {
    /// Creates a position without a known geoid separation.
    pub const fn new(latitude: Latitude, longitude: Longitude, height: Height) -> Self {
        Self {
            latitude,
            longitude,
            height,
            geoid_separation: None,
        }
    }

    /// Stores the geoid separation [m] for this position.
    pub const fn with_geoid_separation(mut self, geoid_separation: f64) -> Self {
        self.geoid_separation = Some(geoid_separation);
        self
    }

    /// Returns the geodetic latitude.
    pub const fn latitude(&self) -> Latitude {
        self.latitude
    }

    /// Returns the geodetic longitude.
    pub const fn longitude(&self) -> Longitude {
        self.longitude
    }

    /// Returns the height and its datum.
    pub const fn height(&self) -> Height {
        self.height
    }

    /// Returns the height above the ellipsoid.
    pub fn ellipsoidal_height(&self) -> Option<f64> {
        match self.height {
            Height::Ellipsoidal(height) => Some(height),
            Height::MeanSeaLevel(height) => self.geoid_separation.map(|geoid| height + geoid),
        }
    }

    /// Returns the orthometric height.
    pub fn mean_sea_level_height(&self) -> Option<f64> {
        match self.height {
            Height::Ellipsoidal(height) => self.geoid_separation.map(|geoid| height - geoid),
            Height::MeanSeaLevel(height) => Some(height),
        }
    }

    /// Returns the geoid separation [m], if known.
    pub const fn geoid_separation(&self) -> Option<f64> {
        self.geoid_separation
    }

    /// Returns the position with an ellipsoidal height.
    ///
    /// Returns `None` when the height is mean-sea-level and no geoid separation is stored.
    pub fn to_ellipsoidal(self) -> Option<Self> {
        let height = match self.height {
            Height::Ellipsoidal(_) => return Some(self),
            Height::MeanSeaLevel(height) => height + self.geoid_separation?,
        };

        Some(Self {
            height: Height::Ellipsoidal(height),
            ..self
        })
    }

    /// Returns the position with a mean-sea-level height.
    ///
    /// Returns `None` when the height is ellipsoidal and no geoid separation is stored.
    pub fn to_mean_sea_level(self) -> Option<Self> {
        let height = match self.height {
            Height::MeanSeaLevel(_) => return Some(self),
            Height::Ellipsoidal(height) => height - self.geoid_separation?,
        };

        Some(Self {
            height: Height::MeanSeaLevel(height),
            ..self
        })
    }

    /// Converts the position to ellipsoidal geodetic coordinates.
    ///
    /// Returns `None` when the height cannot be converted to an ellipsoidal height.
    pub fn to_lla(self) -> Option<Lla> {
        let position = self.to_ellipsoidal()?;

        Some(Lla::new(
            position.latitude.degrees(),
            position.longitude.degrees(),
            position.height.value(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(height: Height) -> GeodeticPosition {
        GeodeticPosition::new(
            Latitude::new(53.361_336_666_7),
            Longitude::new(-6.505_62),
            height,
        )
    }

    #[test]
    fn latitude_uses_the_default_dms_format() {
        assert_eq!(
            Latitude::new(53.361_336_666_7).to_string(),
            "53° 21' 40.81\" N"
        );
        assert_eq!(Latitude::from(-12.5).to_string(), "12° 30' 0.00\" S");
    }

    #[test]
    fn longitude_uses_the_default_dms_format() {
        assert_eq!(Longitude::new(-6.505_62).to_string(), "6° 30' 20.23\" W");
        assert_eq!(Longitude::from(12.5).to_string(), "12° 30' 0.00\" E");
    }

    #[test]
    fn conversions_preserve_the_degrees() {
        assert_eq!(Latitude::from(12.5).degrees(), 12.5);
        assert_eq!(Longitude::from(-12.5).degrees(), -12.5);
    }

    #[test]
    fn value_returns_the_height_in_its_own_datum() {
        assert_eq!(Height::Ellipsoidal(12.5).value(), 12.5);
        assert_eq!(Height::MeanSeaLevel(-3.0).value(), -3.0);
    }

    #[test]
    fn display_includes_units_and_datum() {
        assert_eq!(
            Height::Ellipsoidal(12.5).to_string(),
            "12.500 m (ellipsoidal)"
        );
        assert_eq!(Height::MeanSeaLevel(61.7).to_string(), "61.700 m (MSL)");
        assert_eq!(format!("{:.1}", Height::MeanSeaLevel(61.7)), "61.7 m (MSL)");
    }

    #[test]
    fn default_is_ellipsoidal_zero() {
        assert_eq!(Height::default(), Height::Ellipsoidal(0.0));
    }

    #[test]
    fn mean_sea_level_converts_to_ellipsoidal_with_the_geoid_separation() {
        let position = position(Height::MeanSeaLevel(100.0)).with_geoid_separation(50.0);
        let ellipsoidal = position.to_ellipsoidal().unwrap();

        assert_eq!(ellipsoidal.height(), Height::Ellipsoidal(150.0));
        assert_eq!(ellipsoidal.geoid_separation(), Some(50.0));
    }

    #[test]
    fn ellipsoidal_converts_to_mean_sea_level_with_the_geoid_separation() {
        let position = position(Height::Ellipsoidal(150.0)).with_geoid_separation(50.0);
        let mean_sea_level = position.to_mean_sea_level().unwrap();

        assert_eq!(mean_sea_level.height(), Height::MeanSeaLevel(100.0));
        assert_eq!(mean_sea_level.geoid_separation(), Some(50.0));
    }

    #[test]
    fn conversion_is_unavailable_without_the_geoid_separation() {
        assert!(
            position(Height::MeanSeaLevel(100.0))
                .to_ellipsoidal()
                .is_none()
        );
        assert!(
            position(Height::Ellipsoidal(150.0))
                .to_mean_sea_level()
                .is_none()
        );
        assert!(position(Height::MeanSeaLevel(100.0)).to_lla().is_none());
    }

    #[test]
    fn same_datum_returns_the_original_position() {
        let ellipsoidal = position(Height::Ellipsoidal(150.0));
        let mean_sea_level = position(Height::MeanSeaLevel(100.0));

        assert_eq!(ellipsoidal.to_ellipsoidal(), Some(ellipsoidal));
        assert_eq!(mean_sea_level.to_mean_sea_level(), Some(mean_sea_level));
    }

    #[test]
    fn to_lla_uses_the_ellipsoidal_height() {
        let position = position(Height::MeanSeaLevel(100.0)).with_geoid_separation(50.0);
        let lla = position.to_lla().unwrap();

        assert_eq!(lla.latitude, 53.361_336_666_7);
        assert_eq!(lla.longitude, -6.505_62);
        assert_eq!(lla.height, 150.0);
    }
}
