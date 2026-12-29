use ratatui::layout::{Position, Rect};

/// Assumed terminal cell width/height ratio used to measure screen distances.
pub const CELL_WIDTH_TO_HEIGHT: f64 = 0.5;

/// Hover detection radius expressed as a multiple of the cell diagonal.
const HOVER_CELL_DIAGONALS: f64 = 0.75;

/// A hoverable target at a plot-relative cell position.
#[derive(Debug, Clone, Copy)]
pub struct HoverCandidate<T> {
    pub target: T,
    /// Horizontal position in plot-relative terminal cells.
    pub x: f64,
    /// Vertical position in plot-relative terminal cells (positive downward).
    pub y: f64,
    /// Lower values take precedence over higher values.
    pub priority: u8,
}

/// A hovered target and the terminal cell where its popup can be anchored.
#[derive(Debug)]
pub struct HoverHit<T> {
    pub target: T,
    pub anchor: Position,
}

/// A trait for widgets that can detect the hovered target under the mouse pointer.
pub trait Hoverable {
    type Target<'a>
    where
        Self: 'a;

    fn mouse_position(&self) -> Option<(u16, u16)>;

    /// Returns the widget's hoverable targets in plot-relative cell coordinates.
    fn hover_candidates<'a>(
        &'a self,
        plot_area: Rect,
    ) -> impl Iterator<Item = HoverCandidate<Self::Target<'a>>> + 'a;

    /// Returns the preferred hovered target within the detection radius.
    fn detect_hovered<'a>(&'a self, plot_area: Rect) -> Option<HoverHit<Self::Target<'a>>> {
        let mouse_position = Position::from(self.mouse_position()?);
        let mouse = mouse_in_widget(mouse_position, plot_area)?;
        let radius = hover_radius();

        self.hover_candidates(plot_area)
            .filter_map(|candidate| {
                let target = (candidate.x, candidate.y);
                let distance = screen_distance(mouse, target);
                (distance <= radius).then_some((candidate, distance))
            })
            .min_by(|(left, left_distance), (right, right_distance)| {
                left.priority
                    .cmp(&right.priority)
                    .then_with(|| left_distance.total_cmp(right_distance))
            })
            .map(|(candidate, _)| HoverHit {
                target: candidate.target,
                anchor: screen_anchor(candidate.x, candidate.y, plot_area),
            })
    }
}

/// Returns the detection radius in cell-height screen units.
fn hover_radius() -> f64 {
    HOVER_CELL_DIAGONALS * CELL_WIDTH_TO_HEIGHT.hypot(1.0)
}

/// Converts a terminal cell position into plot-relative cell-center coordinates.
fn mouse_in_widget(mouse: Position, plot_area: Rect) -> Option<(f64, f64)> {
    if !plot_area.contains(mouse) {
        return None;
    }

    Some((
        f64::from(mouse.x - plot_area.x) + 0.5,
        f64::from(mouse.y - plot_area.y) + 0.5,
    ))
}

/// Computes the distance between two plot-relative cell points in cell-height screen units.
fn screen_distance(left: (f64, f64), right: (f64, f64)) -> f64 {
    ((left.0 - right.0) * CELL_WIDTH_TO_HEIGHT).hypot(left.1 - right.1)
}

/// Snaps a plot-relative cell point to its terminal cell, clamped to the widget area.
fn screen_anchor(screen_x: f64, screen_y: f64, plot_area: Rect) -> Position {
    let max_x = f64::from(plot_area.width.saturating_sub(1));
    let max_y = f64::from(plot_area.height.saturating_sub(1));
    let x = screen_x.floor().clamp(0.0, max_x) as u16;
    let y = screen_y.floor().clamp(0.0, max_y) as u16;

    Position::new(plot_area.x + x, plot_area.y + y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_distance_accounts_for_cell_aspect_ratio() {
        let origin = (0.0, 0.0);
        let horizontal = (1.0 / CELL_WIDTH_TO_HEIGHT, 0.0);
        let vertical = (0.0, 1.0);

        assert!((screen_distance(origin, horizontal) - 1.0).abs() < 1e-12);
        assert!((screen_distance(origin, vertical) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn mouse_in_plot_uses_cell_centers() {
        let area = Rect::new(10, 5, 20, 10);

        assert_eq!(
            mouse_in_widget(Position::new(10, 5), area),
            Some((0.5, 0.5))
        );
        assert_eq!(
            mouse_in_widget(Position::new(29, 14), area),
            Some((19.5, 9.5))
        );
        assert_eq!(mouse_in_widget(Position::new(9, 5), area), None);
    }

    #[test]
    fn screen_anchor_clamps_to_plot_area() {
        let area = Rect::new(10, 5, 20, 10);

        assert_eq!(screen_anchor(-1.0, -1.0, area), Position::new(10, 5));
        assert_eq!(screen_anchor(100.0, 100.0, area), Position::new(29, 14));
        assert_eq!(screen_anchor(3.9, 4.1, area), Position::new(13, 9));
    }
}
