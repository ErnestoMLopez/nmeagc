use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::symbols::Marker;
use ratatui::widgets::canvas::{Canvas, Line as CanvasLine, Map, MapResolution, Points};
use ratatui::widgets::{Block, BlockExt, Widget};

use super::{MAX_SERIES_SAMPLES, PlotBounds, SeriesData};
use crate::gnss::history::NavigationHistoryIter;
use crate::widgets::plots::SolutionStatus;

pub struct GroundtrackPlot<'a> {
    data: GroundtrackPlotData,
    block: Option<Block<'a>>,
    style: Style,
}

impl<'a> GroundtrackPlot<'a> {
    /// Visible time span for the groundtrack plot.
    pub const TIME_SPAN: Duration = Duration::from_hours(24);

    /// Creates a groundtrack plot from an iterator over navigation history entries and view state.
    pub fn from_history<'b>(
        history: impl Into<NavigationHistoryIter<'b>>,
        state: &GroundtrackPlotState,
    ) -> Self {
        Self {
            data: GroundtrackPlotData::from_history_iter(history.into(), state),
            block: None,
            style: Style::default(),
        }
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

        let bounds = self.data.bounds;
        let last_position = self.data.last_position;
        let track = &self.data.track;
        let background_color = self.style.bg.unwrap_or(Color::Reset);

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

                if let Some((x, y)) = last_position {
                    ctx.marker(Marker::Dot);
                    let coords = [(x, y)];
                    ctx.draw(&Points {
                        coords: &coords,
                        color: Color::LightRed,
                    });
                }
            });

        canvas.render(widget_area, buf);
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
