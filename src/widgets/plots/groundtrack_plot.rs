use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::symbols::Marker;
use ratatui::widgets::canvas::{Canvas, Context, Line as CanvasLine, Map, MapResolution, Points};
use ratatui::widgets::{Block, BlockExt, Widget};
use strum::IntoEnumIterator;

use super::satellite::{
    PlotableSatellite, Satellite, SatelliteState, render_satellite_info, render_satellite_legend,
};
use super::{MAX_SERIES_SAMPLES, PlotBounds, SeriesData};
use crate::gnss::history::NavigationHistoryIter;
use crate::widgets::plots::SolutionStatus;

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

impl<'a> Widget for GroundtrackPlot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let widget_area = self.block.inner_if_some(area);
        self.block.as_ref().render(area, buf);

        if widget_area.is_empty() {
            return;
        }

        let (plot_area, info_area) = Self::split_area(widget_area);
        if plot_area.is_empty() {
            return;
        }

        let bounds = self.data.bounds;
        let last_position = self.data.last_position;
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

        if let Some(satellite) = self.detect_hovered_satellite(&satellites, plot_area) {
            render_satellite_info(info_area, buf, self.style, satellite);
        } else {
            render_satellite_legend(info_area, buf, self.style);
        }
    }
}

impl<'a> GroundtrackPlot<'a> {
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

    fn draw_last_position(ctx: &mut Context, last_position: Option<(f64, f64)>) {
        if let Some((x, y)) = last_position {
            ctx.marker(Marker::Dot);
            let coords = [(x, y)];
            ctx.draw(&Points {
                coords: &coords,
                color: Color::LightRed,
            });
        }
    }

    fn plotable_satellites(&self) -> Vec<PlotableSatellite<'_>> {
        self.satellites
            .iter()
            .filter_map(|satellite| {
                let (latitude, longitude) = satellite.geodetic()?;
                let valid = latitude.is_finite()
                    && longitude.is_finite()
                    && (-90.0..=90.0).contains(&latitude)
                    && (-180.0..=180.0).contains(&longitude);

                let (x, y) = valid.then_some((longitude, latitude))?;

                Some(PlotableSatellite::new(satellite, x, y))
            })
            .collect()
    }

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

    fn split_area(area: Rect) -> (Rect, Rect) {
        let layout = Layout::vertical([Constraint::Fill(1), Constraint::Max(3)]);
        let [plot_area, info_area] = area.layout(&layout);

        (plot_area, info_area)
    }

    fn detect_hovered_satellite<'s>(
        &self,
        satellites: &[PlotableSatellite<'s>],
        plot_area: Rect,
    ) -> Option<&'s Satellite> {
        let mouse = Position::from(self.mouse_position?);
        if !plot_area.contains(mouse) {
            return None;
        }

        let bounds = self.data.bounds;
        let width = bounds.x_max - bounds.x_min;
        let height = bounds.y_max - bounds.y_min;
        if width <= 0.0 || height <= 0.0 {
            return None;
        }

        let mouse_x = f64::from(mouse.x - plot_area.x) + 0.5;
        let mouse_y = f64::from(mouse.y - plot_area.y) + 0.5;
        let threshold = 1.5;

        satellites
            .iter()
            .filter_map(|satellite| {
                let screen_x = (satellite.x - bounds.x_min) / width * f64::from(plot_area.width);
                let screen_y = (bounds.y_max - satellite.y) / height * f64::from(plot_area.height);
                let distance = (screen_x - mouse_x).hypot(screen_y - mouse_y);
                (distance <= threshold).then_some((satellite, distance))
            })
            .min_by(|(_, left), (_, right)| left.total_cmp(right))
            .map(|(satellite, _)| satellite.satellite())
    }
}

struct GroundtrackPlotData {
    track: SeriesData,
    bounds: PlotBounds,
    last_position: Option<(f64, f64)>,
}

impl GroundtrackPlotData {
    /// Builds groundtrack data from a navigation history iterator and view state.
    fn from_history_iter<'a>(
        history: NavigationHistoryIter<'a>,
        state: &GroundtrackPlotState,
    ) -> Self {
        let last_position = history
            .clone()
            .next_back()
            .map(|sample| (sample.longitude(), sample.latitude()));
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

        assert_eq!(data.last_position, Some((-149.9, 53.1)));
        assert_eq!(
            data.track.runs().map(|run| run.status).collect::<Vec<_>>(),
            vec![SolutionStatus::Sps, SolutionStatus::Rtk]
        );
    }

    #[test]
    fn empty_history_has_no_track_or_marker() {
        let data = groundtrack_data(&[]);

        assert!(data.track.points().is_empty());
        assert_eq!(data.last_position, None);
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

    #[test]
    fn satellites_are_overlaid_and_show_info_on_hover() {
        use crate::gnss::Gnss;
        use crate::widgets::plots::satellite::{Satellite, SatellitePosition, SatelliteState};

        let samples = [sample(0.0, 0.0, 0.0, SolutionType::Sps3D)];
        let satellite = Satellite::new(
            Gnss::Gps,
            2,
            SatelliteState::Used,
            SatellitePosition::Geodetic {
                latitude: 0.0,
                longitude: 0.0,
            },
        );
        let rendered = render_to_string(
            groundtrack_plot(&samples).with_satellites(vec![satellite]),
            80,
            24,
        );
        assert!(rendered.contains("Visible"));
        assert!(rendered.contains("Used"));

        let satellite = Satellite::new(
            Gnss::Gps,
            2,
            SatelliteState::Used,
            SatellitePosition::Geodetic {
                latitude: 0.0,
                longitude: 0.0,
            },
        );
        let rendered = render_to_string(
            groundtrack_plot(&samples)
                .with_satellites(vec![satellite])
                .with_hover(Some((40, 10))),
            80,
            24,
        );
        assert!(rendered.contains("GNSS: GPS"));
        assert!(rendered.contains("SVID: 02"));
        assert!(rendered.contains("Latitude: 0.00"));
    }

    #[test]
    fn hover_detection_uses_map_bounds() {
        use crate::gnss::Gnss;
        use crate::widgets::plots::satellite::{Satellite, SatellitePosition, SatelliteState};

        let samples = [sample(0.0, 0.0, 0.0, SolutionType::Sps3D)];
        let satellites = vec![Satellite::new(
            Gnss::Gps,
            2,
            SatelliteState::Used,
            SatellitePosition::Geodetic {
                latitude: 0.0,
                longitude: 0.0,
            },
        )];
        let mut plot = groundtrack_plot(&samples).with_satellites(satellites);
        plot.mouse_position = Some((40, 10));

        let plot_area = Rect::new(0, 0, 80, 21);
        {
            let plotable = plot.plotable_satellites();
            let hovered = plot.detect_hovered_satellite(&plotable, plot_area);
            assert_eq!(hovered.map(|satellite| satellite.svid()), Some(2));
        }

        plot.mouse_position = Some((0, 0));
        let plotable = plot.plotable_satellites();
        assert!(
            plot.detect_hovered_satellite(&plotable, plot_area)
                .is_none()
        );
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
