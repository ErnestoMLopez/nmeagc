use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect, Size};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::{Marker, line};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Axis, Block, BlockExt, BorderType, Borders, Chart, Dataset, GraphType, Paragraph, Widget,
};
use strum::IntoEnumIterator;

use super::{SeriesData, SolutionStatus, gap_threshold};
use crate::gnss::NavigationHistorySample;

/// Maximum multiple of the nominal sample interval that is still connected by a line.
const GAP_FACTOR: f64 = 1.5;

pub struct PositionPlotData {
    latitude: SeriesData,
    longitude: SeriesData,
    altitude: SeriesData,
    time_unit: TimeUnit,
    altitude_unit: AltitudeUnit,
}

impl PositionPlotData {
    /// Builds plot data whose time axis is in seconds and whose altitude is in meters, selecting
    /// the display units from the largest value in each dataset.
    pub fn from_history(history: &[NavigationHistorySample]) -> Self {
        let max_time = history
            .iter()
            .map(|sample| sample.elapsed.abs())
            .filter(|elapsed| elapsed.is_finite())
            .fold(0.0, f64::max);
        let max_altitude = history
            .iter()
            .filter_map(|sample| sample.altitude)
            .map(f64::abs)
            .filter(|altitude| altitude.is_finite())
            .fold(0.0, f64::max);

        let time_unit = TimeUnit::from_max_seconds(max_time);
        let altitude_unit = AltitudeUnit::from_max_meters(max_altitude);
        let time_scale = time_unit.scale();
        let altitude_scale = altitude_unit.scale();
        let max_gap = gap_threshold(history, GAP_FACTOR);

        Self {
            latitude: SeriesData::from_samples(
                history,
                |sample| Some((sample.elapsed * time_scale, sample.latitude)),
                max_gap,
            ),
            longitude: SeriesData::from_samples(
                history,
                |sample| Some((sample.elapsed * time_scale, sample.longitude)),
                max_gap,
            ),
            altitude: SeriesData::from_samples(
                history,
                |sample| {
                    sample
                        .altitude
                        .map(|altitude| (sample.elapsed * time_scale, altitude * altitude_scale))
                },
                max_gap,
            ),
            time_unit,
            altitude_unit,
        }
    }
}

impl Default for PositionPlotData {
    fn default() -> Self {
        Self {
            latitude: SeriesData::default(),
            longitude: SeriesData::default(),
            altitude: SeriesData::default(),
            time_unit: TimeUnit::Seconds,
            altitude_unit: AltitudeUnit::Meters,
        }
    }
}

pub struct PositionPlot<'a> {
    data: &'a PositionPlotData,
    block: Option<Block<'a>>,
    style: Style,
}

impl<'a> PositionPlot<'a> {
    pub fn new(data: &'a PositionPlotData) -> Self {
        Self {
            data,
            block: None,
            style: Style::default(),
        }
    }

    /// Surrounds the [`PositionPlot`] widget with a [`Block`].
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

    fn series(&self) -> [Series<'_>; 3] {
        let altitude_min_y_pad = 10f64.powi(-(self.data.altitude_unit.decimals() as i32));

        [
            Series {
                data: &self.data.latitude,
                name: "Latitude",
                y_title: "Lat [°]",
                y_decimals: 1,
                min_y_pad: 1e-6,
                show_x_axis: false,
            },
            Series {
                data: &self.data.longitude,
                name: "Longitude",
                y_title: "Lon [°]",
                y_decimals: 1,
                min_y_pad: 1e-6,
                show_x_axis: false,
            },
            Series {
                data: &self.data.altitude,
                name: "Altitude",
                y_title: self.data.altitude_unit.title(),
                y_decimals: self.data.altitude_unit.decimals(),
                min_y_pad: altitude_min_y_pad,
                show_x_axis: true,
            },
        ]
    }

    fn series_chart<'b>(
        &self,
        series: &Series<'b>,
        bounds: PlotBounds,
        label_width: usize,
        time_decimals: usize,
    ) -> Chart<'b> {
        let datasets = series.datasets();

        let x_axis = Axis::default()
            .style(Style::default().white())
            .bounds([bounds.x_min, bounds.x_max]);
        let x_axis = if series.show_x_axis {
            let span_seconds = (bounds.x_max - bounds.x_min) / self.data.time_unit.scale();
            let title = format!(
                "{} (span: {})",
                self.data.time_unit.title(),
                format_span(span_seconds)
            );
            let labels = [
                format!("{:.*}", time_decimals, bounds.x_min),
                format!("{:.*}", time_decimals, (bounds.x_min + bounds.x_max) / 2.0),
                format!("{:.*}", time_decimals, bounds.x_max),
            ];
            x_axis.title(title).labels(labels)
        } else {
            x_axis
        };
        let y_axis = Axis::default()
            .title(series.y_title)
            .style(Style::default().white())
            .bounds([bounds.y_min, bounds.y_max])
            .labels(series.y_labels(bounds, label_width));

        Chart::new(datasets)
            .x_axis(x_axis)
            .y_axis(y_axis)
            .style(self.style)
    }

    /// Draws the x-axis line for a chart that does not render its own labels.
    ///
    /// This is a workaround for a Ratatui limitation. In its current version if an axis doesn't
    /// have labels, it also doesn't render the axis line.
    fn render_x_axis_line(&self, chart_area: Rect, label_width: usize, buf: &mut Buffer) {
        let row = chart_area.bottom();
        let label_width = (label_width as u16).min(chart_area.width / 3);
        let y_axis_x = chart_area.left() + label_width;
        let has_y_axis = y_axis_x + 1 < chart_area.right();
        let graph_left = y_axis_x + u16::from(has_y_axis);

        if graph_left >= chart_area.right() {
            return;
        }

        let style = Style::default().white();
        for x in graph_left..chart_area.right() {
            buf[(x, row)].set_symbol(line::HORIZONTAL).set_style(style);
        }

        if has_y_axis {
            buf[(y_axis_x, row)]
                .set_symbol(line::BOTTOM_LEFT)
                .set_style(style);
        }
    }

    fn render_placeholder(&self, area: Rect, buf: &mut Buffer, text: &str) {
        let layout = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Fill(1),
        ]);
        let [_, line_area, _] = area.layout(&layout);

        Paragraph::new(text)
            .alignment(Alignment::Center)
            .style(self.style)
            .render(line_area, buf);
    }

    fn render_legend(&self, area: Rect, buf: &mut Buffer) {
        let legend = Line::from_iter(SolutionStatus::iter().enumerate().flat_map(
            |(index, solution_status)| {
                let separator = (index > 0).then_some(Span::raw("    "));
                let symbol = Span::styled("■", self.style.fg(Color::from(solution_status)));
                let label = Span::styled(format!(" {}", solution_status.label()), self.style);

                [separator, Some(symbol), Some(label)].into_iter().flatten()
            },
        ))
        .centered();

        Paragraph::new(legend)
            .block(
                Block::new()
                    .border_type(BorderType::LightDoubleDashed)
                    .borders(Borders::TOP),
            )
            .style(self.style)
            .render(area, buf);
    }
}

impl<'a> Widget for PositionPlot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let widget_area = self.block.inner_if_some(area);
        self.block.as_ref().render(area, buf);

        let series = self.series();

        let (charts_area, legend_area) = if widget_area.height < 8 {
            (widget_area, None)
        } else {
            let layout = Layout::vertical([Constraint::Fill(1), Constraint::Length(2)]);
            let [charts_area, legend_area] = layout.areas(widget_area);

            (charts_area, Some(legend_area))
        };

        if let Some(legend_area) = legend_area {
            self.render_legend(legend_area, buf);
        }

        let layout = Layout::vertical([Constraint::Ratio(1, 3); 3]);
        let areas: [Rect; 3] = charts_area.layout(&layout);

        let Some(x_bounds) = PlotBounds::x_bounds(&series, self.data.time_unit.scale()) else {
            self.render_placeholder(charts_area, buf, "Waiting for position data...");
            return;
        };

        let mut charts = Vec::with_capacity(3);
        for (area, series) in areas.into_iter().zip(series) {
            match PlotBounds::for_series(&series, x_bounds) {
                Some(bounds) => charts.push((area, series, bounds)),
                None => self.render_placeholder(area, buf, &format!("No {} data", series.name)),
            }
        }

        let time_decimals = self.data.time_unit.decimals(x_bounds[0], x_bounds[1]);
        let x_label_width = format!("{:.*}", time_decimals, x_bounds[0]).len();
        let label_width = charts
            .iter()
            .map(|(_, series, bounds)| series.y_label_width(*bounds))
            .max()
            .unwrap_or_default()
            .max(x_label_width.saturating_sub(1));

        for (area, series, bounds) in charts {
            let chart = self.series_chart(&series, bounds, label_width, time_decimals);

            if series.show_x_axis || area.height < 2 {
                chart.render(area, buf);
            } else {
                let chart_area = area.resize(Size::new(area.width, area.height - 1));
                self.render_x_axis_line(chart_area, label_width, buf);
                chart.render(chart_area, buf);
            }
        }
    }
}

struct Series<'a> {
    data: &'a SeriesData,
    name: &'a str,
    y_title: &'a str,
    y_decimals: usize,
    min_y_pad: f64,
    show_x_axis: bool,
}

impl<'a> Series<'a> {
    /// Builds one dataset per run of the same solution status.
    fn datasets(&self) -> Vec<Dataset<'a>> {
        self.data
            .runs()
            .map(|run| {
                Dataset::default()
                    .data(run.points)
                    .marker(Marker::from(run.status))
                    .graph_type(GraphType::Line)
                    .fg(Color::from(run.status))
            })
            .collect()
    }

    fn y_labels(&self, bounds: PlotBounds, width: usize) -> [String; 2] {
        self.unpadded_y_labels(bounds)
            .map(|label| format!("{label:>width$}"))
    }

    fn y_label_width(&self, bounds: PlotBounds) -> usize {
        self.unpadded_y_labels(bounds)
            .iter()
            .map(String::len)
            .max()
            .unwrap_or_default()
    }

    fn unpadded_y_labels(&self, bounds: PlotBounds) -> [String; 2] {
        [
            format!("{:.*}", self.y_decimals, bounds.y_min),
            format!("{:.*}", self.y_decimals, bounds.y_max),
        ]
    }
}

fn format_span(span_seconds: f64) -> String {
    if span_seconds >= 3600.0 {
        let hours = span_seconds.div_euclid(3600.0) as i32;
        let seconds = span_seconds.rem_euclid(3600.0) as i32;
        if seconds >= 60 {
            let minutes = seconds / 60;
            let seconds = seconds % 60;
            format!("{} h {} m {} s", hours, minutes, seconds)
        } else if seconds > 0 {
            format!("{} h {} s", hours, seconds)
        } else {
            format!("{} h", hours)
        }
    } else if span_seconds >= 60.0 {
        let minutes = span_seconds.div_euclid(60.0) as i32;
        let seconds = span_seconds.rem_euclid(60.0) as i32;
        if seconds > 0 {
            format!("{} m {} s", minutes, seconds)
        } else {
            format!("{} m", minutes)
        }
    } else {
        let seconds = span_seconds as i32;
        format!("{} s", seconds)
    }
}

/// Unit used to display the time axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeUnit {
    Seconds,
    Minutes,
    Hours,
    Days,
}

impl TimeUnit {
    /// Selects days, hours, minutes or seconds as the time unit based on the maximum seconds count
    /// to provide a better label display.
    fn from_max_seconds(max_seconds: f64) -> Self {
        if max_seconds > 86_400.0 {
            Self::Days
        } else if max_seconds > 3600.0 {
            Self::Hours
        } else if max_seconds > 60.0 {
            Self::Minutes
        } else {
            Self::Seconds
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Seconds => "Time [s]",
            Self::Minutes => "Time [m]",
            Self::Hours => "Time [h]",
            Self::Days => "Time [d]",
        }
    }

    /// Number of decimals needed to keep the axis labels distinct for the given range.
    fn decimals(self, x_min: f64, x_max: f64) -> usize {
        let step = (x_max - x_min) / 2.0;

        (-step.log10()).ceil().clamp(0.0, 4.0) as usize
    }

    /// Number of display units covered by one second.
    fn scale(self) -> f64 {
        match self {
            Self::Seconds => 1.0,
            Self::Minutes => 1.0 / 60.0,
            Self::Hours => 1.0 / 3600.0,
            Self::Days => 1.0 / 86_400.0,
        }
    }
}

/// Unit used to display the altitude axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AltitudeUnit {
    Meters,
    Kilometers,
}

impl AltitudeUnit {
    /// Selects kilometers or meters as the altitude unit based on the maximum altitude to provide a
    /// better label display.
    fn from_max_meters(max_meters: f64) -> Self {
        if max_meters > 1000.0 {
            Self::Kilometers
        } else {
            Self::Meters
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Meters => "Alt [m]",
            Self::Kilometers => "Alt [km]",
        }
    }

    fn decimals(self) -> usize {
        1
    }

    /// Number of display units covered by one meter.
    fn scale(self) -> f64 {
        match self {
            Self::Meters => 1.0,
            Self::Kilometers => 1.0 / 1000.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct PlotBounds {
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
}

impl PlotBounds {
    /// Builds the complete bounds for a single series: the shared x range plus its padded y range.
    fn for_series(series: &Series<'_>, x_bounds: [f64; 2]) -> Option<Self> {
        let bounds = Self::from_points(series.data.points())?;
        let [y_min, y_max] = bounds.y_bounds(series.min_y_pad);

        Some(Self {
            x_min: x_bounds[0],
            x_max: x_bounds[1],
            y_min,
            y_max,
        })
    }

    fn from_points(points: &[(f64, f64)]) -> Option<Self> {
        let (&(x, y), rest) = points.split_first()?;
        let mut bounds = Self {
            x_min: x,
            x_max: x,
            y_min: y,
            y_max: y,
        };

        for &(x, y) in rest {
            bounds.x_min = bounds.x_min.min(x);
            bounds.x_max = bounds.x_max.max(x);
            bounds.y_min = bounds.y_min.min(y);
            bounds.y_max = bounds.y_max.max(y);
        }

        Some(bounds)
    }

    /// Returns the time span shared by all series, expanded to the right by `min_span` when it
    /// would otherwise be degenerate.
    fn x_bounds(series: &[Series<'_>], min_span: f64) -> Option<[f64; 2]> {
        let mut xs = series
            .iter()
            .flat_map(|series| series.data.points().iter().map(|&(x, _)| x));
        let first = xs.next()?;
        let (mut min, mut max) = (first, first);

        for x in xs {
            min = min.min(x);
            max = max.max(x);
        }

        if min < max {
            Some([min, max])
        } else {
            Some([min, min + min_span])
        }
    }

    /// Pads the y range so that a constant or single-valued series remains visible.
    fn y_bounds(self, min_y_pad: f64) -> [f64; 2] {
        let y_pad = ((self.y_max - self.y_min) * 0.05).max(min_y_pad);
        [self.y_min - y_pad, self.y_max + y_pad]
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Styled;

    use super::*;
    use crate::gnss::SolutionType;

    fn sample(
        elapsed: f64,
        latitude: f64,
        longitude: f64,
        altitude: Option<f64>,
        solution_type: SolutionType,
    ) -> NavigationHistorySample {
        NavigationHistorySample {
            elapsed,
            latitude,
            longitude,
            altitude,
            solution_type,
        }
    }

    fn samples(data: &[(f64, f64)], solution_type: SolutionType) -> Vec<NavigationHistorySample> {
        data.iter()
            .map(|&(elapsed, value)| sample(elapsed, value, value, Some(value), solution_type))
            .collect()
    }

    fn position_samples(data: &[(f64, f64, Option<f64>)]) -> Vec<NavigationHistorySample> {
        data.iter()
            .map(|&(elapsed, latitude, altitude)| {
                sample(elapsed, latitude, -150.0, altitude, SolutionType::Sps3D)
            })
            .collect()
    }

    fn series_data(data: &[(f64, f64)]) -> SeriesData {
        let samples = samples(data, SolutionType::Sps3D);

        SeriesData::from_samples(
            &samples,
            |sample| Some((sample.elapsed, sample.latitude)),
            None,
        )
    }

    fn series(data: &SeriesData) -> Series<'_> {
        Series {
            data,
            name: "",
            y_title: "",
            y_decimals: 1,
            min_y_pad: 1.0,
            show_x_axis: false,
        }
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
    fn bounds_do_not_include_zero() {
        let bounds = PlotBounds::from_points(&[(10.0, 53.0), (20.0, 53.1)]).unwrap();

        assert_eq!(bounds.x_min, 10.0);
        assert_eq!(bounds.x_max, 20.0);
        assert_eq!(bounds.y_min, 53.0);
        assert_eq!(bounds.y_max, 53.1);
    }

    #[test]
    fn empty_points_have_no_bounds() {
        assert!(PlotBounds::from_points(&[]).is_none());
        assert!(PlotBounds::x_bounds(&[], 1.0).is_none());
    }

    #[test]
    fn y_bounds_keep_a_single_point_visible() {
        let bounds = PlotBounds::from_points(&[(5.0, 53.0)]).unwrap();
        let [min, max] = bounds.y_bounds(1e-6);

        assert!(min < 53.0);
        assert!(max > 53.0);
    }

    #[test]
    fn y_bounds_are_padded() {
        let bounds = PlotBounds::from_points(&[(10.0, 53.0), (20.0, 53.1)]).unwrap();
        let [min, max] = bounds.y_bounds(1e-6);

        assert!(min < 53.0);
        assert!(max > 53.1);
    }

    #[test]
    fn shared_x_bounds_cover_all_series() {
        let latitude_data = series_data(&[(0.0, 53.0), (100.0, 53.1)]);
        let altitude_data = series_data(&[(50.0, 60.0), (80.0, 60.1)]);
        let series = [series(&latitude_data), series(&altitude_data)];

        assert_eq!(PlotBounds::x_bounds(&series, 1.0), Some([0.0, 100.0]));
    }

    #[test]
    fn shared_x_bounds_keep_a_single_point_visible() {
        let latitude_data = series_data(&[(5.0, 53.0)]);
        let series = [series(&latitude_data)];

        assert_eq!(PlotBounds::x_bounds(&series, 1.0), Some([5.0, 6.0]));
    }

    #[test]
    fn shared_x_bounds_are_not_padded() {
        let latitude_data = series_data(&[(0.0, 53.0), (1.0, 53.1)]);
        let series = [series(&latitude_data)];

        assert_eq!(PlotBounds::x_bounds(&series, 1.0), Some([0.0, 1.0]));
    }

    #[test]
    fn series_bounds_use_the_shared_x_range_and_padded_y_range() {
        let latitude_data = series_data(&[(50.0, 53.0), (60.0, 53.1)]);
        let bounds = PlotBounds::for_series(&series(&latitude_data), [0.0, 100.0]).unwrap();

        assert_eq!((bounds.x_min, bounds.x_max), (0.0, 100.0));
        assert!(bounds.y_min < 53.0);
        assert!(bounds.y_max > 53.1);
    }

    #[test]
    fn empty_series_have_no_bounds() {
        let data = SeriesData::default();

        assert!(PlotBounds::for_series(&series(&data), [0.0, 1.0]).is_none());
    }

    #[test]
    fn y_labels_are_padded_to_a_common_width() {
        let data = series_data(&[(0.0, 1.0), (1.0, 2.0)]);
        let bounds = PlotBounds::from_points(data.points()).unwrap();
        let labels = series(&data).y_labels(bounds, 8);

        assert_eq!(labels[0].len(), 8);
        assert_eq!(labels[1].len(), 8);
    }

    #[test]
    fn units_are_selected_from_the_largest_values() {
        let short = PositionPlotData::from_history(&position_samples(&[
            (0.0, 53.0, Some(50.0)),
            (40.0, 53.1, Some(60.0)),
        ]));

        assert_eq!(short.time_unit, TimeUnit::Seconds);
        assert_eq!(short.altitude_unit, AltitudeUnit::Meters);

        let medium = PositionPlotData::from_history(&position_samples(&[
            (0.0, 53.0, Some(50.0)),
            (61.0, 53.1, Some(60.0)),
        ]));

        assert_eq!(medium.time_unit, TimeUnit::Minutes);
        assert_eq!(medium.altitude_unit, AltitudeUnit::Meters);

        let long = PositionPlotData::from_history(&position_samples(&[
            (0.0, 53.0, Some(50.0)),
            (3601.0, 53.1, Some(1500.0)),
        ]));

        assert_eq!(long.time_unit, TimeUnit::Hours);
        assert_eq!(long.altitude_unit, AltitudeUnit::Kilometers);

        let very_long = PositionPlotData::from_history(&position_samples(&[
            (0.0, 53.0, Some(50.0)),
            (86_401.0, 53.1, Some(60.0)),
        ]));

        assert_eq!(very_long.time_unit, TimeUnit::Days);
        assert_eq!(very_long.altitude_unit, AltitudeUnit::Meters);
    }

    #[test]
    fn from_samples_converts_to_the_selected_units() {
        let data = PositionPlotData::from_history(&position_samples(&[
            (0.0, 53.0, Some(500.0)),
            (7200.0, 53.1, Some(2000.0)),
        ]));

        assert_eq!(data.latitude.points(), &[(0.0, 53.0), (2.0, 53.1)]);
        assert_eq!(data.longitude.points(), &[(0.0, -150.0), (2.0, -150.0)]);
        assert_eq!(data.altitude.points(), &[(0.0, 0.5), (2.0, 2.0)]);
    }

    #[test]
    fn unit_detection_uses_strict_thresholds() {
        assert_eq!(TimeUnit::from_max_seconds(86_400.1), TimeUnit::Days);
        assert_eq!(TimeUnit::from_max_seconds(86_400.0), TimeUnit::Hours);
        assert_eq!(TimeUnit::from_max_seconds(3600.1), TimeUnit::Hours);
        assert_eq!(TimeUnit::from_max_seconds(3600.0), TimeUnit::Minutes);
        assert_eq!(TimeUnit::from_max_seconds(60.1), TimeUnit::Minutes);
        assert_eq!(TimeUnit::from_max_seconds(60.0), TimeUnit::Seconds);
        assert_eq!(AltitudeUnit::from_max_meters(1000.0), AltitudeUnit::Meters);
        assert_eq!(
            AltitudeUnit::from_max_meters(1000.1),
            AltitudeUnit::Kilometers
        );
    }

    #[test]
    fn time_units_select_the_axis_labels() {
        assert_eq!(TimeUnit::Hours.title(), "Time [h]");
        assert_eq!(TimeUnit::Hours.decimals(8.0, 8.0 + 100.0 / 3600.0), 2);

        assert_eq!(TimeUnit::Minutes.title(), "Time [m]");
        assert_eq!(TimeUnit::Minutes.decimals(5.0, 5.0 + 100.0 / 60.0), 1);

        assert_eq!(TimeUnit::Days.title(), "Time [d]");
        assert_eq!(TimeUnit::Days.decimals(3.0, 3.0 + 100.0 / 86_400.0), 4);
    }

    #[test]
    fn altitude_units_select_the_axis_labels() {
        assert_eq!(AltitudeUnit::Kilometers.title(), "Alt [km]");
        assert_eq!(AltitudeUnit::Kilometers.decimals(), 1);
        assert_eq!(AltitudeUnit::Meters.title(), "Alt [m]");
        assert_eq!(AltitudeUnit::Meters.decimals(), 1);
    }

    #[test]
    fn time_decimals_are_capped() {
        assert_eq!(TimeUnit::Days.decimals(3.0, 3.0 + 5.0 / 86_400.0), 4);
    }

    #[test]
    fn time_min_span_is_one_second_in_display_units() {
        assert_eq!(TimeUnit::Seconds.scale(), 1.0);
        assert!((TimeUnit::Hours.scale() - 1.0 / 3600.0).abs() < 1e-12);
        assert!((TimeUnit::Minutes.scale() - 1.0 / 60.0).abs() < 1e-12);
        assert!((TimeUnit::Days.scale() - 1.0 / 86_400.0).abs() < 1e-12);
    }

    #[test]
    fn datasets_use_the_solution_status_style() {
        let samples = [
            sample(0.0, 0.0, 0.0, Some(0.0), SolutionType::Invalid),
            sample(1.0, 1.0, 0.0, Some(1.0), SolutionType::Sps3D),
        ];
        let data = SeriesData::from_samples(
            &samples,
            |sample| Some((sample.elapsed, sample.latitude)),
            None,
        );
        let datasets = series(&data).datasets();

        assert_eq!(
            Styled::style(&datasets[0]).fg,
            Some(Color::from(SolutionStatus::Invalid))
        );
        assert_eq!(
            Styled::style(&datasets[1]).fg,
            Some(Color::from(SolutionStatus::Sps))
        );
    }

    #[test]
    fn plots_share_an_aligned_y_axis() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.1), SolutionType::Sps3D),
            sample(1.0, 53.1, -150.1, Some(0.2), SolutionType::Sps3D),
        ];
        let data = PositionPlotData::from_history(&samples);
        let rendered = render_to_string(PositionPlot::new(&data), 40, 24);

        let lines: Vec<&str> = rendered.lines().collect();
        let axis_columns: Vec<Option<usize>> = (0..3)
            .map(|third| {
                lines[third * 8..(third + 1) * 8]
                    .iter()
                    .find_map(|line| line.chars().position(|c| c == '│'))
            })
            .collect();

        assert!(axis_columns[0].is_some());
        assert_eq!(axis_columns[0], axis_columns[1]);
        assert_eq!(axis_columns[1], axis_columns[2]);
    }

    #[test]
    fn only_the_bottom_plot_renders_the_time_axis() {
        let samples = samples(&[(0.0, 1.0), (1.0, 2.0)], SolutionType::Sps3D);
        let data = PositionPlotData::from_history(&samples);
        let rendered = render_to_string(PositionPlot::new(&data), 40, 24);

        assert_eq!(rendered.matches("Time [s]").count(), 1);
    }

    #[test]
    fn every_plot_renders_an_axis_line() {
        let samples = samples(&[(0.0, 1.0), (1.0, 2.0)], SolutionType::Sps3D);
        let data = PositionPlotData::from_history(&samples);
        let rendered = render_to_string(PositionPlot::new(&data), 40, 24);

        let axis_rows = rendered.lines().filter(|line| line.contains('─')).count();

        assert_eq!(axis_rows, 3);
    }

    #[test]
    fn legend_lists_all_solution_statuses_inside_the_block() {
        let samples = [
            sample(0.0, 0.0, 0.0, Some(1.0), SolutionType::Sps3D),
            sample(1.0, 1.0, 1.0, Some(2.0), SolutionType::Sps3D),
            sample(2.0, 2.0, 2.0, Some(3.0), SolutionType::RtkFixed),
        ];
        let data = PositionPlotData::from_history(&samples);
        let rendered = render_to_string(
            PositionPlot::new(&data).block(Block::new().borders(Borders::ALL)),
            100,
            24,
        );

        for solution_status in SolutionStatus::iter() {
            assert!(
                rendered.contains(solution_status.label()),
                "missing legend entry for {}",
                solution_status.label()
            );
        }
        assert!(rendered.contains('╌'));
    }

    #[test]
    fn legend_is_rendered_without_data() {
        let data = PositionPlotData::default();
        let rendered = render_to_string(PositionPlot::new(&data), 100, 24);

        assert!(rendered.contains("Invalid"));
        assert!(rendered.contains("SPS"));
        assert!(rendered.contains("Propagated"));
    }

    #[test]
    fn legend_is_skipped_in_short_areas() {
        let samples = samples(&[(0.0, 1.0), (1.0, 2.0)], SolutionType::Sps3D);
        let data = PositionPlotData::from_history(&samples);
        let rendered = render_to_string(PositionPlot::new(&data), 60, 6);

        assert!(!rendered.contains("3D"));
    }

    #[test]
    fn empty_plot_renders_a_placeholder() {
        let data = PositionPlotData::default();
        let rendered = render_to_string(PositionPlot::new(&data), 40, 12);

        assert!(rendered.contains("Waiting for position data..."));
    }
}
