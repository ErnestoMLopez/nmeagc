use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::text::Text;
use ratatui::widgets::{Block, Clear, Paragraph, Widget};

/// A small bordered popup widget that can be placed next to an anchor cell.
pub struct Popup<'a> {
    title: Option<&'a str>,
    content: Text<'a>,
    style: Style,
}

impl<'a> Popup<'a> {
    /// Creates a popup with the given content.
    pub fn new(content: impl Into<Text<'a>>) -> Self {
        Self {
            title: None,
            content: content.into(),
            style: Style::default(),
        }
    }

    /// Sets the popup title.
    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn title(mut self, title: &'a str) -> Self {
        self.title = Some(title);
        self
    }

    /// Sets the popup style.
    #[must_use = "method moves the value of self and returns the modified value"]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Returns the popup area when placed next to `anchor` inside `bounds`.
    pub fn area_next_to(&self, anchor: Position, bounds: Rect) -> Option<Rect> {
        let width = u16::try_from(self.content.width().saturating_add(2)).ok()?;
        let height = u16::try_from(self.content.height().saturating_add(2)).ok()?;

        place_next_to(anchor, (width, height), bounds)
    }

    /// Renders the popup next to `anchor` if it fits inside `bounds`.
    ///
    /// Returns the rendered area, or `None` when the popup does not fit.
    pub fn render_next_to(self, anchor: Position, bounds: Rect, buf: &mut Buffer) -> Option<Rect> {
        let area = self.area_next_to(anchor, bounds)?;
        Widget::render(self, area, buf);
        Some(area)
    }
}

impl Widget for Popup<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let area = area.intersection(*buf.area());
        if area.is_empty() {
            return;
        }

        Clear.render(area, buf);

        let block = Block::bordered().style(self.style);
        let block = match self.title {
            Some(title) => block.title(title),
            None => block,
        };
        let inner = block.inner(area);

        block.render(area, buf);
        Paragraph::new(self.content)
            .style(self.style)
            .render(inner, buf);
    }
}

fn place_next_to(anchor: Position, size: (u16, u16), bounds: Rect) -> Option<Rect> {
    let (width, height) = size;
    if width == 0 || height == 0 || width > bounds.width || height > bounds.height {
        return None;
    }

    let max_x = bounds.right() - width;
    let max_y = bounds.bottom() - height;

    let centered_y = anchor.y.saturating_sub(height / 2).clamp(bounds.y, max_y);
    if let Some(x) = anchor.x.checked_add(2)
        && (bounds.x..=max_x).contains(&x)
    {
        return Some(Rect::new(x, centered_y, width, height));
    }

    if let Some(x) = anchor.x.checked_sub(width).and_then(|x| x.checked_sub(1))
        && x >= bounds.x
    {
        return Some(Rect::new(x, centered_y, width, height));
    }

    let centered_x = anchor.x.saturating_sub(width / 2).clamp(bounds.x, max_x);
    if let Some(y) = anchor.y.checked_sub(height).and_then(|y| y.checked_sub(1))
        && y >= bounds.y
    {
        return Some(Rect::new(centered_x, y, width, height));
    }

    if let Some(y) = anchor.y.checked_add(2)
        && y <= max_y
    {
        return Some(Rect::new(centered_x, y, width, height));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_renders_next_to_anchor() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 20));
        let area = Popup::new("Hello world")
            .title("Test")
            .render_next_to(Position::new(10, 10), Rect::new(0, 0, 30, 20), &mut buf)
            .unwrap();

        assert_eq!(area, Rect::new(12, 9, 13, 3));
        let rendered = (area.y..area.bottom())
            .map(|y| {
                (area.x..area.right())
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains("Hello world"));
        assert!(rendered.contains("Test"));
    }

    #[test]
    fn popup_is_placed_on_the_left_when_right_does_not_fit() {
        let popup = Popup::new("123456");
        let area = popup
            .area_next_to(Position::new(18, 10), Rect::new(0, 0, 20, 20))
            .unwrap();

        assert_eq!(area, Rect::new(9, 9, 8, 3));
    }

    #[test]
    fn popup_is_placed_above_or_below_when_sides_do_not_fit() {
        let popup = Popup::new("123456");

        let above = popup
            .area_next_to(Position::new(5, 15), Rect::new(0, 0, 10, 20))
            .unwrap();
        assert_eq!(above, Rect::new(1, 11, 8, 3));

        let below = popup
            .area_next_to(Position::new(5, 2), Rect::new(0, 0, 10, 20))
            .unwrap();
        assert_eq!(below, Rect::new(1, 4, 8, 3));
    }

    #[test]
    fn popup_is_not_placed_when_it_does_not_fit() {
        let popup = Popup::new("123456");

        assert_eq!(
            popup.area_next_to(Position::new(5, 5), Rect::new(0, 0, 5, 5)),
            None
        );
        assert_eq!(
            popup.area_next_to(Position::new(5, 5), Rect::new(0, 0, 30, 2)),
            None
        );
    }
}
