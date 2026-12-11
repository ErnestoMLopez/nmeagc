use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect, Size};
use ratatui::style::{Style, Stylize};
use ratatui::symbols::{Marker, line};
use ratatui::widgets::{Axis, Block, BlockExt, Chart, Dataset, GraphType, Paragraph, Widget};

pub struct PositionPlot<'a> {
    latitude_history: Vec<(f64, f64)>,
    longitude_history: Vec<(f64, f64)>,
    altitude_history: Vec<(f64, f64)>,
    time_unit: TimeUnit,
    altitude_unit: AltitudeUnit,
    block: Option<Block<'a>>,
    style: Style,
}

/// Maximum multiple of the nominal sample interval that is still connected by a line.
const ALTITUDE_GAP_FACTOR: f64 = 1.5;

impl<'a> PositionPlot<'a> {
    pub fn new() -> Self {
        Self {
            latitude_history: Vec::new(),
            longitude_history: Vec::new(),
            altitude_history: Vec::new(),
            time_unit: TimeUnit::Seconds,
            altitude_unit: AltitudeUnit::Meters,
            block: None,
            style: Style::default(),
        }
    }

    /// Builds a plot from histories whose time axis is in seconds and whose altitude is in meters,
    /// selecting the display units from the largest value in each dataset.
    pub fn from_histories(
        latitude_history: Vec<(f64, f64)>,
        longitude_history: Vec<(f64, f64)>,
        altitude_history: Vec<(f64, f64)>,
    ) -> Self {
        let max_time = [&latitude_history, &longitude_history, &altitude_history]
            .into_iter()
            .flatten()
            .map(|&(x, _)| x.abs())
            .filter(|x| x.is_finite())
            .fold(0.0, f64::max);
        let max_alt = altitude_history
            .iter()
            .map(|&(_, y)| y.abs())
            .filter(|y| y.is_finite())
            .fold(0.0, f64::max);

        let time_unit = TimeUnit::from_max_seconds(max_time);
        let altitude_unit = AltitudeUnit::from_max_meters(max_alt);

        Self::new()
            .with_time_unit(time_unit)
            .with_altitude_unit(altitude_unit)
            .with_latitude_plot(scale_time(latitude_history, time_unit))
            .with_longitude_plot(scale_time(longitude_history, time_unit))
            .with_altitude_plot(scale_altitude(
                scale_time(altitude_history, time_unit),
                altitude_unit,
            ))
    }

    fn with_latitude_plot(mut self, lat_history: Vec<(f64, f64)>) -> Self {
        self.latitude_history = finite_history(lat_history);
        self
    }

    fn with_longitude_plot(mut self, lon_history: Vec<(f64, f64)>) -> Self {
        self.longitude_history = finite_history(lon_history);
        self
    }

    fn with_altitude_plot(mut self, alt_history: Vec<(f64, f64)>) -> Self {
        self.altitude_history = finite_history(alt_history);
        self
    }

    /// Sets the unit used for the time-axis labels.
    #[must_use = "method moves the value of self and returns the modified value"]
    fn with_time_unit(mut self, unit: TimeUnit) -> Self {
        self.time_unit = unit;
        self
    }

    /// Sets the unit used for the altitude-axis labels.
    #[must_use = "method moves the value of self and returns the modified value"]
    fn with_altitude_unit(mut self, unit: AltitudeUnit) -> Self {
        self.altitude_unit = unit;
        self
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

    /// Smallest positive spacing between consecutive samples across all series. Used to detect
    /// gaps in series whose samples may be missing.
    fn nominal_interval(&self) -> Option<f64> {
        [
            &self.latitude_history,
            &self.longitude_history,
            &self.altitude_history,
        ]
        .into_iter()
        .flat_map(|history| history.windows(2))
        .map(|pair| pair[1].0 - pair[0].0)
        .filter(|interval| *interval > 0.0)
        .reduce(f64::min)
    }

    fn series(&self) -> [Series<'_>; 3] {
        let altitude_max_gap = self
            .nominal_interval()
            .map(|interval| interval * ALTITUDE_GAP_FACTOR);
        let altitude_min_y_pad = unit_span(self.altitude_unit.decimals());

        [
            Series {
                data: self.latitude_history.as_slice(),
                name: "Latitude",
                y_title: "Lat [°]",
                y_decimals: 1,
                min_y_pad: 1e-6,
                max_gap: None,
                show_x_axis: false,
            },
            Series {
                data: self.longitude_history.as_slice(),
                name: "Longitude",
                y_title: "Lon [°]",
                y_decimals: 1,
                min_y_pad: 1e-6,
                max_gap: None,
                show_x_axis: false,
            },
            Series {
                data: self.altitude_history.as_slice(),
                name: "Altitude",
                y_title: self.altitude_unit.title(),
                y_decimals: self.altitude_unit.decimals(),
                min_y_pad: altitude_min_y_pad,
                max_gap: altitude_max_gap,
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
            let span_seconds = (bounds.x_max - bounds.x_min) / self.time_unit.scale();
            let title = format!("{} (span: {span_seconds:.0} s)", self.time_unit.title());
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
}

impl Default for PositionPlot<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Widget for PositionPlot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let widget_area = self.block.inner_if_some(area);

        self.block.as_ref().render(area, buf);

        let layout = Layout::vertical([Constraint::Ratio(1, 3); 3]);
        let areas: [Rect; 3] = widget_area.layout(&layout);
        let series = self.series();

        let Some(x_bounds) = PlotBounds::x_bounds(&series, self.time_unit.scale()) else {
            self.render_placeholder(widget_area, buf, "Waiting for position data...");
            return;
        };

        let mut charts = Vec::with_capacity(3);
        for (area, series) in areas.into_iter().zip(series) {
            match PlotBounds::for_series(&series, x_bounds) {
                Some(bounds) => charts.push((area, series, bounds)),
                None => self.render_placeholder(area, buf, &format!("No {} data", series.name)),
            }
        }

        let time_decimals = self.time_unit.decimals(x_bounds[0], x_bounds[1]);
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
    data: &'a [(f64, f64)],
    name: &'a str,
    y_title: &'a str,
    y_decimals: usize,
    min_y_pad: f64,
    max_gap: Option<f64>,
    show_x_axis: bool,
}

impl<'a> Series<'a> {
    /// Builds one dataset per contiguous run, so gaps larger than `max_gap` are not connected.
    fn datasets(&self) -> Vec<Dataset<'a>> {
        let data = self.data;
        let runs: Vec<&'a [(f64, f64)]> = match self.max_gap {
            Some(max_gap) => {
                let mut runs = Vec::new();
                let mut start = 0;

                for (index, pair) in data.windows(2).enumerate() {
                    if pair[1].0 - pair[0].0 > max_gap {
                        runs.push(&data[start..=index]);
                        start = index + 1;
                    }
                }

                if start < data.len() {
                    runs.push(&data[start..]);
                }

                runs
            }
            None => vec![data],
        };

        runs.into_iter()
            .map(|run| {
                Dataset::default()
                    .data(run)
                    .marker(Marker::Braille)
                    .graph_type(GraphType::Line)
                    .red()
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

/// Converts a history whose x axis is in seconds into the given time unit.
fn scale_time(history: Vec<(f64, f64)>, unit: TimeUnit) -> Vec<(f64, f64)> {
    history
        .into_iter()
        .map(|(seconds, value)| (seconds * unit.scale(), value))
        .collect()
}

/// Converts an altitude history to the given altitude unit
fn scale_altitude(history: Vec<(f64, f64)>, unit: AltitudeUnit) -> Vec<(f64, f64)> {
    history
        .into_iter()
        .map(|(x, y)| (x, y * unit.scale()))
        .collect()
}

/// Span covered by the last displayed digit for the given number of decimals.
fn unit_span(decimals: usize) -> f64 {
    10f64.powi(-(decimals as i32))
}

/// Removes samples with non-finite coordinates so that they cannot corrupt the plot bounds.
fn finite_history(mut history: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    history.retain(|(x, y)| x.is_finite() && y.is_finite());
    history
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
        let bounds = Self::from_points(series.data)?;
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
            .flat_map(|series| series.data.iter().map(|&(x, _)| x));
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

    use super::*;

    #[test]
    fn bounds_do_not_include_zero() {
        let bounds = PlotBounds::from_points(&[(10.0, 53.0), (20.0, 53.1)]).unwrap();

        assert_eq!(bounds.x_min, 10.0);
        assert_eq!(bounds.x_max, 20.0);
        assert_eq!(bounds.y_min, 53.0);
        assert_eq!(bounds.y_max, 53.1);
    }

    fn series(data: &[(f64, f64)]) -> Series<'_> {
        Series {
            data,
            name: "",
            y_title: "",
            y_decimals: 1,
            min_y_pad: 1.0,
            max_gap: None,
            show_x_axis: false,
        }
    }

    fn series_with_gap(data: &[(f64, f64)], max_gap: Option<f64>) -> Series<'_> {
        Series {
            max_gap,
            ..series(data)
        }
    }

    #[test]
    fn non_finite_samples_are_filtered() {
        let plot = PositionPlot::new().with_latitude_plot(vec![
            (0.0, f64::NAN),
            (1.0, 53.0),
            (f64::INFINITY, 53.1),
            (2.0, f64::NEG_INFINITY),
        ]);

        assert_eq!(plot.latitude_history, vec![(1.0, 53.0)]);
    }

    #[test]
    fn nominal_interval_is_the_smallest_positive_spacing() {
        let plot = PositionPlot::new().with_latitude_plot(vec![(0.0, 1.0), (1.0, 2.0), (3.0, 3.0)]);

        assert_eq!(plot.nominal_interval(), Some(1.0));
    }

    #[test]
    fn datasets_split_on_large_gaps() {
        let data = [(0.0, 1.0), (1.0, 2.0), (5.0, 3.0), (6.0, 4.0)];

        assert_eq!(series_with_gap(&data, Some(1.5)).datasets().len(), 2);
    }

    #[test]
    fn datasets_keep_contiguous_data_together() {
        let data = [(0.0, 1.0), (1.0, 2.0), (2.0, 3.0)];

        assert_eq!(series_with_gap(&data, Some(1.5)).datasets().len(), 1);
    }

    #[test]
    fn datasets_without_a_gap_threshold_are_not_split() {
        let data = [(0.0, 1.0), (10.0, 2.0)];

        assert_eq!(series_with_gap(&data, None).datasets().len(), 1);
    }

    #[test]
    fn datasets_keep_single_samples() {
        let data = [(0.0, 1.0)];

        assert_eq!(series_with_gap(&data, Some(1.5)).datasets().len(), 1);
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
        let latitude = [(0.0, 53.0), (100.0, 53.1)];
        let altitude = [(50.0, 60.0), (80.0, 60.1)];
        let series = [series(&latitude), series(&altitude)];

        assert_eq!(PlotBounds::x_bounds(&series, 1.0), Some([0.0, 100.0]));
    }

    #[test]
    fn shared_x_bounds_keep_a_single_point_visible() {
        let latitude = [(5.0, 53.0)];
        let series = [series(&latitude)];

        assert_eq!(PlotBounds::x_bounds(&series, 1.0), Some([5.0, 6.0]));
    }

    #[test]
    fn shared_x_bounds_are_not_padded() {
        let latitude = [(0.0, 53.0), (1.0, 53.1)];
        let series = [series(&latitude)];

        assert_eq!(PlotBounds::x_bounds(&series, 1.0), Some([0.0, 1.0]));
    }

    #[test]
    fn series_bounds_use_the_shared_x_range_and_padded_y_range() {
        let latitude = [(50.0, 53.0), (60.0, 53.1)];
        let bounds = PlotBounds::for_series(&series(&latitude), [0.0, 100.0]).unwrap();

        assert_eq!((bounds.x_min, bounds.x_max), (0.0, 100.0));
        assert!(bounds.y_min < 53.0);
        assert!(bounds.y_max > 53.1);
    }

    #[test]
    fn empty_series_have_no_bounds() {
        assert!(PlotBounds::for_series(&series(&[]), [0.0, 1.0]).is_none());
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
    fn y_labels_are_padded_to_a_common_width() {
        let data = [(0.0, 1.0), (1.0, 2.0)];
        let bounds = PlotBounds::from_points(&data).unwrap();
        let labels = series(&data).y_labels(bounds, 8);

        assert_eq!(labels[0].len(), 8);
        assert_eq!(labels[1].len(), 8);
    }

    #[test]
    fn units_are_selected_from_the_largest_values() {
        let short = PositionPlot::from_histories(
            vec![(0.0, 53.0), (40.0, 53.1)],
            vec![(0.0, -150.0), (40.0, -150.1)],
            vec![(0.0, 50.0), (40.0, 60.0)],
        );

        assert_eq!(short.time_unit, TimeUnit::Seconds);
        assert_eq!(short.altitude_unit, AltitudeUnit::Meters);

        let medium = PositionPlot::from_histories(
            vec![(0.0, 53.0), (61.0, 53.1)],
            vec![(0.0, -150.0), (61.0, -150.1)],
            vec![(0.0, 50.0), (61.0, 60.0)],
        );

        assert_eq!(medium.time_unit, TimeUnit::Minutes);
        assert_eq!(medium.altitude_unit, AltitudeUnit::Meters);

        let long = PositionPlot::from_histories(
            vec![(0.0, 53.0), (3601.0, 53.1)],
            vec![(0.0, -150.0), (3601.0, -150.1)],
            vec![(0.0, 50.0), (3601.0, 1500.0)],
        );

        assert_eq!(long.time_unit, TimeUnit::Hours);
        assert_eq!(long.altitude_unit, AltitudeUnit::Kilometers);

        let very_long = PositionPlot::from_histories(
            vec![(0.0, 53.0), (86_401.0, 53.1)],
            vec![(0.0, -150.0), (86_401.0, -150.1)],
            vec![(0.0, 50.0), (86_401.0, 60.0)],
        );

        assert_eq!(very_long.time_unit, TimeUnit::Days);
        assert_eq!(very_long.altitude_unit, AltitudeUnit::Meters);
    }

    #[test]
    fn from_histories_converts_to_the_selected_units() {
        let plot = PositionPlot::from_histories(
            vec![(0.0, 53.0), (7200.0, 53.1)],
            vec![(0.0, -150.0), (7200.0, -150.1)],
            vec![(0.0, 500.0), (7200.0, 2000.0)],
        );

        assert_eq!(plot.latitude_history, vec![(0.0, 53.0), (2.0, 53.1)]);
        assert_eq!(plot.longitude_history, vec![(0.0, -150.0), (2.0, -150.1)]);
        assert_eq!(plot.altitude_history, vec![(0.0, 0.5), (2.0, 2.0)]);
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
    fn unit_setters_select_the_axis_labels() {
        let plot = PositionPlot::new()
            .with_time_unit(TimeUnit::Hours)
            .with_altitude_unit(AltitudeUnit::Kilometers);

        assert_eq!(plot.time_unit.title(), "Time [h]");
        assert_eq!(plot.time_unit.decimals(8.0, 8.0 + 100.0 / 3600.0), 2);
        assert_eq!(plot.altitude_unit.title(), "Alt [km]");
        assert_eq!(plot.altitude_unit.decimals(), 1);

        let plot = PositionPlot::new()
            .with_time_unit(TimeUnit::Minutes)
            .with_altitude_unit(AltitudeUnit::Meters);

        assert_eq!(plot.time_unit.title(), "Time [m]");
        assert_eq!(plot.time_unit.decimals(5.0, 5.0 + 100.0 / 60.0), 1);
        assert_eq!(plot.altitude_unit.title(), "Alt [m]");
        assert_eq!(plot.altitude_unit.decimals(), 1);

        let plot = PositionPlot::new().with_time_unit(TimeUnit::Days);

        assert_eq!(plot.time_unit.title(), "Time [d]");
        assert_eq!(plot.time_unit.decimals(3.0, 3.0 + 100.0 / 86_400.0), 4);
    }

    #[test]
    fn time_decimals_are_capped() {
        assert_eq!(TimeUnit::Days.decimals(3.0, 3.0 + 5.0 / 86_400.0), 4);
    }

    #[test]
    fn time_min_span_is_one_second_in_display_units() {
        assert_eq!(PositionPlot::new().time_unit.scale(), 1.0);

        let plot = PositionPlot::new().with_time_unit(TimeUnit::Hours);
        assert!((plot.time_unit.scale() - 1.0 / 3600.0).abs() < 1e-12);

        let plot = PositionPlot::new().with_time_unit(TimeUnit::Minutes);
        assert!((plot.time_unit.scale() - 1.0 / 60.0).abs() < 1e-12);

        let plot = PositionPlot::new().with_time_unit(TimeUnit::Days);
        assert!((plot.time_unit.scale() - 1.0 / 86_400.0).abs() < 1e-12);
    }

    #[test]
    fn plots_share_an_aligned_y_axis() {
        let rendered = render_to_string(
            PositionPlot::new()
                .with_latitude_plot(vec![(0.0, 53.0), (1.0, 53.1)])
                .with_longitude_plot(vec![(0.0, -150.0), (1.0, -150.1)])
                .with_altitude_plot(vec![(0.0, 0.1), (1.0, 0.2)]),
            40,
            24,
        );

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
        let history = vec![(0.0, 1.0), (1.0, 2.0)];
        let rendered = render_to_string(
            PositionPlot::new()
                .with_latitude_plot(history.clone())
                .with_longitude_plot(history.clone())
                .with_altitude_plot(history),
            40,
            24,
        );

        assert_eq!(rendered.matches("Time [s]").count(), 1);
    }

    #[test]
    fn every_plot_renders_an_axis_line() {
        let history = vec![(0.0, 1.0), (1.0, 2.0)];
        let rendered = render_to_string(
            PositionPlot::new()
                .with_latitude_plot(history.clone())
                .with_longitude_plot(history.clone())
                .with_altitude_plot(history),
            40,
            24,
        );

        let axis_rows = rendered.lines().filter(|line| line.contains('─')).count();

        assert_eq!(axis_rows, 3);
    }

    #[test]
    fn empty_plot_renders_a_placeholder() {
        let rendered = render_to_string(PositionPlot::new(), 40, 12);

        assert!(rendered.contains("Waiting for position data..."));
    }
}
