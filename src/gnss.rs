use chrono::{DateTime, NaiveTime, Utc};
use strum::{EnumIter, IntoStaticStr};

use crate::frames::{
    Aer, Ecef, Ellipsoid, GeodeticPosition, Height, Latitude, Lla, LocalFrame, Longitude,
};

pub mod history;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, EnumIter)]
pub enum Gnss {
    #[default]
    Gps,
    Glonass,
    Galileo,
    Beidou,
    Other,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, IntoStaticStr)]
pub enum GpsSignal {
    #[default]
    L1CA,
    L1C,
    L1P,
    L2C,
    L2P,
    L5I,
    L5Q,
    L5IQ,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, IntoStaticStr)]
pub enum GlonassSignal {
    #[default]
    L1OF,
    L1OC,
    L2OF,
    L2OC,
    L3OC,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, IntoStaticStr)]
pub enum GalileoSignal {
    E1B,
    E1C,
    #[default]
    E1BC,
    E6B,
    E6C,
    E6BC,
    E5BI,
    E5BQ,
    E5BIQ,
    E5AI,
    E5AQ,
    E5AIQ,
    E5Q,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, IntoStaticStr)]
pub enum BeidouSignal {
    #[default]
    B1I,
    B1Q,
    B1A,
    B1C,
    B2I,
    B2Q,
    B2A,
    B2B,
    B3I,
    B3Q,
    B3A,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GnssSignal {
    Gps(GpsSignal),
    Glonass(GlonassSignal),
    Galileo(GalileoSignal),
    Beidou(BeidouSignal),
    Other,
}

impl From<Gnss> for GnssSignal {
    fn from(gnss: Gnss) -> Self {
        match gnss {
            Gnss::Gps => Self::Gps(GpsSignal::default()),
            Gnss::Glonass => Self::Glonass(GlonassSignal::default()),
            Gnss::Galileo => Self::Galileo(GalileoSignal::default()),
            Gnss::Beidou => Self::Beidou(BeidouSignal::default()),
            Gnss::Other => Self::Other,
        }
    }
}

impl From<GnssSignal> for Gnss {
    fn from(signal: GnssSignal) -> Self {
        match signal {
            GnssSignal::Gps(_) => Self::Gps,
            GnssSignal::Glonass(_) => Self::Glonass,
            GnssSignal::Galileo(_) => Self::Galileo,
            GnssSignal::Beidou(_) => Self::Beidou,
            GnssSignal::Other => Self::Other,
        }
    }
}

impl Gnss {
    /// Approximate semi-major axis of the GPS constellation orbit [m].
    const GPS_ORBIT_RADIUS: f64 = 26_560_000.0;
    /// Approximate semi-major axis of the GLONASS constellation orbit [m].
    const GLONASS_ORBIT_RADIUS: f64 = 25_510_000.0;
    /// Approximate semi-major axis of the Galileo constellation orbit [m].
    const GALILEO_ORBIT_RADIUS: f64 = 29_600_000.0;
    /// Approximate semi-major axis of the BeiDou MEO constellation orbit [m].
    const BEIDOU_ORBIT_RADIUS: f64 = 27_900_000.0;

    pub const fn as_str(&self) -> &'static str {
        match self {
            Gnss::Gps => "GPS",
            Gnss::Glonass => "GLONASS",
            Gnss::Galileo => "Galileo",
            Gnss::Beidou => "BeiDou",
            Gnss::Other => "Other",
        }
    }

    pub const fn as_char(&self) -> char {
        match self {
            Gnss::Gps => 'G',
            Gnss::Glonass => 'R',
            Gnss::Galileo => 'E',
            Gnss::Beidou => 'B',
            Gnss::Other => '-',
        }
    }

    pub const fn as_code_str(&self) -> &'static str {
        match self {
            Gnss::Gps => "GPS",
            Gnss::Glonass => "GLO",
            Gnss::Galileo => "GAL",
            Gnss::Beidou => "BDS",
            Gnss::Other => "UNK",
        }
    }

    pub const fn nominal_orbit_radius(&self) -> f64 {
        match *self {
            Gnss::Gps | Gnss::Other => Self::GPS_ORBIT_RADIUS,
            Gnss::Glonass => Self::GLONASS_ORBIT_RADIUS,
            Gnss::Galileo => Self::GALILEO_ORBIT_RADIUS,
            Gnss::Beidou => Self::BEIDOU_ORBIT_RADIUS,
        }
    }
}

impl GnssSignal {
    pub fn as_signal_code_str(&self) -> &'static str {
        match self {
            GnssSignal::Gps(signal) => signal.into(),
            GnssSignal::Glonass(signal) => signal.into(),
            GnssSignal::Galileo(signal) => signal.into(),
            GnssSignal::Beidou(signal) => signal.into(),
            GnssSignal::Other => "UNK",
        }
    }
}

/// Navigation solution type.
#[derive(Clone, Copy, Debug, PartialEq, Default, EnumIter)]
pub enum SolutionType {
    #[default]
    Invalid,
    Sps2D,
    Sps3D,
    Pps,
    RtkFixed,
    RtkFloat,
    Differential,
    Extrapolated,
    Manual,
    Simulated,
}

impl SolutionType {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Invalid => "Invalid",
            Self::Sps2D => "2D",
            Self::Sps3D => "3D",
            Self::Pps => "PPS",
            Self::RtkFixed => "RTK fixed",
            Self::RtkFloat => "RTK float",
            Self::Differential => "DGPS",
            Self::Extrapolated => "Extrapolated",
            Self::Manual => "Manual",
            Self::Simulated => "Simulated",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SignalData {
    /// GNSS signal identifier
    pub signal: GnssSignal,
    /// Carrier-to-noise density ratio [dB-Hz]
    pub cn0: f32,
    /// Indicates if the signal is used in the navigation solution
    pub is_used: bool,
}

#[derive(Debug, Clone)]
pub struct SvData {
    /// GNSS constellation
    pub gnss: Gnss,
    /// Space vehicle ID
    pub svid: u8,
    /// Frequency channel number (for GLONASS)
    pub channel: Option<i8>,
    /// Signal data for the space vehicle
    signals: Vec<SignalData>,
    /// Elevation [degrees]
    pub elevation: Option<f32>,
    /// Azimuth [degrees]
    pub azimuth: Option<f32>,
}

impl SvData {
    /// Creates a satellite entry without signals or geometry.
    pub fn new(gnss: Gnss, svid: u8) -> Self {
        Self {
            gnss,
            svid,
            channel: None,
            signals: Vec::new(),
            elevation: None,
            azimuth: None,
        }
    }

    /// Updates the position of the satellite in the sky.
    pub fn update_geometry(&mut self, elevation: Option<f32>, azimuth: Option<f32>) {
        self.elevation = elevation;
        self.azimuth = azimuth;
    }

    /// Returns the signals tracked for the satellite.
    pub fn signals(&self) -> &[SignalData] {
        &self.signals
    }

    /// Returns the satellite's ECEF position, if available.
    ///
    /// Currently, [`SvData`] does not have fields to store the ECEF position, so this method always
    /// returns None
    pub fn ecef_position(&self) -> Option<Ecef> {
        None
    }

    /// Returns the observed topocentric position with unit range when both angles are valid.
    ///
    /// Currently, [`SvData`] does not contain slant range, so `Aer::range` is normalized to `1.0`
    /// and represents direction only.
    pub fn topocentric_position(&self) -> Option<Aer> {
        let elevation = f64::from(self.elevation?);
        let azimuth = f64::from(self.azimuth?);
        let valid = elevation.is_finite()
            && azimuth.is_finite()
            && (0.0..=90.0).contains(&elevation)
            && (0.0..=360.0).contains(&azimuth);

        valid.then(|| Aer::new(azimuth, elevation, 1.0))
    }

    /// Resolves a geodetic position from this satellite's geometry.
    ///
    /// Exact geodetic or ECEF geometry is used when available. If only topocentric geometry is
    /// present, a receiver position is required to approximate the satellite on its nominal
    /// constellation orbit sphere.
    pub fn geodetic_position(&self, receiver: Option<Lla>) -> Option<Lla> {
        // `SvData` currently exposes only topocentric geometry. Exact geodetic or ECEF geometry
        // should be preferred here before falling back to receiver-based approximation.
        self.approximate_geodetic_position(receiver?)
    }

    /// Intersects the satellite line of sight with its nominal orbit sphere.
    fn approximate_geodetic_position(&self, receiver: Lla) -> Option<Lla> {
        if !receiver.latitude.is_finite()
            || !receiver.longitude.is_finite()
            || !receiver.height.is_finite()
        {
            return None;
        }

        let aer = self.topocentric_position()?;
        let origin = receiver.to_ecef(Ellipsoid::WGS84);
        let frame = LocalFrame::new(receiver, Ellipsoid::WGS84);
        let enu = aer.to_enu();
        let anchor = frame.enu_to_ecef(enu);
        let los = Ecef::new(
            anchor.x - origin.x,
            anchor.y - origin.y,
            anchor.z - origin.z,
        );

        let orbit_radius = self.gnss.nominal_orbit_radius();
        let along = origin.x * los.x + origin.y * los.y + origin.z * los.z;
        let offset = origin.x.powi(2) + origin.y.powi(2) + origin.z.powi(2) - orbit_radius.powi(2);
        let discriminant = along.mul_add(along, -offset);

        if !discriminant.is_finite() || discriminant < 0.0 {
            return None;
        }

        let distance = -along + discriminant.sqrt();
        if !distance.is_finite() || distance <= 0.0 {
            return None;
        }

        let satellite = Ecef::new(
            origin.x + distance * los.x,
            origin.y + distance * los.y,
            origin.z + distance * los.z,
        );
        let lla = satellite.to_lla(Ellipsoid::WGS84);

        (lla.latitude.is_finite() && lla.longitude.is_finite()).then_some(lla)
    }

    /// Updates a signal observation, adding the signal if it is not tracked yet.
    ///
    /// Fields that are `None` keep their current value. A signal can only be added when a C/N0
    /// is provided, so an update that only carries the used state never creates an untracked
    /// signal.
    pub fn update_signal(&mut self, signal: GnssSignal, cn0: Option<f32>, is_used: Option<bool>) {
        if let Some(data) = self.signals.iter_mut().find(|data| data.signal == signal) {
            if let Some(cn0) = cn0 {
                data.cn0 = cn0;
            }
            if let Some(is_used) = is_used {
                data.is_used = is_used;
            }
        } else if let Some(cn0) = cn0 {
            let data = SignalData {
                signal,
                cn0,
                is_used: is_used.unwrap_or_default(),
            };

            self.signals.push(data);
        }
    }
}

#[derive(Debug, Clone)]
pub struct NavigationData {
    /// Navigation solution type
    pub solution_type: SolutionType,
    /// UTC time
    pub time: Option<DateTime<Utc>>,
    /// Geodetic latitude
    pub latitude: Option<Latitude>,
    /// Geodetic longitude
    pub longitude: Option<Longitude>,
    /// Altitude and its vertical datum
    pub altitude: Option<Height>,
    /// Geoid-ellipsoid separation [m]
    pub geoid_separation: Option<f64>,
    /// Satellites used for the navigation solution.
    pub svs_used: u32,
}

impl Default for NavigationData {
    fn default() -> Self {
        Self {
            solution_type: SolutionType::Invalid,
            time: None,
            latitude: None,
            longitude: None,
            altitude: None,
            geoid_separation: None,
            svs_used: 0,
        }
    }
}

// Update methods from parsed NMEA messages
impl NavigationData {
    /// Updates the solution type and the number of satellites used.
    pub fn update_solution(&mut self, solution_type: SolutionType, svs_used: u32) {
        self.solution_type = solution_type;
        self.svs_used = svs_used;
    }

    /// Updates the UTC timestamp.
    pub fn update_time(&mut self, time: Option<DateTime<Utc>>) {
        self.time = time;
    }

    /// Updates the time of day, keeping the date of the last known timestamp.
    ///
    /// This allows sources that only provide the time of day to update the timestamp once a full
    /// timestamp is known from another source.
    pub fn update_time_of_day(&mut self, time: Option<NaiveTime>) {
        self.time = time.and_then(|time| {
            let date = self.time?.date_naive();
            Some(date.and_time(time).and_utc())
        });
    }

    /// Updates the geodetic position.
    pub fn update_position(&mut self, latitude: Option<f64>, longitude: Option<f64>) {
        self.latitude = latitude.map(Latitude::from);
        self.longitude = longitude.map(Longitude::from);
    }

    /// Updates the mean-sea-level altitude and the geoid-ellipsoid separation.
    pub fn update_altitude(&mut self, altitude: Option<f64>, geoid_separation: Option<f64>) {
        self.altitude = altitude.map(Height::MeanSeaLevel);
        self.geoid_separation = geoid_separation;
    }

    /// Returns the accumulated geodetic position, if latitude, longitude, and altitude are known.
    pub fn position(&self) -> Option<GeodeticPosition> {
        let position = GeodeticPosition::new(self.latitude?, self.longitude?, self.altitude?);

        let position = match self.geoid_separation {
            Some(geoid_separation) => position.with_geoid_separation(geoid_separation),
            None => position,
        };

        Some(position)
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    fn datetime(hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
        NaiveDate::from_ymd_opt(2026, 11, 21)
            .unwrap()
            .and_hms_opt(hour, minute, second)
            .unwrap()
            .and_utc()
    }

    #[test]
    fn time_of_day_update_preserves_the_known_date() {
        let mut nav_data = NavigationData::default();
        nav_data.update_time(Some(datetime(12, 0, 0)));
        nav_data.update_time_of_day(Some(NaiveTime::from_hms_opt(18, 30, 15).unwrap()));

        assert_eq!(nav_data.time, Some(datetime(18, 30, 15)));
    }

    #[test]
    fn time_of_day_update_without_a_date_clears_the_timestamp() {
        let mut nav_data = NavigationData::default();
        nav_data.update_time_of_day(Some(NaiveTime::from_hms_opt(18, 30, 15).unwrap()));

        assert_eq!(nav_data.time, None);
    }

    #[test]
    fn position_requires_latitude_longitude_and_altitude() {
        let mut nav_data = NavigationData::default();
        nav_data.update_position(Some(53.0), Some(-6.0));
        assert_eq!(nav_data.position(), None);

        nav_data.update_altitude(Some(61.7), Some(55.2));
        let position = nav_data.position().unwrap();

        assert_eq!(position.latitude(), Latitude::from(53.0));
        assert_eq!(position.longitude(), Longitude::from(-6.0));
        assert_eq!(position.height(), Height::MeanSeaLevel(61.7));
        assert_eq!(position.geoid_separation(), Some(55.2));
    }

    #[test]
    fn satellite_signal_update_adds_and_updates_signals() {
        let mut sv = SvData::new(Gnss::Gps, 2);
        sv.update_geometry(Some(45.0), Some(120.0));
        sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(30.0), Some(false));
        sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(45.0), Some(true));
        sv.update_signal(GnssSignal::Gps(GpsSignal::L5I), Some(20.0), None);

        assert_eq!(sv.elevation, Some(45.0));
        assert_eq!(sv.azimuth, Some(120.0));
        assert_eq!(sv.signals().len(), 2);

        let l1ca = sv
            .signals()
            .iter()
            .find(|signal| signal.signal == GnssSignal::Gps(GpsSignal::L1CA))
            .unwrap();
        assert_eq!(l1ca.cn0, 45.0);
        assert!(l1ca.is_used);

        // Fields that are not provided keep their current value.
        sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), None, Some(false));
        let l1ca = sv
            .signals()
            .iter()
            .find(|signal| signal.signal == GnssSignal::Gps(GpsSignal::L1CA))
            .unwrap();
        assert_eq!(l1ca.cn0, 45.0);
        assert!(!l1ca.is_used);
    }

    #[test]
    fn satellite_signal_update_uses_the_constellation_default_signal() {
        let mut sv = SvData::new(Gnss::Glonass, 3);
        sv.update_signal(GnssSignal::from(Gnss::Glonass), Some(25.0), Some(true));

        assert_eq!(sv.signals().len(), 1);
        assert_eq!(sv.signals()[0].signal, GnssSignal::from(Gnss::Glonass));
        assert_eq!(sv.signals()[0].cn0, 25.0);
        assert!(sv.signals()[0].is_used);
    }

    #[test]
    fn satellite_signal_without_cn0_does_not_add_it() {
        let mut sv = SvData::new(Gnss::Gps, 2);

        // A used-state update cannot create a signal without tracking information.
        sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), None, Some(true));

        assert!(sv.signals().is_empty());
    }

    #[test]
    fn topocentric_position_returns_unit_range_direction() {
        let mut sv = SvData::new(Gnss::Gps, 2);
        sv.update_geometry(Some(45.0), Some(120.0));

        assert_eq!(sv.topocentric_position(), Some(Aer::new(120.0, 45.0, 1.0)));
    }

    #[test]
    fn topocentric_position_requires_valid_angles() {
        for geometry in [
            (None, None),
            (Some(45.0), None),
            (None, Some(120.0)),
            (Some(-1.0), Some(0.0)),
            (Some(91.0), Some(0.0)),
            (Some(45.0), Some(361.0)),
            (Some(f32::NAN), Some(0.0)),
            (Some(45.0), Some(f32::INFINITY)),
        ] {
            let mut sv = SvData::new(Gnss::Gps, 2);
            sv.update_geometry(geometry.0, geometry.1);

            assert_eq!(sv.topocentric_position(), None);
        }
    }

    #[test]
    fn geodetic_position_skips_missing_or_invalid_geometry() {
        let receiver = Some(Lla::new(0.0, 0.0, 0.0));
        let mut below_horizon = SvData::new(Gnss::Gps, 2);
        below_horizon.update_geometry(Some(-1.0), Some(0.0));
        let mut invalid_azimuth = SvData::new(Gnss::Gps, 2);
        invalid_azimuth.update_geometry(Some(45.0), Some(361.0));

        for sv in [SvData::new(Gnss::Gps, 2), below_horizon, invalid_azimuth] {
            assert_eq!(sv.geodetic_position(receiver), None);
        }
    }

    #[test]
    fn approximate_satellite_reaches_the_nominal_orbit() {
        let receiver = Lla::new(0.0, 0.0, 0.0);
        let mut satellite = SvData::new(Gnss::Gps, 2);
        satellite.update_geometry(Some(90.0), Some(0.0));

        let lla = satellite.geodetic_position(Some(receiver)).unwrap();
        let position = lla.to_ecef(Ellipsoid::WGS84);
        let radius = (position.x.powi(2) + position.y.powi(2) + position.z.powi(2)).sqrt();

        assert!((radius - Gnss::Gps.nominal_orbit_radius()).abs() < 1.0);
        assert!(lla.latitude.abs() < 1e-6);
        assert!(lla.longitude.abs() < 1e-6);
    }

    #[test]
    fn approximate_satellite_above_the_northern_horizon_moves_north() {
        let receiver = Lla::new(0.0, 0.0, 0.0);
        let mut satellite = SvData::new(Gnss::Gps, 2);
        satellite.update_geometry(Some(0.0), Some(0.0));

        let lla = satellite.geodetic_position(Some(receiver)).unwrap();

        assert!(lla.latitude > 0.0);
        assert!(lla.longitude.abs() < 1e-6);
    }

    #[test]
    fn geodetic_position_requires_a_valid_receiver_for_approximation() {
        let mut satellite = SvData::new(Gnss::Gps, 2);
        satellite.update_geometry(Some(45.0), Some(0.0));

        assert_eq!(satellite.geodetic_position(None), None);
        assert_eq!(
            satellite.geodetic_position(Some(Lla::new(f64::NAN, 0.0, 0.0))),
            None
        );
        assert_eq!(
            satellite.geodetic_position(Some(Lla::new(0.0, f64::INFINITY, 0.0))),
            None
        );
    }

    #[test]
    fn geodetic_position_uses_constellation_orbits() {
        let receiver = Some(Lla::new(0.0, 0.0, 0.0));
        let mut gps = SvData::new(Gnss::Gps, 2);
        gps.update_geometry(Some(45.0), Some(0.0));
        let mut glonass = SvData::new(Gnss::Glonass, 2);
        glonass.update_geometry(Some(45.0), Some(0.0));

        let gps_position = gps.geodetic_position(receiver).unwrap();
        let glonass_position = glonass.geodetic_position(receiver).unwrap();

        assert_ne!(gps_position, glonass_position);
    }
}
