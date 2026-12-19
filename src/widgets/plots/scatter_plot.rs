use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::widgets::{Axis, Block, BlockExt, Chart, Dataset, GraphType, Paragraph, Widget};

use crate::frames::{Ellipsoid, Lla, LocalFrame};
use crate::gnss::NavigationHistoryEntry;
use crate::widgets::plots::{LengthUnit, SeriesData};

pub struct ScatterPlot<'a> {
    data: ScatterPlotData,
    block: Option<Block<'a>>,
    style: Style,
}

impl<'a> ScatterPlot<'a> {
    /// Creates a scatter plot from navigation history entries.
    pub fn from_history(history: &[NavigationHistoryEntry]) -> Self {
        Self {
            data: ScatterPlotData::from_history(history),
            block: None,
            style: Style::default(),
        }
    }

    /// Surrounds the [`ScatterPlot`] widget with a [`Block`].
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

impl<'a> Widget for ScatterPlot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let widget_area = self.block.inner_if_some(area);
        self.block.as_ref().render(area, buf);

        let Some(bound) = self.data.bound() else {
            render_placeholder(self.style, widget_area, buf, "Waiting for position data...");
            return;
        };

        let dataset = Dataset::default()
            .data(self.data.east_north.points())
            .marker(Marker::Braille)
            .graph_type(GraphType::Scatter)
            .fg(Color::White);

        let decimals = self.data.length_unit.decimals();
        let labels = [
            format!("{:.*}", decimals, -bound),
            format!("{:.*}", decimals, 0.0),
            format!("{:.*}", decimals, bound),
        ];
        let label_width = labels.iter().map(String::len).max().unwrap_or_default();
        let y_labels = labels.clone().map(|label| format!("{label:>label_width$}"));

        let x_axis = Axis::default()
            .title(self.data.length_unit.title("East"))
            .style(Style::default().white())
            .bounds([-bound, bound])
            .labels(labels);
        let y_axis = Axis::default()
            .title(self.data.length_unit.title("North"))
            .style(Style::default().white())
            .bounds([-bound, bound])
            .labels(y_labels);

        Chart::new(vec![dataset])
            .x_axis(x_axis)
            .y_axis(y_axis)
            .style(self.style)
            .render(widget_area, buf);
    }
}

struct ScatterPlotData {
    east_north: SeriesData,
    length_unit: LengthUnit,
}

impl ScatterPlotData {
    /// Builds plot data anchored at the first visible position, selecting the display unit from
    /// the largest horizontal extent in the history.
    fn from_history(history: &[NavigationHistoryEntry]) -> Self {
        let origin = history
            .iter()
            .find(|entry| {
                entry.latitude.is_finite()
                    && entry.longitude.is_finite()
                    && entry.altitude.is_none_or(f64::is_finite)
            })
            .map(|entry| {
                Lla::new(
                    entry.latitude,
                    entry.longitude,
                    entry.altitude.unwrap_or_default(),
                )
            })
            .unwrap_or_default();

        let local_frame = LocalFrame::new(origin, Ellipsoid::WGS84);
        let to_enu = |entry: &NavigationHistoryEntry| {
            let lla = Lla::new(
                entry.latitude,
                entry.longitude,
                entry.altitude.unwrap_or_default(),
            );
            local_frame.lla_to_enu(lla)
        };

        let max_extent = history
            .iter()
            .map(to_enu)
            .flat_map(|enu| [enu.east.abs(), enu.north.abs()])
            .filter(|extent| extent.is_finite())
            .fold(0.0, f64::max);
        let length_unit = LengthUnit::from_max_meters(max_extent);
        let scale = length_unit.scale();

        Self {
            east_north: SeriesData::from_samples(history, |entry| {
                let enu = to_enu(entry);
                Some((enu.east * scale, enu.north * scale))
            }),
            length_unit,
        }
    }

    /// Returns the half-width of the square plotting area, or `None` when there are no points.
    fn bound(&self) -> Option<f64> {
        if self.east_north.points().is_empty() {
            return None;
        }

        let extent = self
            .east_north
            .points()
            .iter()
            .flat_map(|&(east, north)| [east.abs(), north.abs()])
            .fold(0.0, f64::max);

        Some(round_bound(extent))
    }
}

/// Rounds the extent up to a value that is easy to read on an axis, keeping a small margin.
fn round_bound(extent: f64) -> f64 {
    let target = extent * 1.05;

    if !target.is_finite() || target <= 0.0 {
        return 1.0;
    }

    let magnitude = 10f64.powf(target.log10().floor());
    let normalized = target / magnitude;
    let step = if normalized <= 1.0 {
        1.0
    } else if normalized <= 1.5 {
        1.5
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };

    step * magnitude
}

fn render_placeholder(style: Style, area: Rect, buf: &mut Buffer, text: &str) {
    let layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ]);
    let [_, line_area, _] = area.layout(&layout);

    Paragraph::new(text)
        .alignment(Alignment::Center)
        .style(style)
        .render(line_area, buf);
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::gnss::SolutionType;

    fn sample(
        elapsed: f64,
        latitude: f64,
        longitude: f64,
        altitude: Option<f64>,
        solution_type: SolutionType,
    ) -> NavigationHistoryEntry {
        let mut entry = NavigationHistoryEntry::new(
            DateTime::from_timestamp(0, 0).unwrap(),
            latitude,
            longitude,
            altitude,
            solution_type,
        );
        entry.elapsed = elapsed;
        entry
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
    fn empty_history_renders_a_placeholder() {
        let rendered = render_to_string(ScatterPlot::from_history(&[]), 40, 12);

        assert!(rendered.contains("Waiting for position data..."));
    }

    #[test]
    fn first_entry_is_the_origin() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(10.0), SolutionType::Sps3D),
            sample(1.0, 53.001, -150.0, Some(10.0), SolutionType::Sps3D),
        ];
        let data = ScatterPlotData::from_history(&samples);
        let first = data.east_north.points()[0];

        assert!(first.0.abs() < 1e-6);
        assert!(first.1.abs() < 1e-6);
        assert!(data.east_north.points()[1].1 > 0.0);
    }

    #[test]
    fn units_are_selected_from_the_track_extent() {
        let short = ScatterPlotData::from_history(&[
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.001, -150.0, Some(0.0), SolutionType::Sps3D),
        ]);
        assert_eq!(short.length_unit, LengthUnit::Meters);
        assert!(short.east_north.points()[1].1 > 10.0);

        let long = ScatterPlotData::from_history(&[
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.02, -150.0, Some(0.0), SolutionType::Sps3D),
        ]);
        assert_eq!(long.length_unit, LengthUnit::Kilometers);
        assert!(long.east_north.points()[1].1 > 1.0);
    }

    #[test]
    fn bounds_round_up_with_a_margin() {
        assert_eq!(round_bound(3.2), 5.0);
        assert_eq!(round_bound(120.0), 150.0);
        assert_eq!(round_bound(180.0), 200.0);
        assert_eq!(round_bound(0.0), 1.0);
    }

    #[test]
    fn bounds_cover_the_largest_coordinate() {
        let samples = [
            sample(0.0, 0.0, 0.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 0.0, 0.0, Some(0.0), SolutionType::Sps3D),
        ];
        let data = ScatterPlotData {
            east_north: SeriesData::from_samples(&samples, |sample| {
                Some((sample.elapsed * 3.2, sample.elapsed * -3.2))
            }),
            length_unit: LengthUnit::Meters,
        };

        assert_eq!(data.bound(), Some(5.0));
    }

    #[test]
    fn axes_use_the_selected_unit_and_three_labels() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.001, -150.0, Some(0.0), SolutionType::Sps3D),
        ];
        let rendered = render_to_string(ScatterPlot::from_history(&samples), 60, 20);

        assert!(rendered.contains("East [m]"));
        assert!(rendered.contains("North [m]"));
        assert!(rendered.contains("-150.0"));
        assert!(rendered.contains("0.0"));
        assert!(rendered.contains("150.0"));
    }
}
