use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::canvas::{Painter, Shape};
use ratatui::widgets::{Block, BorderType, Borders, Cell, Paragraph, Row, Table, Widget};
use strum::{EnumIter, IntoEnumIterator};

use crate::frames::{Ecef, Ellipsoid};
use crate::gnss::Gnss;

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
pub(super) struct PlotableSatellite<'a> {
    satellite: &'a Satellite,
    pub(super) x: f64,
    pub(super) y: f64,
}

impl<'a> PlotableSatellite<'a> {
    pub(super) const fn new(satellite: &'a Satellite, x: f64, y: f64) -> Self {
        Self { satellite, x, y }
    }

    pub(super) const fn state(&self) -> SatelliteState {
        self.satellite.state()
    }

    pub(super) const fn satellite(&self) -> &'a Satellite {
        self.satellite
    }

    fn color(&self) -> Color {
        Color::from(self.satellite.gnss())
    }
}

impl Shape for PlotableSatellite<'_> {
    fn draw(&self, painter: &mut Painter) {
        if let Some((x, y)) = painter.get_point(self.x, self.y) {
            painter.paint(x, y, self.color());
        }
    }
}

/// Coordinate representation used to place a satellite in a plot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SatellitePosition {
    /// Topocentric elevation and azimuth (°) relative to the receiver.
    Topocentric { elevation: f64, azimuth: f64 },
    /// Geodetic latitude and longitude [º] on WGS84.
    Geodetic { latitude: f64, longitude: f64 },
    /// Earth-Centered, Earth-Fixed coordinates [m].
    Ecef(Ecef),
}

/// A satellite shared by the plots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Satellite {
    gnss: Gnss,
    svid: u8,
    state: SatelliteState,
    position: SatellitePosition,
}

impl Satellite {
    /// Creates a satellite with its identity, state, and position representation.
    pub const fn new(
        gnss: Gnss,
        svid: u8,
        state: SatelliteState,
        position: SatellitePosition,
    ) -> Self {
        Self {
            gnss,
            svid,
            state,
            position,
        }
    }

    /// Creates a satellite with topocentric elevation and azimuth [º].
    pub const fn from_topocentric(
        gnss: Gnss,
        svid: u8,
        state: SatelliteState,
        elevation: f64,
        azimuth: f64,
    ) -> Self {
        Self::new(
            gnss,
            svid,
            state,
            SatellitePosition::Topocentric { elevation, azimuth },
        )
    }

    /// Creates a satellite with geodetic latitude and longitude [º].
    pub const fn from_geodetic(
        gnss: Gnss,
        svid: u8,
        state: SatelliteState,
        latitude: f64,
        longitude: f64,
    ) -> Self {
        Self::new(
            gnss,
            svid,
            state,
            SatellitePosition::Geodetic {
                latitude,
                longitude,
            },
        )
    }

    /// Creates a satellite with Earth-Centered, Earth-Fixed coordinates [m].
    pub const fn from_ecef(gnss: Gnss, svid: u8, state: SatelliteState, ecef: Ecef) -> Self {
        Self::new(gnss, svid, state, SatellitePosition::Ecef(ecef))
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

    pub const fn position(&self) -> SatellitePosition {
        self.position
    }

    /// Returns the topocentric elevation and azimuth [º] when available.
    pub const fn topocentric(&self) -> Option<(f64, f64)> {
        match self.position {
            SatellitePosition::Topocentric { elevation, azimuth } => Some((elevation, azimuth)),
            _ => None,
        }
    }

    pub fn ecef(&self) -> Option<Ecef> {
        match self.position {
            SatellitePosition::Ecef(ecef) => Some(ecef),
            _ => None,
        }
    }

    /// Returns the geodetic latitude and longitude [º], converting ECEF positions on WGS84.
    pub fn geodetic(&self) -> Option<(f64, f64)> {
        match self.position {
            SatellitePosition::Geodetic {
                latitude,
                longitude,
            } => Some((latitude, longitude)),
            SatellitePosition::Ecef(ecef) => {
                let lla = ecef.to_lla(Ellipsoid::WGS84);
                Some((lla.latitude, lla.longitude))
            }
            SatellitePosition::Topocentric { .. } => None,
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
pub fn render_satellite_info(area: Rect, buf: &mut Buffer, style: Style, satellite: &Satellite) {
    let (upper, lower) = if let Some((elevation, azimuth)) = satellite.topocentric() {
        (
            format!("Elevation: {elevation}º"),
            format!("Azimuth:   {azimuth}º"),
        )
    } else if let Some((latitude, longitude)) = satellite.geodetic() {
        (
            format!("Latitude: {latitude:.2}º"),
            format!("Longitude: {longitude:.2}º"),
        )
    } else {
        ("Elevation: -".to_string(), "Azimuth:   -".to_string())
    };

    let rows = [
        Row::new([
            Cell::from(format!("GNSS: {}", satellite.gnss().as_str())),
            Cell::from(upper),
        ]),
        Row::new([
            Cell::from(format!("SVID: {:02}", satellite.svid())),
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
    use crate::frames::Lla;
    use crate::gnss::Gnss;

    fn geodetic_satellite(latitude: f64, longitude: f64) -> Satellite {
        Satellite::from_geodetic(Gnss::Gps, 2, SatelliteState::Used, latitude, longitude)
    }

    fn render_satellite_info_to_string(satellite: &Satellite) -> String {
        let area = Rect::new(0, 0, 80, 5);
        let mut buffer = Buffer::empty(area);
        render_satellite_info(area, &mut buffer, Style::default(), satellite);

        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn constructors_store_the_requested_position() {
        let topocentric =
            Satellite::from_topocentric(Gnss::Gps, 2, SatelliteState::Tracked, 45.0, 120.0);
        assert_eq!(topocentric.state(), SatelliteState::Tracked);
        assert_eq!(
            topocentric.position(),
            SatellitePosition::Topocentric {
                elevation: 45.0,
                azimuth: 120.0,
            }
        );

        let geodetic =
            Satellite::from_geodetic(Gnss::Galileo, 5, SatelliteState::Visible, 53.0, -150.0);
        assert_eq!(geodetic.gnss(), Gnss::Galileo);
        assert_eq!(geodetic.state(), SatelliteState::Visible);
        assert_eq!(
            geodetic.position(),
            SatellitePosition::Geodetic {
                latitude: 53.0,
                longitude: -150.0,
            }
        );

        let ecef = Lla::new(53.0, -150.0, 1_000.0).to_ecef(Ellipsoid::WGS84);
        let satellite = Satellite::from_ecef(Gnss::Glonass, 7, SatelliteState::Used, ecef);
        assert_eq!(satellite.svid(), 7);
        assert_eq!(satellite.state(), SatelliteState::Used);
        assert_eq!(satellite.position(), SatellitePosition::Ecef(ecef));
    }

    #[test]
    fn geodetic_satellite_returns_geodetic_position() {
        let satellite = geodetic_satellite(53.0, -150.0);

        assert_eq!(satellite.geodetic(), Some((53.0, -150.0)));
    }

    #[test]
    fn ecef_satellite_converts_to_geodetic_position() {
        let lla = Lla::new(53.0, -150.0, 1_000.0);
        let satellite = Satellite::from_ecef(
            Gnss::Gps,
            2,
            SatelliteState::Used,
            lla.to_ecef(Ellipsoid::WGS84),
        );
        let (latitude, longitude) = satellite.geodetic().unwrap();

        assert!((latitude - 53.0).abs() < 1e-8);
        assert!((longitude - -150.0).abs() < 1e-8);
    }

    #[test]
    fn satellite_info_displays_topocentric_coordinates() {
        let satellite =
            Satellite::from_topocentric(Gnss::Gps, 2, SatelliteState::Used, 45.0, 120.0);
        let rendered = render_satellite_info_to_string(&satellite);

        assert!(rendered.contains("GNSS: GPS"));
        assert!(rendered.contains("SVID: 02"));
        assert!(rendered.contains("Elevation: 45"));
        assert!(rendered.contains("Azimuth:   120"));
    }

    #[test]
    fn satellite_info_displays_geodetic_coordinates() {
        let rendered = render_satellite_info_to_string(&geodetic_satellite(53.0, -150.0));

        assert!(rendered.contains("Latitude: 53.00"));
        assert!(rendered.contains("Longitude: -150.00"));
    }

    #[test]
    fn satellite_info_converts_ecef_coordinates() {
        let satellite = Satellite::from_ecef(
            Gnss::Gps,
            2,
            SatelliteState::Used,
            Lla::new(53.0, -150.0, 0.0).to_ecef(Ellipsoid::WGS84),
        );
        let rendered = render_satellite_info_to_string(&satellite);

        assert!(rendered.contains("Latitude: 53.00"));
        assert!(rendered.contains("Longitude: -150.00"));
    }
}
