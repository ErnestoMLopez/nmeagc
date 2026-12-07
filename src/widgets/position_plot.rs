use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::widgets::{Axis, Block, BlockExt, Chart, Dataset, GraphType, Widget};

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
}

impl<'a> Widget for PositionPlot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let widget_area = self.block.inner_if_some(area);

        self.block.as_ref().render(area, buf);

        let layout = Layout::vertical([Constraint::Ratio(1, 3); 3]);
        let [lat_area, lon_area, alt_area] = widget_area.layout(&layout);

        let lat_dataset = Dataset::default()
            // .name("Latitude [°]")
            .data(self.latitude_history.as_slice())
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .red();
        let lon_dataset = Dataset::default()
            // .name("Longitude [°]")
            .data(self.longitude_history.as_slice())
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .red();
        let alt_dataset = Dataset::default()
            // .name("Altitude [m]")
            .data(self.altitude_history.as_slice())
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .red();

        let lat_bounds = PlotBounds::from_points(&self.latitude_history);
        let lon_bounds = PlotBounds::from_points(&self.longitude_history);
        let alt_bounds = PlotBounds::from_points(&self.altitude_history);

        let lat_x_axis = Axis::default()
            .title("Time [s]")
            .style(Style::default().white())
            .bounds([lat_bounds.x_min, lat_bounds.x_max])
            .labels([
                format!("{:.0}", lat_bounds.x_min),
                format!("{:.0}", lat_bounds.x_max),
            ]);
        let lat_y_axis = Axis::default()
            .title("Lat [°]")
            .style(Style::default().white())
            .bounds([lat_bounds.y_min, lat_bounds.y_max])
            .labels([
                format!("{:.1}", lat_bounds.y_min),
                format!("{:.1}", lat_bounds.y_max),
            ]);

        let lon_x_axis = Axis::default()
            .title("Time [s]")
            .style(Style::default().white())
            .bounds([lon_bounds.x_min, lon_bounds.x_max])
            .labels([
                format!("{:.0}", lon_bounds.x_min),
                format!("{:.0}", lon_bounds.x_max),
            ]);
        let lon_y_axis = Axis::default()
            .title("Lon [°]")
            .style(Style::default().white())
            .bounds([lon_bounds.y_min, lon_bounds.y_max])
            .labels([
                format!("{:.1}", lon_bounds.y_min),
                format!("{:.1}", lon_bounds.y_max),
            ]);

        let alt_x_axis = Axis::default()
            .title("Time [s]")
            .style(Style::default().white())
            .bounds([alt_bounds.x_min, alt_bounds.x_max])
            .labels([
                format!("{:.0}", alt_bounds.x_min),
                format!("{:.0}", alt_bounds.x_max),
            ]);
        let alt_y_axis = Axis::default()
            .title("Alt [m]")
            .style(Style::default().white())
            .bounds([alt_bounds.y_min, alt_bounds.y_max])
            .labels([
                format!("{:.1}", alt_bounds.y_min),
                format!("{:.1}", alt_bounds.y_max),
            ]);

        let lat_chart = Chart::new(vec![lat_dataset])
            .x_axis(lat_x_axis)
            .y_axis(lat_y_axis)
            .style(self.style);
        let lon_chart = Chart::new(vec![lon_dataset])
            .x_axis(lon_x_axis)
            .y_axis(lon_y_axis)
            .style(self.style);
        let alt_chart = Chart::new(vec![alt_dataset])
            .x_axis(alt_x_axis)
            .y_axis(alt_y_axis)
            .style(self.style);

        lat_chart.render(lat_area, buf);
        lon_chart.render(lon_area, buf);
        alt_chart.render(alt_area, buf);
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
    fn from_points(points: &[(f64, f64)]) -> Self {
        points.iter().copied().fold(
            Self {
                x_min: 0.0,
                x_max: 0.0,
                y_min: 0.0,
                y_max: 0.0,
            },
            |acc, (x, y)| Self {
                x_min: acc.x_min.min(x),
                x_max: acc.x_max.max(x),
                y_min: acc.y_min.min(y),
                y_max: acc.y_max.max(y),
            },
        )
    }
}
