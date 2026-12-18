use std::ops::Neg;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::widgets::{Axis, Block, BlockExt, Chart, Dataset, GraphType, Widget};

use crate::frames::{Ellipsoid, Lla, LocalFrame};
use crate::gnss::NavigationHistoryEntry;
use crate::widgets::plots::SeriesData;

pub struct ScatterPlot<'a> {
    data: ScatterPlotData,
    block: Option<Block<'a>>,
    style: Style,
}

impl<'a> ScatterPlot<'a> {
    /// Creates a position plot from navigation history entries.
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

        let dataset = Dataset::default()
            .data(self.data.east_north.points())
            .marker(Marker::Dot)
            .graph_type(GraphType::Scatter)
            .fg(Color::White);

        let bound = 100.0;
        let x_axis = Axis::default()
            .title("East [m]")
            .style(Style::default().white())
            .bounds([bound.neg(), bound])
            .labels([bound.neg().to_string(), bound.to_string()]);
        let y_axis = Axis::default()
            .title("North [m]")
            .style(Style::default().white())
            .bounds([bound.neg(), bound])
            .labels([bound.neg().to_string(), bound.to_string()]);

        let chart = Chart::new(vec![dataset])
            .x_axis(x_axis)
            .y_axis(y_axis)
            .style(self.style);

        chart.render(widget_area, buf);
    }
}
struct ScatterPlotData {
    east_north: SeriesData,
}

impl ScatterPlotData {
    /// Builds plot data whose time axis is in seconds and whose altitude is in meters, selecting
    /// the display units from the largest value in each dataset.
    fn from_history(history: &[NavigationHistoryEntry]) -> Self {
        let last_geodetic = history
            .last()
            .map(|last| Lla::new(last.latitude, last.longitude, last.altitude.unwrap_or(0.0)))
            .unwrap_or(Lla::default());

        let local_frame = LocalFrame::new(last_geodetic, Ellipsoid::WGS84);

        Self {
            east_north: SeriesData::from_samples(history, |sample| {
                let lla = Lla::new(
                    sample.latitude,
                    sample.longitude,
                    sample.altitude.unwrap_or(0.0),
                );
                let enu = local_frame.lla_to_enu(lla);
                Some((enu.east, enu.north))
            }),
        }
    }
}
