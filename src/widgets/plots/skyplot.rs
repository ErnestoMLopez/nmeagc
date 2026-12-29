use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::canvas::{Canvas, Circle, Context, Line as CanvasLine};
use ratatui::widgets::{
    Block, BlockExt, BorderType, Borders, Cell, Paragraph, Row, Table, Widget, Wrap,
};
use strum::IntoEnumIterator;

use super::satellite::{PlotableSatellite, Satellite, SatelliteState};
use crate::gnss::Gnss;
use crate::widgets::hover::{HoverCandidate, Hoverable};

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
}

impl<'a> Skyplot<'a> {
    /// Draws the elevation rings and cardinal labels in canvas coordinates.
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

    /// Draws satellites grouped by state so marker glyphs match their state.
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

    /// Projects valid topocentric satellites into normalized canvas coordinates.
    fn plotable_satellites(&self) -> Vec<PlotableSatellite<'_>> {
        self.satellites
            .iter()
            .filter_map(|satellite| {
                let (x, y) = Self::project_satellite(satellite)?;
                Some(PlotableSatellite::new(satellite, x, y))
            })
            .collect()
    }

    /// Returns normalized canvas coordinates in `[-1, 1]` from topocentric angles of elevation and
    /// azimuth (°), where X/Y point east/north, and radius grows toward the horizon.
    fn project_satellite(satellite: &Satellite) -> Option<(f64, f64)> {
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

        Some((x, y))
    }

    /// Returns plot-relative cell coordinates (positive downward, origin at the plot's
    /// top-left corner) from canvas coordinates in `[-1, 1]`.
    fn project_to_cells(x: f64, y: f64, plot_area: Rect) -> (f64, f64) {
        (
            (x + 1.0) * 0.5 * f64::from(plot_area.width),
            (1.0 - y) * 0.5 * f64::from(plot_area.height),
        )
    }

    /// Renders the shared constellation and satellite-state legend.
    fn render_legend(&self, area: Rect, buf: &mut Buffer) {
        let states = Line::from_iter(SatelliteState::iter().enumerate().flat_map(
            |(index, state)| {
                let separator = (index > 0).then_some(Span::raw("    "));
                let symbol = Span::styled(state.glyph(), self.style);
                let label = Span::styled(format!(" {}", state.label()), self.style);

                [separator, Some(symbol), Some(label)].into_iter().flatten()
            },
        ))
        .centered();

        let constellations = Line::from_iter(Gnss::iter().enumerate().flat_map(|(index, gnss)| {
            let separator = (index > 0).then_some(Span::raw("    "));
            let symbol = Span::styled("■", self.style.fg(Color::from(gnss)));
            let label = Span::styled(format!(" {}", gnss.as_code_str()), self.style);

            [separator, Some(symbol), Some(label)].into_iter().flatten()
        }))
        .centered();

        let legend = Paragraph::new(Text::from(vec![constellations, states]))
            .block(
                Block::new()
                    .border_type(BorderType::LightDoubleDashed)
                    .borders(Borders::TOP),
            )
            .style(self.style);

        legend.render(area, buf);
    }

    /// Renders the topocentric satellite hover information table.
    fn render_satellite_info(&self, area: Rect, buf: &mut Buffer, satellite: &Satellite) {
        let (upper, lower) = if let Some((elevation, azimuth)) = satellite.topocentric() {
            (
                format!("Elevation: {elevation}º"),
                format!("Azimuth:   {azimuth}º"),
            )
        } else {
            ("Elevation: -".to_string(), "Azimuth:   -".to_string())
        };

        let rows = [
            Row::new([
                Cell::from(format!("GNSS: {}", satellite.gnss().as_str())),
                Cell::from(upper),
            ]),
            Row::new([
                Cell::from(format!("SVID: {:02}", satellite.svid())),
                Cell::from(lower),
            ]),
        ];
        let widths = [Constraint::Percentage(40), Constraint::Percentage(60)];
        let table = Table::new(rows, widths)
            .block(
                Block::new()
                    .border_type(BorderType::LightDoubleDashed)
                    .borders(Borders::TOP),
            )
            .column_spacing(1)
            .style(self.style);

        Widget::render(table, area, buf);
    }

    /// Splits the widget into a centered 2:1 plot area and the bottom info strip.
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
}

impl Hoverable for Skyplot<'_> {
    type Target<'a>
        = &'a Satellite
    where
        Self: 'a;

    fn mouse_position(&self) -> Option<(u16, u16)> {
        self.mouse_position
    }

    /// Exposes satellites in plot-relative cell coordinates for hover detection.
    fn hover_candidates<'a>(
        &'a self,
        plot_area: Rect,
    ) -> impl Iterator<Item = HoverCandidate<Self::Target<'a>>> + 'a {
        self.satellites.iter().filter_map(move |satellite| {
            let (x, y) = Self::project_satellite(satellite)?;
            let (x, y) = Self::project_to_cells(x, y, plot_area);

            Some(HoverCandidate {
                target: satellite,
                x,
                y,
                priority: 0,
            })
        })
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
        if let Some(hovered) = self.detect_hovered(plot_area) {
            self.render_satellite_info(info_area, buf, hovered.target);
        } else {
            self.render_legend(info_area, buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn render_satellite_info_to_string(satellite: &Satellite) -> String {
        let area = Rect::new(0, 0, 80, 5);
        let mut buffer = Buffer::empty(area);
        let plot = Skyplot::new(vec![*satellite]);
        plot.render_satellite_info(area, &mut buffer, satellite);

        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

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

        let hovered = plot.detect_hovered(plot_area);
        assert_eq!(hovered.map(|hit| hit.target.svid()), Some(2));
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

    #[test]
    fn satellite_info_displays_topocentric_coordinates() {
        let satellite =
            Satellite::from_topocentric(Gnss::Gps, 2, SatelliteState::Used, 45.0, 120.0);
        let rendered = render_satellite_info_to_string(&satellite);

        assert!(rendered.contains("GNSS: GPS"));
        assert!(rendered.contains("SVID: 02"));
        assert!(rendered.contains("Elevation: 45"));
        assert!(rendered.contains("Azimuth:   120"));
    }
}
