use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Text};
use ratatui::widgets::canvas::{Canvas, Context, Line as CanvasLine, Map, MapResolution, Points};
use ratatui::widgets::{Block, BlockExt, Widget};
use strum::IntoEnumIterator;

use super::satellite::{PlotableSatellite, Satellite, SatelliteState};
use super::{MAX_SERIES_SAMPLES, PlotBounds, SeriesData};
use crate::gnss::history::{NavigationHistoryEntry, NavigationHistoryIter};
use crate::widgets::hover::{HoverCandidate, Hoverable};
use crate::widgets::plots::SolutionStatus;
use crate::widgets::popup::Popup;

pub struct GroundtrackPlot<'a> {
    data: GroundtrackPlotData,
    satellites: Vec<Satellite>,
    block: Option<Block<'a>>,
    style: Style,
    mouse_position: Option<(u16, u16)>,
}

impl<'a> GroundtrackPlot<'a> {
    /// Visible time span for the groundtrack plot.
    pub const TIME_SPAN: Duration = Duration::from_hours(3);

    /// Creates a groundtrack plot from an iterator over navigation history entries and view state.
    pub fn from_history<'b>(
        history: impl Into<NavigationHistoryIter<'b>>,
        state: &GroundtrackPlotState,
    ) -> Self {
        Self {
            data: GroundtrackPlotData::from_history_iter(history.into(), state),
            satellites: Vec::new(),
            block: None,
            style: Style::default(),
            mouse_position: None,
        }
    }

    /// Sets the resolved satellites to overlay on the map.
    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn with_satellites(mut self, satellites: Vec<Satellite>) -> Self {
        self.satellites = satellites;
        self
    }

    /// Enables satellite hover information at the given terminal cell.
    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn with_hover(mut self, mouse_position: Option<(u16, u16)>) -> Self {
        self.mouse_position = mouse_position;
        self
    }

    /// Surrounds the [`GroundtrackPlot`] widget with a [`Block`].
    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn block(mut self, block: Block<'a>) -> Self {
        self.block = Some(block);
        self
    }

    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn style<S: Into<Style>>(mut self, style: S) -> Self {
        self.style = style.into();
        self
    }
}

impl<'a> GroundtrackPlot<'a> {
    /// Draws groundtrack runs in map coordinates (longitude, latitude) [º].
    fn draw_groundtrack(ctx: &mut Context, track: &SeriesData) {
        for run in track.runs() {
            let marker = Marker::from(run.status);
            let color = match run.status {
                SolutionStatus::Sps => Color::Green,
                SolutionStatus::Rtk => Color::Green,
                SolutionStatus::Filtered => Color::Green,
                SolutionStatus::Propagated => Color::Yellow,
                SolutionStatus::Manual => Color::Magenta,
                SolutionStatus::Invalid => Color::Red,
            };

            ctx.marker(marker);
            if run.points.len() == 1 {
                ctx.draw(&Points {
                    coords: run.points,
                    color,
                });
            } else {
                for points in run.points.windows(2) {
                    ctx.draw(&CanvasLine::new(
                        points[0].0,
                        points[0].1,
                        points[1].0,
                        points[1].1,
                        color,
                    ));
                }
            }
        }
    }

    /// Draws the newest fix marker in map coordinates (longitude, latitude) [º].
    fn draw_last_position(ctx: &mut Context, last_position: Option<&NavigationHistoryEntry>) {
        if let Some(entry) = last_position {
            ctx.marker(Marker::Dot);
            let coords = [(entry.longitude(), entry.latitude())];
            ctx.draw(&Points {
                coords: &coords,
                color: Color::LightRed,
            });
        }
    }

    /// Draws satellites grouped by state so marker glyphs match their state.
    fn draw_satellites(ctx: &mut Context, satellites: &[PlotableSatellite<'_>]) {
        for state in SatelliteState::iter() {
            ctx.marker(state.marker());

            for satellite in satellites {
                if satellite.state() == state {
                    ctx.draw(satellite);
                }
            }
        }
    }

    /// Returns satellites with valid geodetic positions as longitude/latitude [º] points.
    fn plotable_satellites(&self) -> Vec<PlotableSatellite<'_>> {
        self.satellites
            .iter()
            .filter_map(|satellite| {
                let (x, y) = Self::project_satellite(satellite)?;
                Some(PlotableSatellite::new(satellite, x, y))
            })
            .collect()
    }

    /// Returns canvas coordinates for the satellite, which are directly the map coordinates as
    /// (longitude, latitude) (°) from the satellite's geodetic position when valid.
    fn project_satellite(satellite: &Satellite) -> Option<(f64, f64)> {
        let (latitude, longitude) = satellite.geodetic()?;
        let valid = latitude.is_finite()
            && longitude.is_finite()
            && (-90.0..=90.0).contains(&latitude)
            && (-180.0..=180.0).contains(&longitude);

        valid.then_some((longitude, latitude))
    }

    /// Returns plot-relative cell coordinates (positive downward, origin at the plot's
    /// top-left corner) from canvas coordinates inside the map `bounds`.
    fn project_to_cells(bounds: PlotBounds, x: f64, y: f64, plot_area: Rect) -> Option<(f64, f64)> {
        let width = bounds.x_max - bounds.x_min;
        let height = bounds.y_max - bounds.y_min;
        if width <= 0.0
            || height <= 0.0
            || !width.is_finite()
            || !height.is_finite()
            || x < bounds.x_min
            || x > bounds.x_max
            || y < bounds.y_min
            || y > bounds.y_max
        {
            return None;
        }

        Some((
            (x - bounds.x_min) / width * f64::from(plot_area.width),
            (bounds.y_max - y) / height * f64::from(plot_area.height),
        ))
    }

    /// Renders the last-position popup anchored next to the marker cell.
    fn render_last_position_popup(
        &self,
        anchor: Position,
        plot_area: Rect,
        buf: &mut Buffer,
        entry: &NavigationHistoryEntry,
    ) {
        Popup::new(Text::from(Self::last_position_popup_lines(entry)))
            .title("Last position")
            .style(self.style)
            .render_next_to(anchor, plot_area, buf);
    }

    /// Renders the satellite popup anchored next to the marker cell.
    fn render_satellite_popup(
        &self,
        anchor: Position,
        plot_area: Rect,
        buf: &mut Buffer,
        satellite: &Satellite,
    ) {
        Popup::new(Text::from(Self::satellite_popup_lines(satellite)))
            .title("Satellite")
            .style(self.style)
            .render_next_to(anchor, plot_area, buf);
    }

    /// Builds the popup text lines for the last position.
    fn last_position_popup_lines(entry: &NavigationHistoryEntry) -> Vec<Line<'static>> {
        let altitude = entry
            .altitude()
            .map_or_else(|| "-".to_string(), |altitude| format!("{altitude:.1} m"));
        let time = entry.time();

        vec![
            Line::from(format!("Latitude: {:.5}º", entry.latitude())),
            Line::from(format!("Longitude: {:.5}º", entry.longitude())),
            Line::from(format!("Altitude: {altitude}")),
            Line::from(format!("Solution: {}", entry.solution_type().label())),
            Line::from(format!("Date: {}", time.format("%Y-%m-%d"))),
            Line::from(format!("Time: {}", time.format("%H:%M:%S UTC"))),
        ]
    }

    /// Builds the popup text lines for a satellite.
    fn satellite_popup_lines(satellite: &Satellite) -> Vec<Line<'static>> {
        let mut lines = vec![
            Line::from(format!("GNSS: {}", satellite.gnss().as_str())),
            Line::from(format!("SVID: {:02}", satellite.svid())),
            Line::from(format!("State: {}", satellite.state().label())),
        ];

        if let Some((elevation, azimuth)) = satellite.topocentric() {
            lines.push(Line::from(format!("Elevation: {elevation}º")));
            lines.push(Line::from(format!("Azimuth: {azimuth}º")));
        } else if let Some((latitude, longitude)) = satellite.geodetic() {
            lines.push(Line::from(format!("Latitude: {latitude:.2}º")));
            lines.push(Line::from(format!("Longitude: {longitude:.2}º")));
        }

        lines
    }
}

impl<'a> Widget for GroundtrackPlot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let plot_area = self.block.inner_if_some(area);
        if plot_area.is_empty() {
            return;
        }

        self.block.as_ref().render(area, buf);

        let bounds = self.data.bounds;
        let last_position = self.data.last_position.as_ref();
        let track = &self.data.track;
        let background_color = self.style.bg.unwrap_or(Color::Reset);
        let satellites = self.plotable_satellites();

        let canvas = Canvas::default()
            .background_color(background_color)
            .marker(Marker::Braille)
            .x_bounds([bounds.x_min, bounds.x_max])
            .y_bounds([bounds.y_min, bounds.y_max])
            .paint(|ctx| {
                ctx.draw(&Map {
                    color: Color::White,
                    resolution: MapResolution::High,
                });
                ctx.layer();
                Self::draw_groundtrack(ctx, track);
                ctx.layer();
                Self::draw_satellites(ctx, &satellites);
                ctx.layer();
                Self::draw_last_position(ctx, last_position);
            });

        canvas.render(plot_area, buf);

        // Mouse hovering detection over satellites and the last position marker. If the mouse is
        // close to both, the last position popup has priority for rendering
        if let Some(hovered) = self.detect_hovered(plot_area) {
            match hovered.target {
                GroundtrackHoverTarget::LastPosition(entry) => {
                    self.render_last_position_popup(hovered.anchor, plot_area, buf, entry);
                }
                GroundtrackHoverTarget::Satellite(satellite) => {
                    self.render_satellite_popup(hovered.anchor, plot_area, buf, satellite);
                }
            }
        }
    }
}

impl Hoverable for GroundtrackPlot<'_> {
    type Target<'a>
        = GroundtrackHoverTarget<'a>
    where
        Self: 'a;

    fn mouse_position(&self) -> Option<(u16, u16)> {
        self.mouse_position
    }

    /// Exposes the last position and satellites in plot-relative cell coordinates for hover
    /// detection.
    fn hover_candidates<'a>(
        &'a self,
        plot_area: Rect,
    ) -> impl Iterator<Item = HoverCandidate<Self::Target<'a>>> + 'a {
        let bounds = self.data.bounds;

        let last_position = self.data.last_position.iter().filter_map(move |entry| {
            let (x, y) =
                Self::project_to_cells(bounds, entry.longitude(), entry.latitude(), plot_area)?;

            Some(HoverCandidate {
                target: GroundtrackHoverTarget::LastPosition(entry),
                x,
                y,
                priority: 0,
            })
        });

        let satellites = self.satellites.iter().filter_map(move |satellite| {
            let (longitude, latitude) = Self::project_satellite(satellite)?;
            let (x, y) = Self::project_to_cells(bounds, longitude, latitude, plot_area)?;

            Some(HoverCandidate {
                target: GroundtrackHoverTarget::Satellite(satellite),
                x,
                y,
                priority: 1,
            })
        });

        last_position.chain(satellites)
    }
}

struct GroundtrackPlotData {
    track: SeriesData,
    bounds: PlotBounds,
    last_position: Option<NavigationHistoryEntry>,
}

impl GroundtrackPlotData {
    /// Builds groundtrack data from a navigation history iterator and view state.
    fn from_history_iter<'a>(
        history: NavigationHistoryIter<'a>,
        state: &GroundtrackPlotState,
    ) -> Self {
        let last_position = history.clone().next_back().cloned();
        let decimated = history.decimate(MAX_SERIES_SAMPLES);
        let track = SeriesData::from_samples_iter(decimated, |sample| {
            Some((sample.longitude(), sample.latitude()))
        });

        Self {
            track,
            bounds: state.bounds,
            last_position,
        }
    }
}

/// State for the construction and rendering of a [`GroundtrackPlot`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundtrackPlotState {
    /// Viewport bounds in longitude/latitude degrees.
    pub bounds: PlotBounds,
}

impl Default for GroundtrackPlotState {
    fn default() -> Self {
        Self {
            bounds: PlotBounds::world(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum GroundtrackHoverTarget<'a> {
    Satellite(&'a Satellite),
    LastPosition(&'a NavigationHistoryEntry),
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::gnss::SolutionType;
    use crate::gnss::history::NavigationHistoryEntry;
    use crate::widgets::plots::SolutionStatus;

    fn sample(
        elapsed: f64,
        latitude: f64,
        longitude: f64,
        solution_type: SolutionType,
    ) -> NavigationHistoryEntry {
        NavigationHistoryEntry::new(
            DateTime::from_timestamp(0, 0).unwrap(),
            latitude,
            longitude,
            Some(10.0),
            solution_type,
        )
        .with_elapsed(elapsed)
    }

    fn groundtrack_data(history: &[NavigationHistoryEntry]) -> GroundtrackPlotData {
        GroundtrackPlotData::from_history_iter(history.into(), &GroundtrackPlotState::default())
    }

    fn groundtrack_plot(history: &[NavigationHistoryEntry]) -> GroundtrackPlot<'static> {
        GroundtrackPlot::from_history(history, &GroundtrackPlotState::default())
    }

    fn render_to_string(widget: impl Widget, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| frame.render_widget(widget, frame.area()))
            .unwrap();

        let buffer = terminal.backend().buffer();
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
    fn state_defaults_to_full_world_bounds() {
        let state = GroundtrackPlotState::default();

        assert_eq!(state.bounds, PlotBounds::world());
        assert_eq!(state.bounds, PlotBounds::new(-180.0, 180.0, -90.0, 90.0));
    }

    #[test]
    fn history_maps_longitude_and_latitude_to_x_and_y() {
        let samples = [
            sample(0.0, 53.0, -150.0, SolutionType::Sps3D),
            sample(1.0, 53.1, -149.9, SolutionType::Sps3D),
        ];
        let data = groundtrack_data(&samples);

        assert_eq!(data.track.points(), &[(-150.0, 53.0), (-149.9, 53.1)]);
    }

    #[test]
    fn explicit_state_bounds_are_used() {
        let bounds = PlotBounds::new(-10.0, 10.0, 40.0, 60.0);
        let state = GroundtrackPlotState { bounds };
        let samples = [sample(0.0, 53.0, -150.0, SolutionType::Sps3D)];
        let data = GroundtrackPlotData::from_history_iter(samples.iter().into(), &state);

        assert_eq!(data.bounds, bounds);
    }

    #[test]
    fn decimation_caps_track_samples_and_keeps_endpoints() {
        let samples: Vec<_> = (0..3000)
            .map(|index| {
                let elapsed = index as f64;
                sample(
                    elapsed,
                    53.0 + elapsed * 1e-6,
                    -150.0 + elapsed * 1e-6,
                    SolutionType::Sps3D,
                )
            })
            .collect();
        let data = groundtrack_data(&samples);
        let points = data.track.points();

        assert!(points.len() <= MAX_SERIES_SAMPLES);
        assert_eq!(points.first(), Some(&(-150.0, 53.0)));
        assert_eq!(
            points.last(),
            Some(&(-150.0 + 2999.0 * 1e-6, 53.0 + 2999.0 * 1e-6))
        );
        assert_eq!(data.track.runs().count(), 1);
    }

    #[test]
    fn last_position_uses_the_newest_entry() {
        let samples = [
            sample(0.0, 53.0, -150.0, SolutionType::Sps3D),
            sample(1.0, 53.1, -149.9, SolutionType::RtkFixed),
        ];
        let data = groundtrack_data(&samples);
        let last_position = data.last_position.as_ref().unwrap();

        assert_eq!(last_position.latitude(), 53.1);
        assert_eq!(last_position.longitude(), -149.9);
        assert_eq!(last_position.solution_type(), SolutionType::RtkFixed);
        assert_eq!(
            data.track.runs().map(|run| run.status).collect::<Vec<_>>(),
            vec![SolutionStatus::Sps, SolutionStatus::Rtk]
        );
    }

    #[test]
    fn empty_history_has_no_track_or_marker() {
        let data = groundtrack_data(&[]);

        assert!(data.track.points().is_empty());
        assert!(data.last_position.is_none());
    }

    #[test]
    fn empty_history_still_renders_the_map() {
        let rendered = render_to_string(
            groundtrack_plot(&[]).block(Block::bordered().title("Groundtrack")),
            60,
            20,
        );

        assert!(rendered.contains("Groundtrack"));
        assert!(
            rendered
                .chars()
                .any(|symbol| ('\u{2800}'..='\u{28ff}').contains(&symbol))
        );
    }

    #[test]
    fn satellites_with_invalid_geodetic_positions_are_skipped() {
        use crate::gnss::Gnss;
        use crate::widgets::plots::satellite::{Satellite, SatelliteState};

        let plot = groundtrack_plot(&[]).with_satellites(vec![
            Satellite::from_geodetic(Gnss::Gps, 1, SatelliteState::Visible, 91.0, 0.0),
            Satellite::from_geodetic(Gnss::Gps, 2, SatelliteState::Visible, 0.0, 181.0),
            Satellite::from_geodetic(Gnss::Gps, 3, SatelliteState::Visible, f64::NAN, 0.0),
            Satellite::from_geodetic(Gnss::Gps, 4, SatelliteState::Visible, 0.0, f64::INFINITY),
        ]);

        assert!(plot.plotable_satellites().is_empty());
    }

    fn centered_satellite() -> Satellite {
        use crate::gnss::Gnss;

        Satellite::new(
            Gnss::Gps,
            2,
            SatelliteState::Used,
            super::super::satellite::SatellitePosition::Geodetic {
                latitude: 0.0,
                longitude: 0.0,
            },
        )
    }

    #[test]
    fn satellite_hover_replaces_legend_with_popup() {
        let samples = [sample(0.0, 60.0, 60.0, SolutionType::Sps3D)];
        let rendered = render_to_string(
            groundtrack_plot(&samples).with_satellites(vec![centered_satellite()]),
            80,
            24,
        );
        assert!(!rendered.contains("Visible"));
        assert!(!rendered.contains("Tracked"));
        assert!(!rendered.contains("Used"));
        assert!(!rendered.contains("GNSS: GPS"));

        let rendered = render_to_string(
            groundtrack_plot(&samples)
                .with_satellites(vec![centered_satellite()])
                .with_hover(Some((40, 12))),
            80,
            24,
        );
        assert!(rendered.contains("GNSS: GPS"));
        assert!(rendered.contains("SVID: 02"));
        assert!(rendered.contains("State: Used"));
        assert!(rendered.contains("Latitude: 0.00º"));
        assert!(rendered.contains("Longitude: 0.00º"));
        assert!(!rendered.contains("Last position"));
    }

    #[test]
    fn satellite_popup_state_uses_label_only() {
        let lines = GroundtrackPlot::satellite_popup_lines(&centered_satellite());
        let state_line = lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .find(|line| line.starts_with("State:"))
            .unwrap();

        assert_eq!(state_line, "State: Used");
    }

    #[test]
    fn hover_detection_uses_map_bounds() {
        let samples = [sample(0.0, 60.0, 60.0, SolutionType::Sps3D)];
        let mut plot = groundtrack_plot(&samples).with_satellites(vec![centered_satellite()]);
        plot.mouse_position = Some((40, 12));

        let plot_area = Rect::new(0, 0, 80, 24);
        let hovered = plot.detect_hovered(plot_area);
        assert!(matches!(
            hovered.map(|hit| hit.target),
            Some(GroundtrackHoverTarget::Satellite(satellite)) if satellite.svid() == 2
        ));

        plot.mouse_position = Some((0, 0));
        assert!(plot.detect_hovered(plot_area).is_none());
    }

    #[test]
    fn last_position_hover_shows_popup() {
        let samples = [sample(0.0, 53.1, -149.9, SolutionType::RtkFixed)];
        let rendered =
            render_to_string(groundtrack_plot(&samples).with_hover(Some((6, 4))), 80, 24);

        assert!(rendered.contains("Last position"));
        assert!(rendered.contains("Latitude: 53.10000º"));
        assert!(rendered.contains("Longitude: -149.90000º"));
        assert!(rendered.contains("Altitude: 10.0 m"));
        assert!(rendered.contains("Solution: RTK fixed"));
        assert!(rendered.contains("Date: 1970-01-01"));
        assert!(rendered.contains("Time: 00:00:00 UTC"));
        assert!(!rendered.contains("GNSS:"));
    }

    #[test]
    fn overlapping_markers_prefer_last_position_popup() {
        let samples = [sample(0.0, 0.0, 0.0, SolutionType::Sps3D)];
        let rendered = render_to_string(
            groundtrack_plot(&samples)
                .with_satellites(vec![centered_satellite()])
                .with_hover(Some((40, 12))),
            80,
            24,
        );

        assert!(rendered.contains("Last position"));
        assert!(!rendered.contains("GNSS: GPS"));
    }

    #[test]
    fn last_position_popup_displays_missing_altitude() {
        let entry = NavigationHistoryEntry::new(
            DateTime::from_timestamp(0, 0).unwrap(),
            0.0,
            0.0,
            None,
            SolutionType::Sps3D,
        );
        let lines = GroundtrackPlot::last_position_popup_lines(&entry);
        let altitude_line = lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .find(|line| line.starts_with("Altitude:"));
        assert_eq!(altitude_line.as_deref(), Some("Altitude: -"));
    }

    #[test]
    fn widget_renders_track_and_last_position_marker() {
        let samples = [
            sample(0.0, 53.0, -150.0, SolutionType::Sps3D),
            sample(1.0, 53.1, -149.9, SolutionType::RtkFixed),
        ];
        let rendered = render_to_string(
            groundtrack_plot(&samples).block(Block::bordered().title("Groundtrack")),
            80,
            24,
        );

        assert!(rendered.contains("Groundtrack"));
        assert!(
            rendered
                .chars()
                .any(|symbol| ('\u{2800}'..='\u{28ff}').contains(&symbol))
        );
    }
}
