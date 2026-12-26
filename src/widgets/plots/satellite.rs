use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::canvas::{Painter, Shape};
use ratatui::widgets::{Block, BorderType, Borders, Cell, Paragraph, Row, Table, Widget};
use strum::{EnumIter, IntoEnumIterator};

use crate::frames::{Aer, Ecef, Ellipsoid, Lla, LocalFrame};
use crate::gnss::{Gnss, SvData};

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter)]
pub enum SatelliteState {
    /// The satellite is in view, but no signal is being tracked.
    Visible,
    /// At least one signal is tracked, but none is used in the navigation solution.
    Tracked,
    /// At least one tracked signal is used in the navigation solution.
    Used,
}

impl SatelliteState {
    pub const fn marker(self) -> Marker {
        match self {
            Self::Visible => Marker::Custom('o'),
            Self::Tracked => Marker::Custom('●'),
            Self::Used => Marker::Custom('■'),
        }
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Visible => "o",
            Self::Tracked => "●",
            Self::Used => "■",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Visible => "Visible",
            Self::Tracked => "Tracked",
            Self::Used => "Used",
        }
    }
}

impl From<&SvData> for SatelliteState {
    fn from(sv: &SvData) -> Self {
        if sv.signals().iter().any(|signal| signal.is_used) {
            Self::Used
        } else if !sv.signals().is_empty() {
            Self::Tracked
        } else {
            Self::Visible
        }
    }
}

impl From<Gnss> for Color {
    fn from(gnss: Gnss) -> Self {
        match gnss {
            Gnss::Gps => Color::Cyan,
            Gnss::Galileo => Color::Blue,
            Gnss::Glonass => Color::Red,
            Gnss::Beidou => Color::Yellow,
            Gnss::Other => Color::Gray,
        }
    }
}

/// A projected satellite marker ready for canvas rendering.
pub(super) struct PlotableSatellite {
    color: Color,
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) state: SatelliteState,
}

impl PlotableSatellite {
    pub(super) const fn new(color: Color, x: f64, y: f64, state: SatelliteState) -> Self {
        Self { color, x, y, state }
    }
}

impl Shape for PlotableSatellite {
    fn draw(&self, painter: &mut Painter) {
        if let Some((x, y)) = painter.get_point(self.x, self.y) {
            painter.paint(x, y, self.color);
        }
    }
}

/// A satellite resolved to a geographic position for map rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundtrackSatellite {
    gnss: Gnss,
    svid: u8,
    state: SatelliteState,
    latitude: f64,
    longitude: f64,
    elevation: Option<f64>,
    azimuth: Option<f64>,
}

impl GroundtrackSatellite {
    /// Creates a satellite at the resolved geographic position.
    pub fn new(gnss: Gnss, svid: u8, state: SatelliteState, latitude: f64, longitude: f64) -> Self {
        Self {
            gnss,
            svid,
            state,
            latitude,
            longitude,
            elevation: None,
            azimuth: None,
        }
    }

    /// Attaches the receiver-relative angles used by the hover panel.
    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn with_observation(mut self, elevation: f64, azimuth: f64) -> Self {
        self.elevation = Some(elevation);
        self.azimuth = Some(azimuth);
        self
    }

    pub const fn gnss(&self) -> Gnss {
        self.gnss
    }

    pub const fn svid(&self) -> u8 {
        self.svid
    }

    pub const fn state(&self) -> SatelliteState {
        self.state
    }

    pub const fn latitude(&self) -> f64 {
        self.latitude
    }

    pub const fn longitude(&self) -> f64 {
        self.longitude
    }

    pub const fn elevation(&self) -> Option<f64> {
        self.elevation
    }

    pub const fn azimuth(&self) -> Option<f64> {
        self.azimuth
    }

    /// Returns longitude/latitude map coordinates when the resolved position is valid.
    pub fn position(&self) -> Option<(f64, f64)> {
        let valid = self.latitude.is_finite()
            && self.longitude.is_finite()
            && (-90.0..=90.0).contains(&self.latitude)
            && (-180.0..=180.0).contains(&self.longitude);

        valid.then_some((self.longitude, self.latitude))
    }
}

/// Estimates map satellites from receiver-relative NMEA geometry.
///
/// This adapter assumes each satellite lies on a sphere at the nominal constellation orbit
/// radius. Callers can replace it with another source that constructs [`GroundtrackSatellite`]
/// values directly from exact orbital data.
pub fn approximate_satellites(sv_data: &[SvData], receiver: Lla) -> Vec<GroundtrackSatellite> {
    if !receiver.latitude.is_finite()
        || !receiver.longitude.is_finite()
        || !receiver.height.is_finite()
    {
        return Vec::new();
    }

    let origin = receiver.to_ecef(Ellipsoid::WGS84);
    let frame = LocalFrame::new(receiver, Ellipsoid::WGS84);

    sv_data
        .iter()
        .filter_map(|sv| {
            let (lla, elevation, azimuth) = approximate_satellite_lla(sv, origin, &frame)?;
            Some(
                GroundtrackSatellite::new(
                    sv.gnss,
                    sv.svid,
                    SatelliteState::from(sv),
                    lla.latitude,
                    lla.longitude,
                )
                .with_observation(elevation, azimuth),
            )
        })
        .collect()
}

/// Intersects the satellite line of sight with its nominal orbit sphere.
fn approximate_satellite_lla(
    sv: &SvData,
    origin: Ecef,
    frame: &LocalFrame,
) -> Option<(Lla, f64, f64)> {
    let elevation = f64::from(sv.elevation?);
    let azimuth = f64::from(sv.azimuth?);

    if !elevation.is_finite() || !azimuth.is_finite() || !(0.0..=90.0).contains(&elevation) {
        return None;
    }

    let enu = Aer::new(azimuth, elevation, 1.0).to_enu();
    let anchor = frame.enu_to_ecef(enu);
    let direction = Ecef::new(
        anchor.x - origin.x,
        anchor.y - origin.y,
        anchor.z - origin.z,
    );
    let orbit_radius = sv.gnss.nominal_orbit_radius();
    let along = origin.x * direction.x + origin.y * direction.y + origin.z * direction.z;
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
        origin.x + distance * direction.x,
        origin.y + distance * direction.y,
        origin.z + distance * direction.z,
    );
    let lla = satellite.to_lla(Ellipsoid::WGS84);

    (lla.latitude.is_finite() && lla.longitude.is_finite()).then_some((lla, elevation, azimuth))
}

/// Information shown in the satellite hover panel.
#[derive(Debug, Clone, Copy)]
pub struct SatelliteInfo {
    pub gnss: Gnss,
    pub svid: u8,
    pub elevation: Option<f64>,
    pub azimuth: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

impl From<&GroundtrackSatellite> for SatelliteInfo {
    fn from(satellite: &GroundtrackSatellite) -> Self {
        Self {
            gnss: satellite.gnss,
            svid: satellite.svid,
            elevation: satellite.elevation,
            azimuth: satellite.azimuth,
            latitude: Some(satellite.latitude),
            longitude: Some(satellite.longitude),
        }
    }
}

/// Renders the shared constellation and satellite-state legend.
pub fn render_satellite_legend(area: Rect, buf: &mut Buffer, style: Style) {
    let states = Line::from_iter(
        SatelliteState::iter()
            .enumerate()
            .flat_map(|(index, state)| {
                let separator = (index > 0).then_some(Span::raw("    "));
                let symbol = Span::styled(state.glyph(), style);
                let label = Span::styled(format!(" {}", state.label()), style);

                [separator, Some(symbol), Some(label)].into_iter().flatten()
            }),
    )
    .centered();

    let constellations = Line::from_iter(Gnss::iter().enumerate().flat_map(|(index, gnss)| {
        let separator = (index > 0).then_some(Span::raw("    "));
        let symbol = Span::styled("■", style.fg(Color::from(gnss)));
        let label = Span::styled(format!(" {}", gnss.as_code_str()), style);

        [separator, Some(symbol), Some(label)].into_iter().flatten()
    }))
    .centered();

    let legend = Paragraph::new(Text::from(vec![constellations, states]))
        .block(
            Block::new()
                .border_type(BorderType::LightDoubleDashed)
                .borders(Borders::TOP),
        )
        .style(style);

    legend.render(area, buf);
}

/// Renders the shared satellite hover information table.
pub fn render_satellite_info(area: Rect, buf: &mut Buffer, style: Style, info: SatelliteInfo) {
    let upper = info
        .elevation
        .map(|elevation| format!("Elevation: {elevation}º"))
        .or_else(|| {
            info.latitude
                .map(|latitude| format!("Latitude: {latitude:.2}º"))
        })
        .unwrap_or_else(|| "Elevation: -".to_string());
    let lower = info
        .azimuth
        .map(|azimuth| format!("Azimuth:   {azimuth}º"))
        .or_else(|| {
            info.longitude
                .map(|longitude| format!("Longitude: {longitude:.2}º"))
        })
        .unwrap_or_else(|| "Azimuth:   -".to_string());

    let rows = [
        Row::new([
            Cell::from(format!("GNSS: {}", info.gnss.as_str())),
            Cell::from(upper),
        ]),
        Row::new([
            Cell::from(format!("SVID: {:02}", info.svid)),
            Cell::from(lower),
        ]),
    ];
    let widths = [Constraint::Percentage(40), Constraint::Percentage(60)];
    let table = Table::new(rows, widths)
        .block(
            Block::new()
                .border_type(BorderType::LightDoubleDashed)
                .borders(Borders::TOP),
        )
        .column_spacing(1)
        .style(style);

    Widget::render(table, area, buf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gnss::{GnssSignal, GpsSignal};

    fn sv() -> SvData {
        SvData::new(Gnss::Gps, 2)
    }

    #[test]
    fn satellite_state_is_visible_without_tracked_signals() {
        assert_eq!(SatelliteState::from(&sv()), SatelliteState::Visible);
    }

    #[test]
    fn satellite_state_is_tracked_when_no_signal_is_used() {
        let mut sv = sv();
        sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(45.0), Some(false));

        assert_eq!(SatelliteState::from(&sv), SatelliteState::Tracked);
    }

    #[test]
    fn satellite_state_is_used_when_any_signal_is_used() {
        let mut sv = sv();
        sv.update_signal(GnssSignal::Gps(GpsSignal::L1CA), Some(45.0), Some(false));
        sv.update_signal(GnssSignal::Gps(GpsSignal::L5I), Some(30.0), Some(true));

        assert_eq!(SatelliteState::from(&sv), SatelliteState::Used);
    }

    #[test]
    fn groundtrack_satellite_validates_its_position() {
        let satellite = GroundtrackSatellite::new(Gnss::Gps, 2, SatelliteState::Used, 53.0, -150.0);
        assert_eq!(satellite.position(), Some((-150.0, 53.0)));

        let invalid = GroundtrackSatellite::new(Gnss::Gps, 2, SatelliteState::Used, 91.0, -150.0);
        assert_eq!(invalid.position(), None);
    }

    #[test]
    fn approximate_satellite_reaches_the_nominal_orbit() {
        let receiver = Lla::new(0.0, 0.0, 0.0);
        let mut satellite = sv();
        satellite.update_geometry(Some(90.0), Some(0.0));

        let origin = receiver.to_ecef(Ellipsoid::WGS84);
        let frame = LocalFrame::new(receiver, Ellipsoid::WGS84);
        let (lla, elevation, azimuth) =
            approximate_satellite_lla(&satellite, origin, &frame).unwrap();
        let position = lla.to_ecef(Ellipsoid::WGS84);
        let radius = (position.x.powi(2) + position.y.powi(2) + position.z.powi(2)).sqrt();

        assert!((radius - Gnss::Gps.nominal_orbit_radius()).abs() < 1.0);
        assert!(lla.latitude.abs() < 1e-6);
        assert!(lla.longitude.abs() < 1e-6);
        assert_eq!(elevation, 90.0);
        assert_eq!(azimuth, 0.0);
    }

    #[test]
    fn approximate_satellite_above_the_northern_horizon_moves_north() {
        let receiver = Lla::new(0.0, 0.0, 0.0);
        let mut satellite = sv();
        satellite.update_geometry(Some(0.0), Some(0.0));

        let origin = receiver.to_ecef(Ellipsoid::WGS84);
        let frame = LocalFrame::new(receiver, Ellipsoid::WGS84);
        let (lla, _, _) = approximate_satellite_lla(&satellite, origin, &frame).unwrap();

        assert!(lla.latitude > 0.0);
        assert!(lla.longitude.abs() < 1e-6);
    }

    #[test]
    fn approximate_satellites_skip_missing_or_invalid_geometry() {
        let receiver = Lla::new(0.0, 0.0, 0.0);
        let mut horizontal = sv();
        horizontal.update_geometry(Some(0.0), Some(0.0));
        let mut below_horizon = sv();
        below_horizon.update_geometry(Some(-1.0), Some(0.0));

        let satellites = approximate_satellites(&[sv(), below_horizon, horizontal], receiver);

        assert_eq!(satellites.len(), 1);
        assert!(satellites[0].latitude > 0.0);
    }

    #[test]
    fn approximate_satellites_use_constellation_orbits() {
        let receiver = Lla::new(0.0, 0.0, 0.0);
        let origin = receiver.to_ecef(Ellipsoid::WGS84);
        let frame = LocalFrame::new(receiver, Ellipsoid::WGS84);
        let mut gps = sv();
        gps.update_geometry(Some(45.0), Some(0.0));
        let mut glonass = SvData::new(Gnss::Glonass, 2);
        glonass.update_geometry(Some(45.0), Some(0.0));
        let (gps_lla, _, _) = approximate_satellite_lla(&gps, origin, &frame).unwrap();
        let (glonass_lla, _, _) = approximate_satellite_lla(&glonass, origin, &frame).unwrap();

        assert_ne!(gps_lla, glonass_lla);
    }
}
