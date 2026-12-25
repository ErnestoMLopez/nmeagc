use std::iter;
use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Axis, Block, BlockExt, BorderType, Borders, Chart, Dataset, GraphType, Paragraph, Widget,
};

use crate::frames::{Ellipsoid, Lla, LocalFrame};
use crate::gnss::history::{NavigationHistoryEntry, NavigationHistoryIter};
use crate::widgets::plots::{LengthUnit, SeriesData, SolutionStatus, format_span};

pub struct ScatterPlot<'a> {
    data: ScatterPlotData,
    colormap: Colormap,
    block: Option<Block<'a>>,
    style: Style,
}

impl<'a> ScatterPlot<'a> {
    /// Fixed visible time span for the scatter plot.
    pub const SPAN: Duration = Duration::from_secs(100);

    /// Creates a scatter plot from navigation history entries.
    pub fn from_history(history: &[NavigationHistoryEntry]) -> Self {
        Self::from_history_iter(history.iter(), &ScatterPlotState::default())
    }

    /// Creates a scatter plot from an iterator over navigation history entries and view state.
    pub fn from_history_iter<'b>(
        history: impl Into<NavigationHistoryIter<'b>>,
        state: &ScatterPlotState,
    ) -> Self {
        Self {
            data: ScatterPlotData::from_history_iter(history, state),
            colormap: Colormap::default(),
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
    pub fn colormap(mut self, colormap: Colormap) -> Self {
        self.colormap = colormap;
        self
    }

    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn style<S: Into<Style>>(mut self, style: S) -> Self {
        self.style = style.into();
        self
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

    fn render_legend(&self, area: Rect, buf: &mut Buffer, span_seconds: f64) {
        let gradient = Line::from_iter(
            iter::once(Span::styled("Old ", self.style))
                .chain(
                    (0..SolutionAgeLevel::COUNT)
                        .rev()
                        .flat_map(|level| iter::repeat_n(level, 3))
                        .map(|level| {
                            Span::styled(
                                "█",
                                self.style.fg(self.colormap.color(SolutionAgeLevel(level))),
                            )
                        }),
                )
                .chain(iter::once(Span::styled(
                    format!(" New (span: {})", format_span(span_seconds)),
                    self.style,
                ))),
        )
        .centered();

        let markers = Line::from_iter(Self::MARKER_LEGEND.iter().enumerate().flat_map(
            |(index, &(status, label))| {
                let separator = (index > 0).then_some(Span::raw("    "));
                let symbol = Span::styled(status.glyph(), self.style);
                let label = Span::styled(format!(" {label}"), self.style);

                [separator, Some(symbol), Some(label)].into_iter().flatten()
            },
        ))
        .centered();

        Paragraph::new(Text::from(vec![gradient, markers]))
            .block(
                Block::new()
                    .border_type(BorderType::LightDoubleDashed)
                    .borders(Borders::TOP),
            )
            .style(self.style)
            .render(area, buf);
    }

    /// Height of the scatter plot legend: top border, gradient line, and marker line.
    pub const LEGEND_HEIGHT: u16 = 3;

    /// Marker kinds shown in the scatter plot legend.
    ///
    /// SPS, RTK, and filtered solutions all share the estimated-solution braille marker.
    const MARKER_LEGEND: [(SolutionStatus, &'static str); 4] = [
        (SolutionStatus::Sps, "Estimated"),
        (SolutionStatus::Propagated, "Propagated"),
        (SolutionStatus::Manual, "Manual"),
        (SolutionStatus::Invalid, "Invalid"),
    ];
}

impl<'a> Widget for ScatterPlot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let widget_area = self.block.inner_if_some(area);
        self.block.as_ref().render(area, buf);

        let Some(bound) = self.data.bound() else {
            self.render_placeholder(widget_area, buf, "Waiting for position data...");
            return;
        };

        let span_seconds = self
            .data
            .east_north
            .elapsed_range()
            .map_or(0.0, |(oldest, newest)| newest - oldest);

        let (chart_area, legend_area) = if widget_area.height < 8 {
            (widget_area, None)
        } else {
            let layout =
                Layout::vertical([Constraint::Fill(1), Constraint::Length(Self::LEGEND_HEIGHT)]);
            let [chart_area, legend_area] = layout.areas(widget_area);

            (chart_area, Some(legend_area))
        };

        if let Some(legend_area) = legend_area {
            self.render_legend(legend_area, buf, span_seconds);
        }

        let datasets = self
            .data
            .group_points()
            .into_iter()
            .map(|((status, level), points)| {
                Dataset::default()
                    .data(points)
                    .marker(Marker::from(status))
                    .graph_type(GraphType::Scatter)
                    .fg(self.colormap.color(level))
            })
            .collect::<Vec<_>>();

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

        Chart::new(datasets)
            .x_axis(x_axis)
            .y_axis(y_axis)
            .style(self.style)
            .render(chart_area, buf);
    }
}

/// A contiguous slice of scatter points sharing a solution status and relative age level.
type ScatterGroup<'a> = ((SolutionStatus, SolutionAgeLevel), &'a [(f64, f64)]);

struct ScatterPlotData {
    east_north: SeriesData,
    length_unit: LengthUnit,
    bound: Option<f64>,
}

impl ScatterPlotData {
    #[cfg(test)]
    fn from_history(history: &[NavigationHistoryEntry]) -> Self {
        Self::from_history_iter(history.iter(), &ScatterPlotState::default())
    }

    /// Builds plot data anchored at the newest history entry, selecting the display unit from
    /// the largest horizontal extent in the history.
    fn from_history_iter<'a>(
        history: impl Into<NavigationHistoryIter<'a>>,
        state: &ScatterPlotState,
    ) -> Self {
        let history = history.into();
        let origin = history
            .clone()
            .next_back()
            .map(|entry| {
                Lla::new(
                    entry.latitude(),
                    entry.longitude(),
                    entry.altitude().unwrap_or_default(),
                )
            })
            .unwrap_or_default();

        let local_frame = LocalFrame::new(origin, Ellipsoid::WGS84);

        let mut data = SeriesData::from_samples_iter(history, |entry| {
            let lla = Lla::new(
                entry.latitude(),
                entry.longitude(),
                entry.altitude().unwrap_or_default(),
            );
            let enu = local_frame.lla_to_enu(lla);
            Some((enu.east, enu.north))
        });

        let max_extent = data
            .points()
            .iter()
            .flat_map(|(east, north)| [east.abs(), north.abs()])
            .fold(0.0, f64::max);
        let length_unit = LengthUnit::from_max_meters(max_extent);
        let scale = length_unit.scale();

        data.scale_x(scale);
        data.scale_y(scale);

        Self {
            east_north: data,
            length_unit,
            bound: state.bound.filter(|bound| bound.is_finite()),
        }
    }

    /// Returns the half-width of the square plotting area, or `None` when there are no points.
    fn bound(&self) -> Option<f64> {
        const MIN_BOUND: f64 = 0.1;

        if self.east_north.points().is_empty() {
            return None;
        }

        if let Some(bound_meters) = self.bound {
            return Some((bound_meters * self.length_unit.scale()).max(MIN_BOUND));
        }

        let extent = self
            .east_north
            .points()
            .iter()
            .flat_map(|(east, north)| [east.abs(), north.abs()])
            .fold(0.0, f64::max);

        let padded = 1.05 * extent;
        let rounded = (padded * 10.0).ceil() / 10.0;

        Some(rounded.max(MIN_BOUND))
    }

    /// Groups points by their solution status and relative age level, borrowing directly from the
    /// series points.
    ///
    /// Each returned slice is a maximal contiguous segment within a run with the same solution
    /// status and age level. Groups stay in chronological order, which keeps rendering
    /// deterministic so overlapping points do not flicker between datasets, and lets newer points
    /// paint over older ones on shared cells. A key split across run boundaries may appear in
    /// multiple datasets.
    fn group_points(&self) -> Vec<ScatterGroup<'_>> {
        let Some((oldest, newest)) = self.east_north.elapsed_range() else {
            return Vec::new();
        };

        let mut groups = Vec::new();

        for run in self.east_north.runs() {
            let mut start = 0;
            let mut current_key = None;

            for (index, &elapsed) in run.elapsed.iter().enumerate() {
                let key = (
                    run.status,
                    SolutionAgeLevel::from_elapsed(elapsed, oldest, newest),
                );
                if let Some(current_key) = current_key
                    && current_key != key
                {
                    groups.push((current_key, &run.points[start..index]));
                    start = index;
                }
                current_key = Some(key);
            }

            if let Some(key) = current_key {
                groups.push((key, &run.points[start..]));
            }
        }

        groups
    }
}

/// State for the construction and rendering of a [`ScatterPlot`]
#[derive(Debug, Default)]
pub struct ScatterPlotState {
    /// Manual half-width of the square plot in meters; `None` selects an automatic bound.
    pub bound: Option<f64>,
}

/// Relative age level of a scatter point, where zero is newest and [`Self::COUNT`] - 1 is oldest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SolutionAgeLevel(u8);

impl SolutionAgeLevel {
    /// Number of color levels used to represent the relative age of scatter points.
    const COUNT: u8 = 8;

    fn from_elapsed(elapsed: f64, oldest: f64, newest: f64) -> Self {
        let span = newest - oldest;
        if !span.is_finite() || span <= 0.0 {
            return Self(0);
        }

        let age_ratio = ((newest - elapsed) / span).clamp(0.0, 1.0);
        Self((age_ratio * f64::from(Self::COUNT - 1)).round() as u8)
    }
}

/// Colormap used to color scatter points by relative age.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Colormap {
    /// MATLAB Turbo colormap.
    #[default]
    Turbo,
    /// Jet colormap, from bright red for the newest points to dark blue for the oldest.
    Jet,
    /// Viridis colormap, from yellow for the newest points to dark purple for the oldest.
    Viridis,
}

impl Colormap {
    fn color(self, level: SolutionAgeLevel) -> Color {
        let age_ratio = f64::from(level.0.min(SolutionAgeLevel::COUNT - 1))
            / f64::from(SolutionAgeLevel::COUNT - 1);

        match self {
            Self::Jet => Colormap::jet(age_ratio),
            Self::Turbo => Colormap::turbo(age_ratio),
            Self::Viridis => Colormap::viridis(age_ratio),
        }
    }

    /// A modified version of MATLAB Jet color map, clamped to bright red
    fn jet(age_ratio: f64) -> Color {
        let jet_position = (1.0 - age_ratio) * Colormap::JET_AGE_CLAMP;
        let channel = |offset: f64| {
            ((1.5 - (4.0 * jet_position - offset).abs()).clamp(0.0, 1.0) * 255.0).round() as u8
        };

        Color::Rgb(channel(3.0), channel(2.0), channel(1.0))
    }

    /// An approximated version of MATLAB Turbo color map with its official polynomial fit.
    fn turbo(age_ratio: f64) -> Color {
        let x = 1.0 - age_ratio;
        let v4 = [1.0, x, x * x, x * x * x];
        let v2 = [x * x * x * x, x * x * x * x * x];
        let channel = |coeffs4: [f64; 4], coeffs2: [f64; 2]| {
            let value = coeffs4
                .iter()
                .zip(v4)
                .chain(coeffs2.iter().zip(v2))
                .map(|(&coefficient, value)| coefficient * value)
                .sum::<f64>();
            (value.clamp(0.0, 1.0) * 255.0).round() as u8
        };

        Color::Rgb(
            channel(
                [0.13572138, 4.61539260, -42.66032258, 132.13108234],
                [-152.94239396, 59.28637943],
            ),
            channel(
                [0.09140261, 2.19418839, 4.84296658, -14.18503333],
                [4.27729857, 2.82956604],
            ),
            channel(
                [0.10667330, 12.64194608, -60.58204836, 110.36276771],
                [-89.90310912, 27.34824973],
            ),
        )
    }

    /// Matplotlib's Viridis color map.
    fn viridis(age_ratio: f64) -> Color {
        let position = ((1.0 - age_ratio.clamp(0.0, 1.0)) * 255.0).round() as usize;
        let color = Colormap::VIRIDIS[position.min(Colormap::VIRIDIS.len() - 1)];

        Color::Rgb(
            ((color >> 16) & 0xff) as u8,
            ((color >> 8) & 0xff) as u8,
            (color & 0xff) as u8,
        )
    }

    /// Position on the Jet colormap corresponding to the newest (bright red) points.
    ///
    /// Standard Jet continues to dark red above this point, so clamping here keeps the newest
    /// samples bright red while still reaching the dark blue end of the scale for the oldest
    /// samples.
    const JET_AGE_CLAMP: f64 = 0.875;

    /// Matplotlib's 256-entry Viridis palette, packed as `0xRRGGBB`.
    const VIRIDIS: [u32; 256] = [
        0x440154, 0x440256, 0x450457, 0x450559, 0x46075a, 0x46085c, 0x460a5d, 0x460b5e, 0x470d60,
        0x470e61, 0x471063, 0x471164, 0x471365, 0x481467, 0x481668, 0x481769, 0x48186a, 0x481a6c,
        0x481b6d, 0x481c6e, 0x481d6f, 0x481f70, 0x482071, 0x482173, 0x482374, 0x482475, 0x482576,
        0x482677, 0x482878, 0x482979, 0x472a7a, 0x472c7a, 0x472d7b, 0x472e7c, 0x472f7d, 0x46307e,
        0x46327e, 0x46337f, 0x463480, 0x453581, 0x453781, 0x453882, 0x443983, 0x443a83, 0x443b84,
        0x433d84, 0x433e85, 0x423f85, 0x424086, 0x424186, 0x414287, 0x414487, 0x404588, 0x404688,
        0x3f4788, 0x3f4889, 0x3e4989, 0x3e4a89, 0x3e4c8a, 0x3d4d8a, 0x3d4e8a, 0x3c4f8a, 0x3c508b,
        0x3b518b, 0x3b528b, 0x3a538b, 0x3a548c, 0x39558c, 0x39568c, 0x38588c, 0x38598c, 0x375a8c,
        0x375b8d, 0x365c8d, 0x365d8d, 0x355e8d, 0x355f8d, 0x34608d, 0x34618d, 0x33628d, 0x33638d,
        0x32648e, 0x32658e, 0x31668e, 0x31678e, 0x31688e, 0x30698e, 0x306a8e, 0x2f6b8e, 0x2f6c8e,
        0x2e6d8e, 0x2e6e8e, 0x2e6f8e, 0x2d708e, 0x2d718e, 0x2c718e, 0x2c728e, 0x2c738e, 0x2b748e,
        0x2b758e, 0x2a768e, 0x2a778e, 0x2a788e, 0x29798e, 0x297a8e, 0x297b8e, 0x287c8e, 0x287d8e,
        0x277e8e, 0x277f8e, 0x27808e, 0x26818e, 0x26828e, 0x26828e, 0x25838e, 0x25848e, 0x25858e,
        0x24868e, 0x24878e, 0x23888e, 0x23898e, 0x238a8d, 0x228b8d, 0x228c8d, 0x228d8d, 0x218e8d,
        0x218f8d, 0x21908d, 0x21918c, 0x20928c, 0x20928c, 0x20938c, 0x1f948c, 0x1f958b, 0x1f968b,
        0x1f978b, 0x1f988b, 0x1f998a, 0x1f9a8a, 0x1e9b8a, 0x1e9c89, 0x1e9d89, 0x1f9e89, 0x1f9f88,
        0x1fa088, 0x1fa188, 0x1fa187, 0x1fa287, 0x20a386, 0x20a486, 0x21a585, 0x21a685, 0x22a785,
        0x22a884, 0x23a983, 0x24aa83, 0x25ab82, 0x25ac82, 0x26ad81, 0x27ad81, 0x28ae80, 0x29af7f,
        0x2ab07f, 0x2cb17e, 0x2db27d, 0x2eb37c, 0x2fb47c, 0x31b57b, 0x32b67a, 0x34b679, 0x35b779,
        0x37b878, 0x38b977, 0x3aba76, 0x3bbb75, 0x3dbc74, 0x3fbc73, 0x40bd72, 0x42be71, 0x44bf70,
        0x46c06f, 0x48c16e, 0x4ac16d, 0x4cc26c, 0x4ec36b, 0x50c46a, 0x52c569, 0x54c568, 0x56c667,
        0x58c765, 0x5ac864, 0x5cc863, 0x5ec962, 0x60ca60, 0x63cb5f, 0x65cb5e, 0x67cc5c, 0x69cd5b,
        0x6ccd5a, 0x6ece58, 0x70cf57, 0x73d056, 0x75d054, 0x77d153, 0x7ad151, 0x7cd250, 0x7fd34e,
        0x81d34d, 0x84d44b, 0x86d549, 0x89d548, 0x8bd646, 0x8ed645, 0x90d743, 0x93d741, 0x95d840,
        0x98d83e, 0x9bd93c, 0x9dd93b, 0xa0da39, 0xa2da37, 0xa5db36, 0xa8db34, 0xaadc32, 0xaddc30,
        0xb0dd2f, 0xb2dd2d, 0xb5de2b, 0xb8de29, 0xbade28, 0xbddf26, 0xc0df25, 0xc2df23, 0xc5e021,
        0xc8e020, 0xcae11f, 0xcde11d, 0xd0e11c, 0xd2e21b, 0xd5e21a, 0xd8e219, 0xdae319, 0xdde318,
        0xdfe318, 0xe2e418, 0xe5e419, 0xe7e419, 0xeae51a, 0xece51b, 0xefe51c, 0xf1e51d, 0xf4e61e,
        0xf6e620, 0xf8e621, 0xfbe723, 0xfde725,
    ];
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
        NavigationHistoryEntry::new(
            DateTime::from_timestamp(0, 0).unwrap(),
            latitude,
            longitude,
            altitude,
            solution_type,
        )
        .with_elapsed(elapsed)
    }

    fn buffer_to_string(buffer: &Buffer) -> String {
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn render_to_string(widget: impl Widget, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| frame.render_widget(widget, frame.area()))
            .unwrap();

        buffer_to_string(terminal.backend().buffer())
    }

    fn data_with_extent(extent: f64) -> ScatterPlotData {
        let samples = [sample(0.0, 0.0, 0.0, Some(0.0), SolutionType::Sps3D)];
        ScatterPlotData {
            east_north: SeriesData::from_samples(&samples, |_| Some((0.0, extent))),
            length_unit: LengthUnit::Meters,
            bound: None,
        }
    }

    #[test]
    fn empty_history_renders_a_placeholder() {
        let rendered = render_to_string(ScatterPlot::from_history(&[]), 40, 12);

        assert!(rendered.contains("Waiting for position data..."));
    }

    #[test]
    fn newest_entry_is_the_origin() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(10.0), SolutionType::Sps3D),
            sample(1.0, 53.001, -150.0, Some(10.0), SolutionType::Sps3D),
        ];
        let data = ScatterPlotData::from_history(&samples);
        let newest = data.east_north.points()[1];

        assert!(newest.0.abs() < 1e-6);
        assert!(newest.1.abs() < 1e-6);
        assert!(data.east_north.points()[0].1 < 0.0);
    }

    #[test]
    fn iterator_construction_matches_slice_construction() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(10.0), SolutionType::Sps3D),
            sample(1.0, 53.001, -150.0, Some(20.0), SolutionType::RtkFixed),
        ];
        let by_slice = ScatterPlot::from_history(&samples);
        let by_iter = ScatterPlot::from_history_iter(samples.iter(), &ScatterPlotState::default());

        assert_eq!(
            by_slice.data.east_north.points(),
            by_iter.data.east_north.points()
        );
        assert_eq!(by_slice.data.length_unit, by_iter.data.length_unit);
    }

    #[test]
    fn units_are_selected_from_the_track_extent() {
        let short = ScatterPlotData::from_history(&[
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.001, -150.0, Some(0.0), SolutionType::Sps3D),
        ]);
        assert_eq!(short.length_unit, LengthUnit::Meters);
        assert!(short.east_north.points()[0].1 < -10.0);

        let long = ScatterPlotData::from_history(&[
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.02, -150.0, Some(0.0), SolutionType::Sps3D),
        ]);
        assert_eq!(long.length_unit, LengthUnit::Kilometers);
        assert!(long.east_north.points()[0].1 < -1.0);
    }

    #[test]
    fn bounds_round_to_the_nearest_tenth_with_a_margin() {
        assert_eq!(data_with_extent(3.2).bound(), Some(3.4));
        assert_eq!(data_with_extent(120.0).bound(), Some(126.0));
        assert_eq!(data_with_extent(180.0).bound(), Some(189.0));
    }

    #[test]
    fn manual_bound_overrides_auto_fit_in_meters() {
        assert_eq!(ScatterPlotState::default().bound, None);

        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.001, -150.0, Some(0.0), SolutionType::Sps3D),
        ];
        let plot =
            ScatterPlot::from_history_iter(samples.iter(), &ScatterPlotState { bound: Some(50.0) });
        assert_eq!(plot.data.length_unit, LengthUnit::Meters);
        assert_eq!(plot.data.bound(), Some(50.0));

        let long_samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.02, -150.0, Some(0.0), SolutionType::Sps3D),
        ];
        let long_plot = ScatterPlot::from_history_iter(
            long_samples.iter(),
            &ScatterPlotState {
                bound: Some(2000.0),
            },
        );
        assert_eq!(long_plot.data.length_unit, LengthUnit::Kilometers);
        assert_eq!(long_plot.data.bound(), Some(2.0));
    }

    #[test]
    fn bounds_keep_a_visible_minimum_and_cover_the_extent() {
        assert_eq!(data_with_extent(0.0).bound(), Some(0.1));
        assert_eq!(data_with_extent(0.11).bound(), Some(0.2));
    }

    #[test]
    fn age_levels_span_the_oldest_and_newest_points() {
        assert_eq!(
            SolutionAgeLevel::from_elapsed(80.0, 0.0, 80.0),
            SolutionAgeLevel(0)
        );
        assert_eq!(
            SolutionAgeLevel::from_elapsed(0.0, 0.0, 80.0),
            SolutionAgeLevel(SolutionAgeLevel::COUNT - 1)
        );
        assert_eq!(
            SolutionAgeLevel::from_elapsed(40.0, 0.0, 80.0),
            SolutionAgeLevel(4)
        );
        assert_eq!(
            SolutionAgeLevel::from_elapsed(5.0, 5.0, 5.0),
            SolutionAgeLevel(0)
        );
    }

    #[test]
    fn age_colors_follow_a_jet_scale_from_newest_to_oldest() {
        let color = |level| Colormap::Jet.color(SolutionAgeLevel(level));

        assert_eq!(color(0), Color::Rgb(255, 0, 0));
        assert_eq!(color(2), Color::Rgb(255, 255, 0));
        assert_eq!(color(4), Color::Rgb(0, 255, 255));
        assert_eq!(color(SolutionAgeLevel::COUNT - 1), Color::Rgb(0, 0, 128));
        assert_ne!(color(0), color(1));
    }

    #[test]
    fn age_colors_follow_a_turbo_scale_from_newest_to_oldest() {
        let expected = [
            Color::Rgb(144, 13, 0),
            Color::Rgb(212, 55, 15),
            Color::Rgb(255, 153, 33),
            Color::Rgb(205, 232, 57),
            Color::Rgb(96, 252, 114),
            Color::Rgb(38, 208, 204),
            Color::Rgb(64, 118, 245),
            Color::Rgb(35, 23, 27),
        ];

        for (level, expected) in expected.into_iter().enumerate() {
            assert_eq!(
                Colormap::Turbo.color(SolutionAgeLevel(level as u8)),
                expected
            );
        }
        assert_eq!(Colormap::default(), Colormap::Turbo);
    }

    #[test]
    fn age_colors_follow_a_viridis_scale_from_newest_to_oldest() {
        let expected = [
            Color::Rgb(253, 231, 37),
            Color::Rgb(160, 218, 57),
            Color::Rgb(74, 193, 109),
            Color::Rgb(31, 161, 135),
            Color::Rgb(39, 127, 142),
            Color::Rgb(54, 92, 141),
            Color::Rgb(70, 50, 126),
            Color::Rgb(68, 1, 84),
        ];

        for (level, expected) in expected.into_iter().enumerate() {
            assert_eq!(
                Colormap::Viridis.color(SolutionAgeLevel(level as u8)),
                expected
            );
        }
    }

    #[test]
    fn colormap_builder_selects_the_color_scale() {
        let plot = ScatterPlot::from_history(&[]).colormap(Colormap::Jet);

        assert_eq!(plot.colormap, Colormap::Jet);
        assert_eq!(ScatterPlot::from_history(&[]).colormap, Colormap::Turbo);
    }

    #[test]
    fn points_are_grouped_by_status_and_age() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(10.0, 53.0001, -150.0, Some(0.0), SolutionType::RtkFixed),
            sample(20.0, 53.0002, -150.0, Some(0.0), SolutionType::Extrapolated),
            sample(30.0, 53.0003, -150.0, Some(0.0), SolutionType::Manual),
            sample(40.0, 53.0004, -150.0, Some(0.0), SolutionType::Invalid),
        ];
        let data = ScatterPlotData::from_history(&samples);
        let groups = data.group_points();
        let counts: std::collections::HashMap<_, _> = groups
            .iter()
            .map(|&(group, points)| (group, points.len()))
            .collect();
        let keys: Vec<_> = groups.iter().map(|&(group, _)| group).collect();

        assert_eq!(counts.len(), 5);
        assert_eq!(
            counts.get(&(SolutionStatus::Sps, SolutionAgeLevel(7))),
            Some(&1)
        );
        assert_eq!(
            counts.get(&(SolutionStatus::Rtk, SolutionAgeLevel(5))),
            Some(&1)
        );
        assert_eq!(
            counts.get(&(SolutionStatus::Propagated, SolutionAgeLevel(4))),
            Some(&1)
        );
        assert_eq!(
            counts.get(&(SolutionStatus::Manual, SolutionAgeLevel(2))),
            Some(&1)
        );
        assert_eq!(
            counts.get(&(SolutionStatus::Invalid, SolutionAgeLevel(0))),
            Some(&1)
        );
        assert_eq!(
            keys,
            [
                (SolutionStatus::Sps, SolutionAgeLevel(7)),
                (SolutionStatus::Rtk, SolutionAgeLevel(5)),
                (SolutionStatus::Propagated, SolutionAgeLevel(4)),
                (SolutionStatus::Manual, SolutionAgeLevel(2)),
                (SolutionStatus::Invalid, SolutionAgeLevel(0)),
            ]
        );
    }

    #[test]
    fn contiguous_groups_borrow_points_without_copying() {
        let samples: Vec<_> = (0..16)
            .map(|elapsed| {
                sample(
                    f64::from(elapsed),
                    53.0 + f64::from(elapsed) * 0.0001,
                    -150.0,
                    Some(0.0),
                    SolutionType::Sps3D,
                )
            })
            .collect();
        let data = ScatterPlotData::from_history(&samples);
        let points = data.east_north.points();
        let groups = data.group_points();

        assert_eq!(groups[0].0, (SolutionStatus::Sps, SolutionAgeLevel(7)));
        assert_eq!(groups[0].1.len(), 2);
        assert_eq!(groups[0].1.as_ptr(), points.as_ptr());
        assert_eq!(groups[0].1, &points[..2]);
    }

    #[test]
    fn bounds_cover_the_largest_coordinate() {
        let samples = [
            sample(0.0, 0.0, 0.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 0.0, 0.0, Some(0.0), SolutionType::Sps3D),
        ];
        let data = ScatterPlotData {
            east_north: SeriesData::from_samples(&samples, |sample| {
                Some((sample.elapsed() * 3.2, sample.elapsed() * -3.2))
            }),
            length_unit: LengthUnit::Meters,
            bound: None,
        };

        assert_eq!(data.bound(), Some(3.4));
    }

    #[test]
    fn render_uses_solution_markers_and_age_colors() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(10.0, 53.0002, -150.0, Some(0.0), SolutionType::RtkFixed),
            sample(20.0, 53.0004, -150.0, Some(0.0), SolutionType::Extrapolated),
            sample(30.0, 53.0006, -150.0, Some(0.0), SolutionType::Manual),
            sample(40.0, 53.0008, -150.0, Some(0.0), SolutionType::Invalid),
        ];
        let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
        terminal
            .draw(|frame| {
                frame.render_widget(ScatterPlot::from_history(&samples), frame.area());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let chart_cells =
            &buffer.content()[..usize::from(buffer.area.height - ScatterPlot::LEGEND_HEIGHT)
                * usize::from(buffer.area.width)];
        let colormap = Colormap::default();

        assert!(
            chart_cells
                .iter()
                .any(|cell| cell.fg == colormap.color(SolutionAgeLevel(7)))
        );
        assert!(
            chart_cells
                .iter()
                .any(|cell| cell.fg == colormap.color(SolutionAgeLevel(0)))
        );
        assert!(chart_cells.iter().any(|cell| cell.symbol() == "■"));
        assert!(chart_cells.iter().any(|cell| cell.symbol() == "x"));
        assert!(chart_cells.iter().any(|cell| cell.symbol() == "•"));
    }

    #[test]
    fn render_uses_the_selected_colormap() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(10.0, 53.0002, -150.0, Some(0.0), SolutionType::RtkFixed),
        ];
        let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
        terminal
            .draw(|frame| {
                frame.render_widget(
                    ScatterPlot::from_history(&samples).colormap(Colormap::Viridis),
                    frame.area(),
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let chart_cells =
            &buffer.content()[..usize::from(buffer.area.height - ScatterPlot::LEGEND_HEIGHT)
                * usize::from(buffer.area.width)];

        assert!(
            chart_cells
                .iter()
                .any(|cell| cell.fg == Colormap::Viridis.color(SolutionAgeLevel(7)))
        );
        assert!(
            chart_cells
                .iter()
                .any(|cell| cell.fg == Colormap::Viridis.color(SolutionAgeLevel(0)))
        );
    }

    #[test]
    fn legend_renders_gradient_span_and_markers() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(40.0, 53.0008, -150.0, Some(0.0), SolutionType::Invalid),
        ];
        let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
        terminal
            .draw(|frame| {
                frame.render_widget(ScatterPlot::from_history(&samples), frame.area());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let legend_top = buffer.area.height - ScatterPlot::LEGEND_HEIGHT;

        let gradient: Vec<_> = (0..buffer.area.width)
            .map(|x| &buffer[(x, legend_top + 1)])
            .filter(|cell| cell.symbol() == "█")
            .map(|cell| cell.fg)
            .collect();
        let expected: Vec<_> = (0..SolutionAgeLevel::COUNT)
            .rev()
            .flat_map(|level| {
                let color = Colormap::default().color(SolutionAgeLevel(level));
                [color; 3]
            })
            .collect();
        assert_eq!(gradient, expected);

        let marker_row: String = (0..buffer.area.width)
            .map(|x| buffer[(x, legend_top + 2)].symbol())
            .collect();
        assert!(marker_row.contains("⣿ Estimated"));
        assert!(marker_row.contains("• Propagated"));
        assert!(marker_row.contains("■ Manual"));
        assert!(marker_row.contains("x Invalid"));

        let rendered = buffer_to_string(buffer);
        assert!(rendered.contains("Old "));
        assert!(rendered.contains("New (span: 40 s)"));
        assert!(rendered.contains('╌'));
    }

    #[test]
    fn legend_uses_the_selected_colormap() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(40.0, 53.0008, -150.0, Some(0.0), SolutionType::Sps3D),
        ];
        let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
        terminal
            .draw(|frame| {
                frame.render_widget(
                    ScatterPlot::from_history(&samples).colormap(Colormap::Viridis),
                    frame.area(),
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let legend_top = buffer.area.height - ScatterPlot::LEGEND_HEIGHT;

        let gradient: Vec<_> = (0..buffer.area.width)
            .map(|x| &buffer[(x, legend_top + 1)])
            .filter(|cell| cell.symbol() == "█")
            .map(|cell| cell.fg)
            .collect();
        let expected: Vec<_> = (0..SolutionAgeLevel::COUNT)
            .rev()
            .flat_map(|level| {
                let color = Colormap::Viridis.color(SolutionAgeLevel(level));
                [color; 3]
            })
            .collect();
        assert_eq!(gradient, expected);
    }

    #[test]
    fn legend_is_skipped_in_short_areas() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.0001, -150.0, Some(0.0), SolutionType::Sps3D),
        ];
        let rendered = render_to_string(ScatterPlot::from_history(&samples), 60, 7);

        assert!(!rendered.contains("Estimated"));
        assert!(!rendered.contains("span"));
    }

    #[test]
    fn axes_use_the_selected_unit_and_three_labels() {
        let samples = [
            sample(0.0, 53.0, -150.0, Some(0.0), SolutionType::Sps3D),
            sample(1.0, 53.001, -150.0, Some(0.0), SolutionType::Sps3D),
        ];
        let plot = ScatterPlot::from_history(&samples);
        let bound = plot.data.bound().unwrap();
        let rendered = render_to_string(plot, 60, 20);

        assert!(rendered.contains("East [m]"));
        assert!(rendered.contains("North [m]"));
        assert!(rendered.contains(&format!("{:.1}", -bound)));
        assert!(rendered.contains("0.0"));
        assert!(rendered.contains(&format!("{:.1}", bound)));
    }
}
