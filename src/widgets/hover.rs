use ratatui::layout::{Position, Rect};

use super::coordinates::CellPoint;

/// Assumed terminal cell width/height ratio used to measure visual distances.
pub const CELL_WIDTH_TO_HEIGHT: f64 = 0.5;

/// Hover detection radius expressed as a multiple of the cell diagonal.
const HOVER_CELL_DIAGONALS: f64 = 0.75;

/// A hoverable target at a plot-relative cell position.
#[derive(Debug, Clone, Copy)]
pub struct HoverCandidate<T> {
    pub target: T,
    /// Position in plot-relative terminal cells.
    pub position: CellPoint,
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

    fn mouse_position(&self) -> Option<Position>;

    /// Returns the widget's hoverable targets in plot-relative cell coordinates.
    fn hover_candidates<'a>(
        &'a self,
        plot_area: Rect,
    ) -> impl Iterator<Item = HoverCandidate<Self::Target<'a>>> + 'a;

    /// Returns the preferred hovered target within the detection radius.
    fn detect_hovered<'a>(&'a self, plot_area: Rect) -> Option<HoverHit<Self::Target<'a>>> {
        let mouse = CellPoint::from_mouse_cell(self.mouse_position()?, plot_area)?;
        let radius = hover_radius();

        self.hover_candidates(plot_area)
            .filter_map(|candidate| {
                let distance = visual_distance(mouse, candidate.position);
                (distance <= radius).then_some((candidate, distance))
            })
            .min_by(|(left, left_distance), (right, right_distance)| {
                left.priority
                    .cmp(&right.priority)
                    .then_with(|| left_distance.total_cmp(right_distance))
            })
            .map(|(candidate, _)| HoverHit {
                target: candidate.target,
                anchor: candidate.position.anchor_in(plot_area),
            })
    }
}

/// Returns the detection radius in cell-height units.
fn hover_radius() -> f64 {
    HOVER_CELL_DIAGONALS * CELL_WIDTH_TO_HEIGHT.hypot(1.0)
}

/// Computes the distance between two cell points in cell-height visual units.
fn visual_distance(left: CellPoint, right: CellPoint) -> f64 {
    ((left.x() - right.x()) * CELL_WIDTH_TO_HEIGHT).hypot(left.y() - right.y())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_distance_accounts_for_cell_aspect_ratio() {
        let origin = CellPoint::new(0.0, 0.0);
        let horizontal = CellPoint::new(1.0 / CELL_WIDTH_TO_HEIGHT, 0.0);
        let vertical = CellPoint::new(0.0, 1.0);

        assert!((visual_distance(origin, horizontal) - 1.0).abs() < 1e-12);
        assert!((visual_distance(origin, vertical) - 1.0).abs() < 1e-12);
    }
}
