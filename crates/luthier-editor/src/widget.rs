//! The iced widget that displays and edits a [`Content`].

use crate::appearance::Appearance;
use crate::commands::Motion;
use crate::content::{Content, Inner};
use crate::text::Selection;
use iced::advanced::clipboard::{self, Clipboard};
use iced::advanced::graphics::text::cosmic_text::{Affinity, Cursor as TextCursor};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::Renderer as _;
use iced::advanced::widget::{self, Widget, tree};
use iced::advanced::{InputMethod, Shell, input_method};
use iced::keyboard::{self, key};
use iced::advanced::mouse;
use iced::time::{Duration, Instant};
use iced::window;
use iced::{Border, Color, Element, Event, Length, Pixels, Point, Rectangle, Size, Vector};
use std::ops::Range;

const BLINK: Duration = Duration::from_millis(530);
const SCROLLBAR_WIDTH: f32 = 10.0;
const MIN_SIDE_MARGIN: f32 = 16.0;
const MIN_READING_AREA: f32 = 460.0;

/// What the editor tells the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorEvent {
    /// The text changed.
    Edited,
    /// The editor gained keyboard focus (clicked).
    Focused,
}

pub struct Editor<'a, Message> {
    content: &'a Content,
    appearance: Appearance,
    smart_typography: bool,
    on_event: Option<Box<dyn Fn(EditorEvent) -> Message + 'a>>,
}

pub fn editor<'a, Message>(content: &'a Content) -> Editor<'a, Message> {
    Editor {
        content,
        appearance: Appearance::default(),
        smart_typography: true,
        on_event: None,
    }
}

impl<'a, Message> Editor<'a, Message> {
    pub fn appearance(mut self, appearance: Appearance) -> Self {
        self.appearance = appearance;
        self
    }

    pub fn smart_typography(mut self, enabled: bool) -> Self {
        self.smart_typography = enabled;
        self
    }

    pub fn on_event(mut self, f: impl Fn(EditorEvent) -> Message + 'a) -> Self {
        self.on_event = Some(Box::new(f));
        self
    }
}

#[derive(Debug, Clone)]
enum Drag {
    Text { kind: mouse::click::Kind, origin: Range<usize> },
    Scrollbar,
}

#[derive(Debug)]
struct State {
    window_focused: bool,
    blink_epoch: Instant,
    now: Instant,
    last_click: Option<mouse::Click>,
    drag: Option<Drag>,
    preedit: Option<input_method::Preedit>,
}

impl Default for State {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            window_focused: true,
            blink_epoch: now,
            now,
            last_click: None,
            drag: None,
            preedit: None,
        }
    }
}

/// Where things go inside the widget bounds.
#[derive(Debug, Clone, Copy)]
struct Geometry {
    bounds: Rectangle,
    /// The page column background.
    page: Rectangle,
    /// Left edge and width of the text column.
    text_x: f32,
    text_width: f32,
    /// Top of the text area (first line when scrolled to the top).
    text_y: f32,
    /// Height of the text area.
    text_height: f32,
    scrollbar: Rectangle,
}

impl Geometry {
    fn new(bounds: Rectangle, a: &Appearance) -> Self {
        // The page centres in the area left of `reserve_right`, but that
        // area never gets narrower than a comfortable reading column.
        let keep = bounds.width.min(MIN_READING_AREA);
        let area = (bounds.width - a.reserve_right.max(0.0)).max(keep);
        let text_width = a
            .column_width
            .min(area - 2.0 * (MIN_SIDE_MARGIN + a.page_padding.min(area * 0.05)))
            .max(40.0);
        let text_x = (bounds.x + (area - text_width) / 2.0).round();
        let page_x = (text_x - a.page_padding).max(bounds.x);
        let page_right = (text_x + text_width + a.page_padding).min(bounds.x + bounds.width);
        let padding_top = a.padding_top.min(bounds.height * 0.15);
        Self {
            bounds,
            page: Rectangle::new(
                Point::new(page_x, bounds.y),
                Size::new(page_right - page_x, bounds.height),
            ),
            text_x,
            text_width,
            text_y: bounds.y + padding_top,
            text_height: (bounds.height - padding_top).max(1.0),
            scrollbar: Rectangle::new(
                Point::new(bounds.x + bounds.width - SCROLLBAR_WIDTH, bounds.y),
                Size::new(SCROLLBAR_WIDTH, bounds.height),
            ),
        }
    }

    /// Converts a screen point into text-area coordinates.
    fn to_text(&self, p: Point) -> (f32, f32) {
        (p.x - self.text_x, p.y - self.text_y)
    }
}

impl<Message> Editor<'_, Message> {
    fn prepare(&self, inner: &mut Inner, geo: &Geometry) {
        inner.set_geometry(&self.appearance, geo.text_width, geo.text_height);
        if inner.reveal {
            inner.reveal_caret();
        }
    }

    fn publish(&self, shell: &mut Shell<'_, Message>, event: EditorEvent) {
        if let Some(f) = &self.on_event {
            shell.publish(f(event));
        }
    }
}

impl<Message, Theme> Widget<Message, Theme, iced::Renderer> for Editor<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let geo = Geometry::new(layout.bounds(), &self.appearance);
        let mut inner = self.content.0.borrow_mut();
        self.prepare(&mut inner, &geo);
        let revision = inner.text.revision();
        let selection = inner.text.selection;
        let scroll = inner.scroll;

        match event {
            Event::Window(window::Event::Focused) => {
                state.window_focused = true;
                state.blink_epoch = Instant::now();
                shell.request_redraw();
            }
            Event::Window(window::Event::Unfocused) => {
                state.window_focused = false;
                shell.request_redraw();
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                if inner.focused && state.window_focused {
                    let elapsed = now.saturating_duration_since(state.blink_epoch);
                    let phase = elapsed.as_millis() % BLINK.as_millis();
                    shell.request_redraw_at(*now + BLINK - Duration::from_millis(phase as u64));
                }
                let ime = self.input_method(&mut inner, state, &geo);
                shell.request_input_method(&ime);
                return;
            }

            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(position) = cursor.position_over(geo.bounds) else {
                    if inner.focused {
                        inner.focused = false;
                        shell.request_redraw();
                    }
                    return;
                };
                shell.capture_event();

                if geo.scrollbar.contains(position) && has_scrollbar(&inner) {
                    state.drag = Some(Drag::Scrollbar);
                    let fraction = (position.y - geo.bounds.y) / geo.bounds.height;
                    inner.scroll_to_fraction(fraction);
                    shell.request_redraw();
                    return;
                }

                if !inner.focused {
                    inner.focused = true;
                    self.publish(shell, EditorEvent::Focused);
                }
                let click = mouse::Click::new(position, mouse::Button::Left, state.last_click);
                state.last_click = Some(click);
                let (x, y) = geo.to_text(position);
                let at = inner.hit(x, y);
                let shift = state_modifiers_shift(&inner);
                let origin = match click.kind() {
                    mouse::click::Kind::Single => at..at,
                    mouse::click::Kind::Double => inner.text.word_at(at),
                    mouse::click::Kind::Triple => inner.text.line_range(at),
                };
                if shift && click.kind() == mouse::click::Kind::Single {
                    let anchor = inner.text.selection.anchor;
                    inner.set_selection(Selection::new(anchor, at));
                } else {
                    inner.set_selection(Selection::new(origin.start, origin.end));
                }
                state.drag = Some(Drag::Text { kind: click.kind(), origin });
                state.blink_epoch = Instant::now();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => match &state.drag {
                Some(Drag::Text { kind, origin }) => {
                    let (x, y) = geo.to_text(*position);
                    // Dragging past the edges scrolls.
                    let step = inner.appearance.line_px();
                    if position.y < geo.bounds.y {
                        inner.scroll_by(-step);
                    } else if position.y > geo.bounds.y + geo.bounds.height {
                        inner.scroll_by(step);
                    }
                    let at = inner.hit(x, y);
                    let range = match kind {
                        mouse::click::Kind::Single => at..at,
                        mouse::click::Kind::Double => inner.text.word_at(at),
                        mouse::click::Kind::Triple => inner.text.line_range(at),
                    };
                    let selection = if range.start < origin.start {
                        Selection::new(origin.end, range.start)
                    } else {
                        Selection::new(origin.start, range.end.max(origin.end))
                    };
                    inner.set_selection(selection);
                }
                Some(Drag::Scrollbar) => {
                    let fraction = (position.y - geo.bounds.y) / geo.bounds.height;
                    inner.scroll_to_fraction(fraction);
                    shell.request_redraw();
                }
                None => {}
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if matches!(state.drag, Some(Drag::Text { .. })) && !inner.text.selection.is_empty() {
                    clipboard.write(clipboard::Kind::Primary, inner.text.selected_text());
                }
                state.drag = None;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(geo.bounds) => {
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => -y * inner.appearance.line_px() * 3.0,
                    mouse::ScrollDelta::Pixels { y, .. } => -y,
                };
                inner.scroll_by(dy);
                shell.capture_event();
                shell.request_redraw();
            }

            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                inner.modifiers = *modifiers;
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                text,
                ..
            }) if inner.focused => {
                inner.modifiers = *modifiers;
                if !self.handle_key(&mut inner, key, *physical_key, *modifiers, text.as_deref(), clipboard) {
                    return;
                }
                shell.capture_event();
                state.blink_epoch = Instant::now();
            }

            Event::InputMethod(event) if inner.focused => match event {
                input_method::Event::Opened => {
                    state.preedit = Some(input_method::Preedit::new());
                }
                input_method::Event::Preedit(content, selection) => {
                    state.preedit = Some(input_method::Preedit {
                        content: content.clone(),
                        selection: selection.clone(),
                        text_size: Some(Pixels(self.appearance.size)),
                    });
                    shell.request_redraw();
                }
                input_method::Event::Commit(text) => {
                    state.preedit = None;
                    inner.type_text(text, false);
                    shell.capture_event();
                }
                input_method::Event::Closed => {
                    state.preedit = None;
                }
            },
            _ => return,
        }

        if inner.reveal {
            inner.reveal_caret();
        }
        let edited = inner.text.revision() != revision;
        if edited || inner.text.selection != selection || inner.scroll != scroll {
            shell.request_redraw();
        }
        drop(inner);
        if edited {
            self.publish(shell, EditorEvent::Edited);
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let geo = Geometry::new(layout.bounds(), &self.appearance);
        let mut guard = self.content.0.borrow_mut();
        let inner: &mut Inner = &mut guard;
        self.prepare(inner, &geo);
        let a = self.appearance;
        let colors = a.colors;

        quad(renderer, geo.bounds, colors.margin);
        quad(renderer, geo.page, colors.page);

        if inner.blocks.is_empty() {
            return;
        }

        renderer.with_layer(geo.bounds, |renderer| {
            // Start a little above the anchor so text scrolled into the top
            // padding is still drawn.
            let mut line = inner.scroll.line;
            let mut y = -inner.scroll.offset;
            let top_limit = geo.bounds.y - geo.text_y;
            while line > 0 && y > top_limit {
                line -= 1;
                y -= inner.layout(line);
            }

            let selection = inner.text.selection.range();
            let matches = inner.search.as_mut().map(|s| {
                s.refresh(&inner.text);
                (s.matches.clone(), s.current)
            });
            let bottom = geo.text_height + a.line_px();

            while line < inner.blocks.len() && y < bottom {
                let height = inner.layout(line);
                let origin = Point::new(geo.text_x, geo.text_y + y);
                let line_start = inner.text.line_start(line);
                let line_end = inner.text.line_end(line);

                if let Some((matches, current)) = &matches {
                    let first = matches.partition_point(|m| m.end <= line_start);
                    for (i, m) in matches.iter().enumerate().skip(first) {
                        if m.start > line_end {
                            break;
                        }
                        let color = if Some(i) == *current { colors.search_current } else { colors.search_match };
                        draw_range(renderer, inner, line, m.clone(), origin, color, false);
                    }
                }

                if !selection.is_empty() && selection.start <= line_end && selection.end > line_start {
                    let includes_newline = selection.end > line_end && line + 1 < inner.blocks.len();
                    draw_range(renderer, inner, line, selection.clone(), origin, colors.selection, includes_newline);
                }

                let paragraph = inner.paragraph(line);
                renderer.fill_paragraph(paragraph, origin, colors.text, geo.bounds);

                y += height;
                line += 1;
            }

            // Caret (and IME preedit).
            let blink_on = (state.now.saturating_duration_since(state.blink_epoch).as_millis() / BLINK.as_millis()) % 2 == 0;
            if inner.focused && state.window_focused {
                let (line, byte) = inner.text.char_to_line_byte(inner.text.selection.head);
                if let Some(line_y) = inner.line_y(line, geo.text_height * 2.0) {
                    let caret = inner.caret_in(line, byte);
                    let x = geo.text_x + caret.x;
                    let top = geo.text_y + line_y + caret.top;
                    if let Some(preedit) = state.preedit.as_ref().filter(|p| !p.content.is_empty()) {
                        let text = iced::advanced::Text {
                            content: preedit.content.clone(),
                            bounds: Size::new(f32::INFINITY, caret.height),
                            size: Pixels(a.size),
                            line_height: iced::advanced::text::LineHeight::Absolute(Pixels(caret.height)),
                            font: a.font,
                            align_x: iced::advanced::text::Alignment::Left,
                            align_y: iced::alignment::Vertical::Top,
                            shaping: iced::advanced::text::Shaping::Advanced,
                            wrapping: iced::advanced::text::Wrapping::None,
                        };
                        let width = preedit.content.chars().count() as f32 * a.size * 0.55;
                        quad(renderer, Rectangle::new(Point::new(x, top), Size::new(width, caret.height)), colors.page);
                        renderer.fill_text(text, Point::new(x, top), colors.text, geo.bounds);
                        quad(renderer, Rectangle::new(Point::new(x, top + caret.height - 3.0), Size::new(width, 1.5)), colors.caret);
                    } else if blink_on {
                        quad(renderer, Rectangle::new(Point::new(x - 1.0, top + 2.0), Size::new(2.0, caret.height - 4.0)), colors.caret);
                    }
                }
            }
        });

        // Scrollbar thumb.
        let (position, total) = guard.scroll_metrics();
        let view = geo.text_height;
        let track = geo.bounds.height - 8.0;
        // No scrollbar in an editor too small to hold one (e.g. a note
        // window collapsing to its title bar).
        if total > view && track >= 32.0 {
            let thumb = (view / (total + view * 0.5) * track).clamp(32.0, track);
            let y = geo.bounds.y + 4.0 + (position / total).clamp(0.0, 1.0) * (track - thumb);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(Point::new(geo.scrollbar.x + 3.0, y), Size::new(4.0, thumb)),
                    border: Border::default().rounded(2.0),
                    ..renderer::Quad::default()
                },
                colors.scrollbar,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let geo = Geometry::new(layout.bounds(), &self.appearance);
        if matches!(state.drag, Some(Drag::Text { .. })) {
            return mouse::Interaction::Text;
        }
        match cursor.position_over(geo.bounds) {
            Some(p) if geo.scrollbar.contains(p) => mouse::Interaction::Idle,
            Some(p) if geo.page.contains(p) => mouse::Interaction::Text,
            _ => mouse::Interaction::None,
        }
    }
}

fn has_scrollbar(inner: &Inner) -> bool {
    let (_, total) = inner.scroll_metrics();
    total > inner.viewport_height
}

fn state_modifiers_shift(inner: &Inner) -> bool {
    inner.modifiers.shift()
}

fn quad(renderer: &mut iced::Renderer, bounds: Rectangle, color: Color) {
    if color.a <= 0.0 {
        return;
    }
    renderer.fill_quad(
        renderer::Quad { bounds, ..renderer::Quad::default() },
        color,
    );
}

/// Highlights the part of char range `range` that falls in paragraph `line`.
fn draw_range(
    renderer: &mut iced::Renderer,
    inner: &mut Inner,
    line: usize,
    range: Range<usize>,
    origin: Point,
    color: Color,
    include_newline: bool,
) {
    let line_start = inner.text.line_start(line);
    let line_end = inner.text.line_end(line);
    let start = range.start.clamp(line_start, line_end);
    let end = range.end.clamp(line_start, line_end);
    let (_, b0) = inner.text.char_to_line_byte(start);
    let (_, b1) = inner.text.char_to_line_byte(end);
    let newline_width = inner.appearance.size * 0.4;
    let paragraph = inner.paragraph(line);
    let runs: Vec<_> = paragraph.buffer().layout_runs().collect();
    let last = runs.len().saturating_sub(1);

    for (i, run) in runs.iter().enumerate() {
        let from = TextCursor::new_with_affinity(run.line_i, b0, Affinity::After);
        let to = TextCursor::new_with_affinity(run.line_i, b1, Affinity::Before);
        let mut span = if b1 > b0 { run.highlight(from, to) } else { None };
        if include_newline && i == last {
            let end_x = run.glyphs.iter().map(|g| g.x + g.w).fold(0.0, f32::max);
            span = Some(match span {
                Some((x, w)) => (x, w + newline_width),
                None if b0 >= run.glyphs.iter().map(|g| g.end).max().unwrap_or(0) => (end_x, newline_width),
                None => continue,
            });
        }
        if let Some((x, w)) = span.filter(|(_, w)| *w > 0.0) {
            quad(
                renderer,
                Rectangle::new(origin + Vector::new(x, run.line_top), Size::new(w, run.line_height)),
                color,
            );
        }
    }
}

impl<Message> Editor<'_, Message> {
    /// Returns `true` if the key was handled (and should be captured).
    fn handle_key(
        &self,
        inner: &mut Inner,
        key: &keyboard::Key,
        physical_key: key::Physical,
        modifiers: keyboard::Modifiers,
        text: Option<&str>,
        clipboard: &mut dyn Clipboard,
    ) -> bool {
        let command = modifiers.command();
        let shift = modifiers.shift();
        let jump = modifiers.jump();

        if command && !modifiers.alt() {
            if let Some(c) = key.to_latin(physical_key) {
                match c {
                    'a' => {
                        let len = inner.text.len();
                        inner.set_selection(Selection::new(0, len));
                    }
                    'c' => {
                        if !inner.text.selection.is_empty() {
                            clipboard.write(clipboard::Kind::Standard, inner.text.selected_text());
                        }
                    }
                    'x' => {
                        if let Some(s) = inner.cut() {
                            clipboard.write(clipboard::Kind::Standard, s);
                        }
                    }
                    'v' => {
                        if let Some(s) = clipboard.read(clipboard::Kind::Standard) {
                            inner.paste(&s);
                        }
                    }
                    'z' if shift => {
                        if inner.text.redo() {
                            inner.after_edit();
                        }
                    }
                    'z' => {
                        if inner.text.undo() {
                            inner.after_edit();
                        }
                    }
                    'y' => {
                        if inner.text.redo() {
                            inner.after_edit();
                        }
                    }
                    _ => {
                        // Let named keys (arrows, Home…) fall through below;
                        // other shortcuts belong to the application.
                        if !matches!(key, keyboard::Key::Named(_)) {
                            return false;
                        }
                    }
                }
                if !matches!(key, keyboard::Key::Named(_)) {
                    return true;
                }
            }
        }

        if let keyboard::Key::Named(named) = key {
            let motion = match named {
                key::Named::ArrowLeft if jump => Some(Motion::WordLeft),
                key::Named::ArrowRight if jump => Some(Motion::WordRight),
                key::Named::ArrowLeft => Some(Motion::Left),
                key::Named::ArrowRight => Some(Motion::Right),
                key::Named::ArrowUp => Some(Motion::Up),
                key::Named::ArrowDown => Some(Motion::Down),
                key::Named::Home if command => Some(Motion::DocStart),
                key::Named::End if command => Some(Motion::DocEnd),
                key::Named::Home => Some(Motion::LineStart),
                key::Named::End => Some(Motion::LineEnd),
                key::Named::PageUp => Some(Motion::PageUp),
                key::Named::PageDown => Some(Motion::PageDown),
                _ => None,
            };
            if let Some(motion) = motion {
                inner.move_caret(motion, shift);
                return true;
            }
            match named {
                key::Named::Enter => {
                    inner.enter();
                    return true;
                }
                key::Named::Backspace => {
                    inner.backspace(jump);
                    return true;
                }
                key::Named::Delete => {
                    inner.delete(jump);
                    return true;
                }
                key::Named::Space => {}
                _ => return false,
            }
        }

        // Plain text. Ctrl+Alt is AltGr on many layouts, so allow it.
        if command && !modifiers.alt() {
            return false;
        }
        match text {
            Some(t) if t.chars().any(|c| !c.is_control()) => {
                let t: String = t.chars().filter(|c| !c.is_control()).collect();
                inner.type_text(&t, self.smart_typography);
                true
            }
            _ => false,
        }
    }

    fn input_method<'b>(&self, inner: &mut Inner, state: &'b State, geo: &Geometry) -> InputMethod<&'b str> {
        if !inner.focused || !state.window_focused {
            return InputMethod::Disabled;
        }
        let (line, byte) = inner.text.char_to_line_byte(inner.text.selection.head);
        let caret = inner.caret_in(line, byte);
        let y = inner.line_y(line, geo.text_height * 2.0).unwrap_or(0.0);
        InputMethod::Enabled {
            cursor: Rectangle::new(
                Point::new(geo.text_x + caret.x, geo.text_y + y + caret.top),
                Size::new(1.0, caret.height),
            ),
            purpose: input_method::Purpose::Normal,
            preedit: state.preedit.as_ref().map(input_method::Preedit::as_ref),
        }
    }
}

impl<'a, Message, Theme> From<Editor<'a, Message>> for Element<'a, Message, Theme, iced::Renderer>
where
    Message: 'a,
    Theme: 'a,
{
    fn from(editor: Editor<'a, Message>) -> Self {
        Element::new(editor)
    }
}
