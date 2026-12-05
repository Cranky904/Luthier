//! Tree guide lines (├ └ │) drawn as hairlines, one row at a time.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Tree, Widget};
use iced::{Color, Element, Length, Rectangle, Size, mouse};

pub struct Guides {
    /// For each ancestor column: whether its line continues past this row.
    continues: Vec<bool>,
    /// Whether this row is the last child of its folder (└ instead of ├).
    last: bool,
    cell: f32,
    height: f32,
    color: Color,
}

impl Guides {
    /// Guides for a row at `depth` (root entries have depth 0 and no guides).
    pub fn new(continues: Vec<bool>, last: bool, cell: f32, height: f32, color: Color) -> Self {
        Self { continues, last, cell, height, color }
    }

    fn columns(&self) -> usize {
        self.continues.len() + 1
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Guides
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.columns() as f32 * self.cell), Length::Fixed(self.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.columns() as f32 * self.cell, self.height))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let line = |renderer: &mut Renderer, x: f32, y: f32, w: f32, h: f32| {
            renderer.fill_quad(
                Quad { bounds: Rectangle { x, y, width: w, height: h }, ..Quad::default() },
                self.color,
            );
        };
        let mid = (b.y + b.height / 2.0).round();
        for (i, continues) in self.continues.iter().enumerate() {
            if *continues {
                let x = (b.x + i as f32 * self.cell + self.cell / 2.0).round();
                line(renderer, x, b.y, 1.0, b.height);
            }
        }
        let i = self.continues.len();
        let x = (b.x + i as f32 * self.cell + self.cell / 2.0).round();
        let bottom = if self.last { mid + 1.0 } else { b.y + b.height };
        line(renderer, x, b.y, 1.0, bottom - b.y);
        line(renderer, x, mid, (self.cell / 2.0).round() - 1.0, 1.0);
    }
}

impl<'a, Message, Theme, Renderer> From<Guides> for Element<'a, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer + 'a,
{
    fn from(g: Guides) -> Self {
        Element::new(g)
    }
}

