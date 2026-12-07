use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::widgets::{Axis, Block, BlockExt, Chart, Dataset, GraphType, Paragraph, Widget};

pub struct PositionPlot<'a> {
    latitude_history: Vec<(f64, f64)>,
    longitude_history: Vec<(f64, f64)>,
    altitude_history: Vec<(f64, f64)>,
    block: Option<Block<'a>>,
    style: Style,
}

impl<'a> PositionPlot<'a> {
    pub fn new() -> Self {
        Self {
            latitude_history: Vec::new(),
            longitude_history: Vec::new(),
            altitude_history: Vec::new(),
            block: None,
            style: Style::default(),
        }
    }

    pub fn with_latitude_plot(mut self, lat_history: Vec<(f64, f64)>) -> Self {
        self.latitude_history = lat_history;
        self
    }

    pub fn with_longitude_plot(mut self, lon_history: Vec<(f64, f64)>) -> Self {
        self.longitude_history = lon_history;
        self
    }

    pub fn with_altitude_plot(mut self, alt_history: Vec<(f64, f64)>) -> Self {
        self.altitude_history = alt_history;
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

    fn series(&self) -> [Series<'_>; 3] {
        [
            Series {
                data: self.latitude_history.as_slice(),
                name: "Latitude",
                y_title: "Lat [°]",
                y_decimals: 1,
                min_y_pad: 1e-6,
            },
            Series {
                data: self.longitude_history.as_slice(),
                name: "Longitude",
                y_title: "Lon [°]",
                y_decimals: 1,
                min_y_pad: 1e-6,
            },
            Series {
                data: self.altitude_history.as_slice(),
                name: "Altitude",
                y_title: "Alt [m]",
                y_decimals: 1,
                min_y_pad: 0.1,
            },
        ]
    }

    fn series_chart<'b>(&self, series: Series<'b>) -> Option<Chart<'b>> {
        let bounds = PlotBounds::from_points(series.data)?.padded(1.0, series.min_y_pad);

        let dataset = Dataset::default()
            .data(series.data)
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .red();

        let x_axis = Axis::default()
            .title("Time [s]")
            .style(Style::default().white())
            .bounds([bounds.x_min, bounds.x_max])
            .labels([
                format!("{:.0}", bounds.x_min),
                format!("{:.0}", bounds.x_max),
            ]);
        let y_axis = Axis::default()
            .title(series.y_title)
            .style(Style::default().white())
            .bounds([bounds.y_min, bounds.y_max])
            .labels([
                format!("{:.*}", series.y_decimals, bounds.y_min),
                format!("{:.*}", series.y_decimals, bounds.y_max),
            ]);

        Some(
            Chart::new(vec![dataset])
                .x_axis(x_axis)
                .y_axis(y_axis)
                .style(self.style),
        )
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

impl<'a> Widget for PositionPlot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let widget_area = self.block.inner_if_some(area);

        self.block.as_ref().render(area, buf);

        let layout = Layout::vertical([Constraint::Ratio(1, 3); 3]);
        let areas: [Rect; 3] = widget_area.layout(&layout);
        let series = self.series();

        if series.iter().all(|series| series.data.is_empty()) {
            self.render_placeholder(widget_area, buf, "Waiting for position data...");
            return;
        }

        for (area, series) in areas.into_iter().zip(series) {
            let name = series.name;
            match self.series_chart(series) {
                Some(chart) => chart.render(area, buf),
                None => self.render_placeholder(area, buf, &format!("No {name} data")),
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
}

#[derive(Debug, Clone, Copy)]
struct PlotBounds {
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
}

impl PlotBounds {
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

    /// Pads the y range at lower and upper bounds, and keeps the x range at the data limits,
    /// expanding it to a minumum range to allow good visualization of single point datasets
    fn padded(self, min_x_span: f64, min_y_pad: f64) -> Self {
        let (x_min, x_max) = if self.x_min < self.x_max {
            (self.x_min, self.x_max)
        } else {
            (self.x_min, self.x_min + min_x_span)
        };
        let y_pad = ((self.y_max - self.y_min) * 0.05).max(min_y_pad);

        Self {
            x_min,
            x_max,
            y_min: self.y_min - y_pad,
            y_max: self.y_max + y_pad,
        }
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

    #[test]
    fn empty_points_have_no_bounds() {
        assert!(PlotBounds::from_points(&[]).is_none());
    }

    #[test]
    fn padding_keeps_a_single_point_visible() {
        let bounds = PlotBounds::from_points(&[(5.0, 53.0)])
            .unwrap()
            .padded(1.0, 1e-6);

        assert_eq!(bounds.x_min, 5.0);
        assert_eq!(bounds.x_max, 6.0);
        assert!(bounds.y_min < 53.0);
        assert!(bounds.y_max > 53.0);
    }

    #[test]
    fn x_bounds_are_not_padded() {
        let bounds = PlotBounds::from_points(&[(10.0, 53.0), (20.0, 53.1)])
            .unwrap()
            .padded(1.0, 1e-6);

        assert_eq!(bounds.x_min, 10.0);
        assert_eq!(bounds.x_max, 20.0);
        assert!(bounds.y_min < 53.0);
        assert!(bounds.y_max > 53.1);
    }

    #[test]
    fn first_sample_starts_at_the_left_edge() {
        let bounds = PlotBounds::from_points(&[(0.0, 53.0), (1.0, 53.1)])
            .unwrap()
            .padded(1.0, 1e-6);

        assert_eq!(bounds.x_min, 0.0);
        assert_eq!(bounds.x_max, 1.0);
    }

    #[test]
    fn empty_plot_renders_a_placeholder() {
        let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
        terminal
            .draw(|frame| frame.render_widget(PositionPlot::new(), frame.area()))
            .unwrap();

        let buffer = terminal.backend().buffer();
        let rendered = (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");

        assert!(rendered.contains("Waiting for position data..."));
    }
}
