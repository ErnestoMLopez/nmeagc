use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::widgets::canvas::{Canvas, Circle, Context, Line as CanvasLine};
use ratatui::widgets::{Block, BlockExt, Paragraph, Widget, Wrap};
use strum::IntoEnumIterator;

use super::satellite::{
    PlotableSatellite, Satellite, SatelliteState, render_satellite_info, render_satellite_legend,
};

pub struct Skyplot<'a> {
    satellites: Vec<Satellite>,
    block: Option<Block<'a>>,
    style: Style,
    mouse_position: Option<(u16, u16)>,
}

impl<'a> Skyplot<'a> {
    pub fn new(satellites: Vec<Satellite>) -> Self {
        Self {
            satellites,
            block: None,
            style: Style::default(),
            mouse_position: None,
        }
    }

    /// Surrounds the [`Skyplot`] widget with a [`Block`].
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

    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn with_hover(mut self, mouse_position: Option<(u16, u16)>) -> Self {
        self.mouse_position = mouse_position;
        self
    }

    fn plotable_satellites(&self) -> Vec<PlotableSatellite<'_>> {
        self.satellites
            .iter()
            .filter_map(|satellite| {
                let (elevation, azimuth) = satellite.topocentric()?;
                let valid = elevation.is_finite()
                    && azimuth.is_finite()
                    && (0.0..=90.0).contains(&elevation)
                    && (0.0..=360.0).contains(&azimuth);

                let (elevation, azimuth) = valid.then_some((elevation, azimuth))?;
                let elevation_rad = elevation.to_radians();
                let azimuth_rad = azimuth.to_radians();
                let radius = 1.0 - (elevation_rad / std::f64::consts::FRAC_PI_2);
                let x = radius * azimuth_rad.sin();
                let y = radius * azimuth_rad.cos();

                Some(PlotableSatellite::new(satellite, x, y))
            })
            .collect()
    }

    fn detect_hovered_satellite<'s>(
        &self,
        satellites: &[PlotableSatellite<'s>],
        plot_area: Rect,
    ) -> Option<&'s Satellite> {
        let ((mouse_x, mouse_y), threshold) = self.get_mouse_position_and_radius(plot_area)?;

        satellites
            .iter()
            .map(|sv| {
                let distance = (sv.x - mouse_x).hypot(sv.y - mouse_y);
                (sv, distance)
            })
            .filter(|(_, distance)| *distance <= threshold)
            .min_by(|(_, left), (_, right)| left.total_cmp(right))
            .map(|(sv, _)| sv.satellite())
    }

    fn draw_grid(ctx: &mut Context) {
        for radius in [1.0, 0.67, 0.33] {
            ctx.draw(&Circle::new(0.0, 0.0, radius, Color::DarkGray));
        }
        ctx.draw(&CanvasLine::new(-1.0, 0.0, 1.0, 0.0, Color::DarkGray));
        ctx.draw(&CanvasLine::new(0.0, -1.0, 0.0, 1.0, Color::DarkGray));
        ctx.print(0.0, 1.0, "N".green());
        ctx.print(1.0, 0.0, "E".green());
        ctx.print(0.0, -1.0, "S".green());
        ctx.print(-1.0, 0.0, "W".green());
        ctx.print(0.9, -0.01, "0º".green());
        ctx.print(0.6, -0.01, "30º".green());
        ctx.print(0.3, -0.01, "60º".green());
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
        let [top, bottom] = area.layout(&layout);

        let plot_height = top.height.min(top.width / 2);
        let plot_width = plot_height * 2;

        let top = top.centered(
            Constraint::Length(plot_width),
            Constraint::Length(plot_height),
        );

        (top, bottom)
    }

    /// Calculates the mouse position in the [`Canvas`] coordinates and a threshold radius for mouse
    /// hovering detection
    fn get_mouse_position_and_radius(&self, plot_area: Rect) -> Option<((f64, f64), f64)> {
        let mouse = Position::from(self.mouse_position?);

        if !plot_area.contains(mouse) {
            return None;
        }

        // Calculate the size of a terminal cell in Canvas units
        let cell_width = 2.0 / plot_area.width as f64;
        let cell_height = 2.0 / plot_area.height as f64;

        // Define a detection radius based on the distance from the cell's center to a vertex of the
        // cell, with a margin for a more relaxed feeling while hovering
        let threshold = 1.5 * cell_height.hypot(cell_width) / 2.0;

        // Normalize terminal coordinates (cell center point) relative to canvas origin
        let canvas_cell_x = (mouse.x - plot_area.x) as f64 + cell_width;
        let canvas_cell_y = (mouse.y - plot_area.y) as f64 + cell_height;

        // Interpolate to Canvas bounds, inverting Y coordinate due to the Canvas reference frame
        let canvas_x = -1.0 + (canvas_cell_x / plot_area.width as f64) * 2.0;
        let canvas_y = 1.0 - (canvas_cell_y / plot_area.height as f64) * 2.0;

        Some(((canvas_x, canvas_y), threshold))
    }
}

impl<'a> Widget for Skyplot<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let widget_area = self.block.inner_if_some(area);

        self.block.as_ref().render(area, buf);

        let (plot_area, info_area) = Self::split_area(widget_area);

        if plot_area.width.min(plot_area.height) < 5 {
            Paragraph::new("Not enough space")
                .centered()
                .wrap(Wrap { trim: true })
                .render(widget_area, buf);
            return;
        }

        // Convert satellites to the plotable elements representing them. This step allows detection
        // of mouse hovering to display its info.
        let satellites = self.plotable_satellites();

        let skyplot = Canvas::default()
            .background_color(self.style.bg.unwrap_or(Color::Reset))
            .marker(Marker::Braille)
            .x_bounds([-1.0, 1.0])
            .y_bounds([-1.0, 1.0])
            .paint(|ctx| {
                Self::draw_grid(ctx);
                ctx.layer();
                Self::draw_satellites(ctx, &satellites);
            });

        skyplot.render(plot_area, buf);

        // If we enabled mouse support print satellite info if a satellite is hovered
        if let Some(satellite) = self.detect_hovered_satellite(&satellites, plot_area) {
            render_satellite_info(info_area, buf, self.style, satellite);
        } else {
            render_satellite_legend(info_area, buf, self.style);
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::gnss::Gnss;

    fn topocentric_satellite(elevation: f64, azimuth: f64) -> Satellite {
        Satellite::from_topocentric(Gnss::Gps, 2, SatelliteState::Used, elevation, azimuth)
    }

    #[test]
    fn topocentric_satellites_project_onto_the_skyplot() {
        let plot = Skyplot::new(vec![topocentric_satellite(90.0, 0.0)]);
        let projected = plot.plotable_satellites();

        assert_eq!(projected.len(), 1);
        let satellite = &projected[0];
        assert_eq!(satellite.satellite().svid(), 2);
        assert!(satellite.x.abs() < 1e-9);
        assert!(satellite.y.abs() < 1e-9);
    }

    #[test]
    fn non_topocentric_satellites_are_skipped_without_breaking_hover() {
        let geodetic =
            Satellite::from_geodetic(Gnss::Gps, 1, SatelliteState::Visible, 53.0, -150.0);
        let mut plot = Skyplot::new(vec![geodetic, topocentric_satellite(90.0, 0.0)]);
        plot.mouse_position = Some((40, 10));

        let plot_area = Rect::new(0, 0, 80, 20);
        let projected = plot.plotable_satellites();
        assert_eq!(projected.len(), 1);
        assert_eq!(projected[0].satellite().svid(), 2);

        let hovered = plot.detect_hovered_satellite(&projected, plot_area);
        assert_eq!(hovered.map(|satellite| satellite.svid()), Some(2));
    }

    #[test]
    fn topocentric_satellites_with_invalid_geometry_are_skipped() {
        let plot = Skyplot::new(vec![
            topocentric_satellite(91.0, 0.0),
            topocentric_satellite(-1.0, 0.0),
            topocentric_satellite(45.0, 361.0),
            topocentric_satellite(f64::NAN, 0.0),
            topocentric_satellite(45.0, f64::INFINITY),
        ]);

        assert!(plot.plotable_satellites().is_empty());
    }

    #[test]
    fn skyplot_renders_the_legend() {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                frame.render_widget(
                    Skyplot::new(vec![topocentric_satellite(45.0, 120.0)]),
                    frame.area(),
                );
            })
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
        assert!(rendered.contains("Visible"));
        assert!(rendered.contains("Used"));
    }
}
