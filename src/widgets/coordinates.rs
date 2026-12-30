use ratatui::layout::{Position, Rect};

use super::plots::PlotBounds;

/// A continuous position in a plot's coordinate space, interpreted through its [`PlotBounds`].
///
/// X increases to the right and Y increases upward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlotPoint {
    x: f64,
    y: f64,
}

impl PlotPoint {
    /// Creates a plot point from explicit X and Y coordinates.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the horizontal plot coordinate.
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns the vertical plot coordinate.
    pub const fn y(self) -> f64 {
        self.y
    }

    /// Converts the plot point to plot-relative cell coordinates inside `bounds`.
    ///
    /// Returns `None` when `bounds` is invalid or the point lies outside it.
    pub fn to_cells(self, bounds: PlotBounds, plot_area: Rect) -> Option<CellPoint> {
        let width = bounds.x_max - bounds.x_min;
        let height = bounds.y_max - bounds.y_min;
        if width <= 0.0
            || height <= 0.0
            || !width.is_finite()
            || !height.is_finite()
            || !self.x.is_finite()
            || !self.y.is_finite()
            || self.x < bounds.x_min
            || self.x > bounds.x_max
            || self.y < bounds.y_min
            || self.y > bounds.y_max
        {
            return None;
        }

        Some(CellPoint::new(
            (self.x - bounds.x_min) / width * f64::from(plot_area.width),
            (bounds.y_max - self.y) / height * f64::from(plot_area.height),
        ))
    }
}

/// A continuous position in plot-relative terminal cells.
///
/// The origin is the plot area's top-left corner, X increases to the right, and Y increases
/// downward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellPoint {
    x: f64,
    y: f64,
}

impl CellPoint {
    /// Creates a cell point from explicit plot-relative cell coordinates.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the horizontal plot-relative cell coordinate.
    pub const fn x(self) -> f64 {
        self.x
    }

    /// Returns the vertical plot-relative cell coordinate.
    pub const fn y(self) -> f64 {
        self.y
    }

    /// Converts an absolute terminal cell position into plot-relative cell-center coordinates.
    ///
    /// Returns `None` when the terminal cell lies outside `plot_area`.
    pub fn from_mouse_cell(mouse: Position, plot_area: Rect) -> Option<Self> {
        if !plot_area.contains(mouse) {
            return None;
        }

        Some(Self::new(
            f64::from(mouse.x - plot_area.x) + 0.5,
            f64::from(mouse.y - plot_area.y) + 0.5,
        ))
    }

    /// Snaps the cell point to its absolute terminal cell, clamped to `plot_area`.
    pub fn anchor_in(self, plot_area: Rect) -> Position {
        let max_x = f64::from(plot_area.width.saturating_sub(1));
        let max_y = f64::from(plot_area.height.saturating_sub(1));
        let x = self.x.floor().clamp(0.0, max_x) as u16;
        let y = self.y.floor().clamp(0.0, max_y) as u16;

        Position::new(plot_area.x + x, plot_area.y + y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plot_point_maps_into_plot_cells() {
        let bounds = PlotBounds::new(-180.0, 180.0, -90.0, 90.0);
        let area = Rect::new(0, 0, 360, 180);

        assert_eq!(
            PlotPoint::new(-180.0, 90.0).to_cells(bounds, area),
            Some(CellPoint::new(0.0, 0.0))
        );
        assert_eq!(
            PlotPoint::new(0.0, 0.0).to_cells(bounds, area),
            Some(CellPoint::new(180.0, 90.0))
        );
        assert_eq!(
            PlotPoint::new(180.0, -90.0).to_cells(bounds, area),
            Some(CellPoint::new(360.0, 180.0))
        );
    }

    #[test]
    fn plot_point_outside_bounds_or_with_invalid_bounds_is_skipped() {
        let bounds = PlotBounds::new(-180.0, 180.0, -90.0, 90.0);
        let area = Rect::new(0, 0, 360, 180);

        assert_eq!(PlotPoint::new(181.0, 0.0).to_cells(bounds, area), None);
        assert_eq!(PlotPoint::new(f64::NAN, 0.0).to_cells(bounds, area), None);
        assert_eq!(
            PlotPoint::new(0.0, 0.0).to_cells(PlotBounds::new(0.0, 0.0, -90.0, 90.0), area),
            None
        );
    }

    #[test]
    fn mouse_cell_converts_to_plot_relative_centers() {
        let area = Rect::new(10, 5, 20, 10);

        assert_eq!(
            CellPoint::from_mouse_cell(Position::new(10, 5), area),
            Some(CellPoint::new(0.5, 0.5))
        );
        assert_eq!(
            CellPoint::from_mouse_cell(Position::new(29, 14), area),
            Some(CellPoint::new(19.5, 9.5))
        );
        assert_eq!(CellPoint::from_mouse_cell(Position::new(9, 5), area), None);
    }

    #[test]
    fn cell_point_anchors_inside_the_plot_area() {
        let area = Rect::new(10, 5, 20, 10);

        assert_eq!(
            CellPoint::new(-1.0, -1.0).anchor_in(area),
            Position::new(10, 5)
        );
        assert_eq!(
            CellPoint::new(100.0, 100.0).anchor_in(area),
            Position::new(29, 14)
        );
        assert_eq!(
            CellPoint::new(3.9, 4.1).anchor_in(area),
            Position::new(13, 9)
        );
    }
}
