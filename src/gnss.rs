use std::iter::FusedIterator;
use std::time::Duration;

use chrono::{DateTime, NaiveTime, TimeDelta, Utc};
use circular_buffer::FixedCircularBuffer;
use strum::{EnumIter, IntoStaticStr};

use crate::frames::{GeodeticPosition, Height, Latitude, Longitude};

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

pub struct NavigationHistory<const N: usize> {
    /// Navigation history entries ordered from oldest to newest.
    entries: Box<FixedCircularBuffer<NavigationHistoryEntry, N>>,
    /// Minimum time between recorded entries.
    min_interval: TimeDelta,
}

impl<const N: usize> NavigationHistory<N> {
    /// Constructs a new instance of [`NavigationHistory`] with the given minimum interval between
    /// entries.
    pub fn new(min_interval: Duration) -> Self {
        Self {
            entries: FixedCircularBuffer::<NavigationHistoryEntry, N>::boxed(),
            min_interval: TimeDelta::from_std(min_interval).unwrap_or(TimeDelta::seconds(1)),
        }
    }

    /// Adds a new navigation solution to the history if it is at least the configured minimum
    /// interval after the last recorded entry.
    ///
    /// Entries with non-finite values or out-of-range coordinates are discarded.
    pub fn add_entry(&mut self, mut entry: NavigationHistoryEntry) {
        if !entry.is_valid() {
            return;
        }

        let delta = self
            .entries
            .back()
            .map(|last| entry.time.signed_duration_since(last.time));

        if delta.is_some_and(|delta| delta < self.min_interval) {
            return;
        }

        let elapsed = self.entries.back().map_or(0.0, |last| last.elapsed)
            + delta.map_or(0.0, |delta| delta.num_milliseconds() as f64 / 1_000.0);

        entry.elapsed = elapsed;

        self.entries.push_back(entry);
    }

    /// Returns the elapsed time of the oldest recorded entry.
    pub fn oldest_elapsed(&self) -> Option<f64> {
        self.entries.front().map(|entry| entry.elapsed)
    }

    /// Returns the elapsed time of the newest recorded entry.
    pub fn latest_elapsed(&self) -> Option<f64> {
        self.entries.back().map(|entry| entry.elapsed)
    }

    /// Returns the entries needed to cover the given time span at the configured minimum interval,
    /// including one entry at or before the start of the span.
    pub fn recent(&self, span: Duration) -> Vec<NavigationHistoryEntry> {
        let length = self.span_samples(span);
        let start = self.entries.len().saturating_sub(length);

        self.entries
            .range(start..self.entries.len())
            .cloned()
            .collect()
    }

    /// Returns how many history samples are needed to cover the given time span at the configured
    /// minimum interval, including one sample at or before the start of the span.
    fn span_samples(&self, span: Duration) -> usize {
        let interval = self.min_interval.to_std().unwrap_or_default();
        let count = (span.as_secs_f64() / interval.as_secs_f64()).ceil() as usize;

        count.saturating_add(1)
    }

    /// Returns the entries in the time span ending at `end`, including one entry at or before the
    /// start of the span. `end` is clamped to the latest recorded entry.
    pub fn window(&self, span: Duration, end: f64) -> impl NavigationHistoryIterator<'_> {
        let empty = || self.entries.range(0..0);

        let (Some(oldest), Some(latest)) = (self.oldest_elapsed(), self.latest_elapsed()) else {
            return empty();
        };

        let end = end.min(latest);
        if end < oldest {
            return empty();
        }

        let start = end - span.as_secs_f64();
        let start_index = self
            .partition_point(|entry| entry.elapsed <= start)
            .saturating_sub(1);
        let end_index = self.partition_point(|entry| entry.elapsed <= end);

        self.entries.range(start_index..end_index)
    }

    /// Returns the index of the first entry for which `predicate` becomes false, assuming entries
    /// are ordered so the predicate is true on a prefix of the history.
    fn partition_point(&self, mut predicate: impl FnMut(&NavigationHistoryEntry) -> bool) -> usize {
        let (front, back) = self.entries.as_slices();
        let index = front.partition_point(&mut predicate);
        if index < front.len() {
            index
        } else {
            front.len() + back.partition_point(predicate)
        }
    }
}

#[derive(Debug, Clone)]
pub struct NavigationHistoryEntry {
    /// UTC date and time of the navigation solution.
    time: DateTime<Utc>,
    /// Elapsed time in seconds since the first recorded entry.
    ///
    /// Assigned by [`NavigationHistory::add_entry`] when the entry is stored and ignored when the
    /// entry is inserted.
    elapsed: f64,
    /// Geodetic latitude (°)
    latitude: f64,
    /// Geodetic longitude (°)
    longitude: f64,
    /// Mean-Sea-Level altitude (m)
    altitude: Option<f64>,
    /// Navigation solution type
    solution_type: SolutionType,
}

impl NavigationHistoryEntry {
    /// Creates an entry for insertion. The elapsed time is assigned by the history when stored.
    pub fn new(
        time: DateTime<Utc>,
        latitude: f64,
        longitude: f64,
        altitude: Option<f64>,
        solution_type: SolutionType,
    ) -> Self {
        Self {
            time,
            elapsed: 0.0,
            latitude,
            longitude,
            altitude,
            solution_type,
        }
    }

    /// Returns the UTC date and time of the navigation solution.
    pub fn time(&self) -> DateTime<Utc> {
        self.time
    }

    /// Returns the elapsed time in seconds since the first recorded entry.
    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    /// Returns the geodetic latitude (°).
    pub fn latitude(&self) -> f64 {
        self.latitude
    }

    /// Returns the geodetic longitude (°).
    pub fn longitude(&self) -> f64 {
        self.longitude
    }

    /// Returns the mean-sea-level altitude (m).
    pub fn altitude(&self) -> Option<f64> {
        self.altitude
    }

    /// Returns the navigation solution type.
    pub fn solution_type(&self) -> SolutionType {
        self.solution_type
    }

    #[cfg(test)]
    pub(crate) fn with_elapsed(mut self, elapsed: f64) -> Self {
        self.elapsed = elapsed;
        self
    }

    /// Returns whether the entry contains valid coordinates and altitude.
    fn is_valid(&self) -> bool {
        (-90.0..=90.0).contains(&self.latitude)
            && (-180.0..=180.0).contains(&self.longitude)
            && self.altitude.is_none_or(f64::is_finite)
    }
}

/// A trait for iterations over slices of [`NavigationHistoryEntry`]
pub trait NavigationHistoryIterator<'a>:
    Iterator<Item = &'a NavigationHistoryEntry>
    + DoubleEndedIterator
    + ExactSizeIterator
    + FusedIterator
    + Clone
{
}

impl<'a, I> NavigationHistoryIterator<'a> for I where
    I: Iterator<Item = &'a NavigationHistoryEntry>
        + DoubleEndedIterator
        + ExactSizeIterator
        + FusedIterator
        + Clone
{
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
    fn span_samples_uses_the_minimum_interval() {
        let nav_history = NavigationHistory::<3>::new(Duration::from_secs(1));

        assert_eq!(nav_history.span_samples(Duration::from_secs(100)), 101);
    }

    #[test]
    fn span_samples_rounds_up() {
        let nav_history = NavigationHistory::<3>::new(Duration::from_millis(400));

        assert_eq!(nav_history.span_samples(Duration::from_secs(1)), 4);
    }

    #[test]
    fn span_samples_always_includes_a_sample() {
        let nav_history = NavigationHistory::<3>::new(Duration::from_secs(1));

        assert_eq!(nav_history.span_samples(Duration::ZERO), 1);
    }

    #[test]
    fn navigation_history_collects_the_oldest_recent_samples() {
        let mut nav_history = NavigationHistory::<3>::new(Duration::from_secs(1));
        let start = DateTime::from_timestamp(1, 0).unwrap();

        nav_history.add_entry(NavigationHistoryEntry::new(
            start,
            34.0,
            -150.0,
            Some(10.0),
            SolutionType::Sps3D,
        ));
        nav_history.add_entry(NavigationHistoryEntry::new(
            start + TimeDelta::seconds(1),
            35.0,
            -150.0,
            Some(10.0),
            SolutionType::Sps3D,
        ));
        nav_history.add_entry(NavigationHistoryEntry::new(
            start + TimeDelta::seconds(2),
            36.0,
            -150.0,
            Some(10.0),
            SolutionType::Sps3D,
        ));

        let recent = nav_history.recent(Duration::from_secs(1));

        assert_eq!(recent.len(), 2);
        assert_eq!((recent[0].elapsed(), recent[0].latitude()), (1.0, 35.0));
        assert_eq!((recent[1].elapsed(), recent[1].latitude()), (2.0, 36.0));
    }

    #[test]
    fn navigation_history_keeps_solution_types_aligned() {
        let mut nav_history = NavigationHistory::<4>::new(Duration::from_secs(1));
        let start = DateTime::from_timestamp(1, 0).unwrap();

        nav_history.add_entry(NavigationHistoryEntry::new(
            start,
            34.0,
            -150.0,
            Some(10.0),
            SolutionType::Sps3D,
        ));
        nav_history.add_entry(NavigationHistoryEntry::new(
            start + TimeDelta::seconds(1),
            35.0,
            -150.0,
            None,
            SolutionType::RtkFloat,
        ));
        nav_history.add_entry(NavigationHistoryEntry::new(
            start + TimeDelta::seconds(2),
            36.0,
            -150.0,
            Some(30.0),
            SolutionType::RtkFixed,
        ));

        let recent = nav_history.recent(Duration::from_secs(2));

        assert_eq!(recent.len(), 3);
        assert_eq!(
            (
                recent[0].elapsed(),
                recent[0].latitude(),
                recent[0].solution_type()
            ),
            (0.0, 34.0, SolutionType::Sps3D)
        );
        assert_eq!(
            (
                recent[1].elapsed(),
                recent[1].latitude(),
                recent[1].altitude()
            ),
            (1.0, 35.0, None)
        );
        assert_eq!(
            (
                recent[2].elapsed(),
                recent[2].latitude(),
                recent[2].solution_type()
            ),
            (2.0, 36.0, SolutionType::RtkFixed)
        );
    }

    #[test]
    fn navigation_history_discards_entries_with_invalid_values() {
        let mut nav_history = NavigationHistory::<16>::new(Duration::from_secs(1));
        let start = DateTime::from_timestamp(1, 0).unwrap();
        let entry = |seconds, latitude, longitude, altitude| {
            NavigationHistoryEntry::new(
                start + TimeDelta::seconds(seconds),
                latitude,
                longitude,
                altitude,
                SolutionType::Sps3D,
            )
        };

        nav_history.add_entry(entry(0, f64::NAN, 0.0, Some(10.0)));
        nav_history.add_entry(entry(1, 0.0, f64::INFINITY, Some(10.0)));
        nav_history.add_entry(entry(2, 0.0, 0.0, Some(f64::NAN)));
        nav_history.add_entry(entry(3, 90.1, 0.0, Some(10.0)));
        nav_history.add_entry(entry(4, 0.0, 180.1, Some(10.0)));
        nav_history.add_entry(entry(5, 1.0, 2.0, Some(3.0)));
        nav_history.add_entry(entry(6, -90.0, -180.0, None));

        let recent = nav_history.recent(Duration::from_secs(10));
        assert_eq!(recent.len(), 2);
        assert_eq!(
            (
                recent[0].elapsed(),
                recent[0].latitude(),
                recent[0].longitude()
            ),
            (0.0, 1.0, 2.0)
        );
        assert_eq!(
            (
                recent[1].elapsed(),
                recent[1].latitude(),
                recent[1].longitude(),
                recent[1].altitude()
            ),
            (1.0, -90.0, -180.0, None)
        );
    }

    #[test]
    fn navigation_history_window_selects_the_requested_span() {
        let start = DateTime::from_timestamp(1, 0).unwrap();
        let mut nav_history = NavigationHistory::<8>::new(Duration::from_secs(1));

        for second in 0..4 {
            nav_history.add_entry(NavigationHistoryEntry::new(
                start + TimeDelta::seconds(second),
                34.0 + second as f64,
                -150.0,
                Some(10.0),
                SolutionType::Sps3D,
            ));
        }

        let elapsed = |span, end| -> Vec<f64> {
            nav_history
                .window(span, end)
                .map(|entry| entry.elapsed())
                .collect()
        };

        assert_eq!(elapsed(Duration::from_secs(1), 2.5), [1.0, 2.0]);
        assert_eq!(elapsed(Duration::from_secs(1), 100.0), [2.0, 3.0]);
        assert_eq!(elapsed(Duration::from_secs(2), 2.0), [0.0, 1.0, 2.0]);
        assert_eq!(elapsed(Duration::from_secs(1), f64::NAN), [2.0, 3.0]);
        assert_eq!(elapsed(Duration::from_secs(1), f64::INFINITY), [2.0, 3.0]);
        assert_eq!(elapsed(Duration::from_secs(1), f64::NEG_INFINITY), []);
        assert_eq!(elapsed(Duration::from_secs(1), -0.1), []);

        let empty = NavigationHistory::<3>::new(Duration::from_secs(1));
        assert_eq!(empty.window(Duration::from_secs(1), 0.0).count(), 0);
    }
}
