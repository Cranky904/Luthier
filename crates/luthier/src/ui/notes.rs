//! Note bookmarks hanging from the top right, and note windows.

use super::bookmarks::{Handlers, Spec, Tab, size, strip};
use super::style::{Pal, UI, bold, icon_button};
use crate::app::{App, Message, NoteEntry, NoteKey, NoteWindow};
use crate::icons::{self, darker, mix};
use crate::notes::{DOCK_ZONE, TOP_BAR};
use crate::widgets::Facing;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Space, column, container, mouse_area, opaque, pin, row, scrollable, stack, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Point, Rectangle, Size, mouse};

/// Space between note tabs.
const SPACING: f32 = 6.0;
/// Room right of the last tab.
const RIGHT: f32 = 18.0;
/// The visible part of a note tab (below the project bar).
const TAB_SIZE: Size = Size::new(36.0, 30.0);
/// Below this much of the morph a note is drawn as a plain shape; above it
/// the real window fades in.
const SHOW: f32 = 0.5;

fn note_spec<'a>(app: &App, note: &'a NoteEntry) -> Spec<'a> {
    // An open note has turned into its window: the tab's slot closes up as
    // the window grows and opens again as the window shrinks back into it.
    // Nothing is drawn in the slot meanwhile; the window is.
    let out = app.anims.get(&format!("win:{}", note.key.anim_key()), app.now);
    let ghost = app.windows.iter().chain(&app.leaving).any(|w| w.key == note.key);
    Spec {
        icon: &note.icon,
        label: &note.title,
        color: note.color,
        facing: Facing::Down,
        hover: app.anims.get(&note.key.anim_key(), app.now),
        active: false,
        hidden: out,
        collapse: true,
        expand: false,
        ghost,
    }
}

/// The note tabs plus the "new note" one, in order.
fn note_tabs<'a>(app: &'a App, pal: Pal) -> Vec<Tab<'a>> {
    let mut tabs = Vec::new();
    let mut previous_local = true;
    for note in &app.notes {
        // A little gap between this project's notes and shared ones.
        let gap_before = if previous_local && !note.local { 10.0 } else { 0.0 };
        previous_local = note.local;
        let key = note.key.clone();
        tabs.push(Tab {
            spec: note_spec(app, note),
            handlers: Handlers {
                enter: Message::NoteHover(key.clone(), true),
                exit: Message::NoteHover(key.clone(), false),
                press: Message::NotePress(key.clone()),
                right_press: Some(Message::NoteContext(key.clone())),
            },
            gap_before,
        });
    }
    tabs.push(Tab {
        spec: Spec {
            icon: "plus",
            label: "New note",
            color: pal.muted,
            facing: Facing::Down,
            hover: app.anims.get("note:+", app.now),
            active: false,
            hidden: 0.0,
            collapse: false,
            expand: false,
            ghost: false,
        },
        handlers: Handlers {
            enter: Message::PlusHover(true),
            exit: Message::PlusHover(false),
            press: Message::NewNoteDialog,
            right_press: Some(Message::PlusContext),
        },
        gap_before: 0.0,
    });
    tabs
}

fn max_strip_width(app: &App) -> f32 {
    (app.window.width * 0.55).max(200.0)
}

/// The row of note tabs (plus the "new note" one) at the top right.
pub fn ribbons(app: &App, pal: Pal) -> Element<'_, Message> {
    let (strip, width) = strip(note_tabs(app, pal), SPACING, app.fonts.ui);
    let max = max_strip_width(app);
    let strip: Element<'_, Message> = if width > max {
        scrollable(strip).direction(Direction::Horizontal(Scrollbar::hidden())).width(max).into()
    } else {
        strip
    };
    container(strip)
        .width(Length::Fill)
        .height(Length::Shrink)
        .align_x(Alignment::End)
        .padding(Padding { top: TOP_BAR - super::bookmarks::TUCK, right: RIGHT, ..Padding::ZERO })
        .into()
}

/// Where the visible part of a note's tab is (with its slot fully open),
/// when the note has a tab on screen.
pub fn tab_rect(app: &App, pal: Pal, key: &NoteKey) -> Option<Rectangle> {
    app.project.as_ref()?;
    let tabs = note_tabs(app, pal);
    let mut total = 0.0;
    for tab in &tabs {
        if tab.gap_before > 0.0 {
            total += tab.gap_before + SPACING;
        }
        total += size(&tab.spec).0 + SPACING;
    }
    let shown = (total - SPACING).max(0.0).min(max_strip_width(app));
    let left = app.window.width - RIGHT - shown;
    let mut x = left;
    for (tab, note) in tabs.iter().zip(&app.notes) {
        if tab.gap_before > 0.0 {
            x += tab.gap_before + SPACING;
        }
        let width = size(&tab.spec).0;
        if &note.key == key {
            // The tab sits at the right of its (maybe half-closed) slot.
            let at = (x + width - TAB_SIZE.width).clamp(left, (left + shown - TAB_SIZE.width).max(left));
            return Some(Rectangle::new(Point::new(at, TOP_BAR), TAB_SIZE));
        }
        x += width + SPACING;
    }
    None
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_rect(a: Rectangle, b: Rectangle, t: f32) -> Rectangle {
    Rectangle {
        x: lerp(a.x, b.x, t),
        y: lerp(a.y, b.y, t),
        width: lerp(a.width, b.width, t),
        height: lerp(a.height, b.height, t),
    }
}

/// The band at the top that lights up while a note window is dragged:
/// letting go with the cursor inside it tucks the note back into its tab.
pub fn dock_zone(app: &App, pal: Pal) -> Option<Element<'_, Message>> {
    let shown = app.anims.get("dragwin", app.now);
    if shown <= 0.001 {
        return None;
    }
    let over = app.anims.get("dock", app.now);
    let accent = pal.accent;
    let zone = container(Space::new()).width(Length::Fill).height(DOCK_ZONE - 8.0).style(move |_| container::Style {
        background: Some(Background::Color(Color { a: (0.03 + 0.09 * over) * shown, ..accent })),
        border: Border {
            color: Color { a: (0.3 + 0.6 * over) * shown, ..accent },
            width: 1.0 + over,
            radius: 14.0.into(),
        },
        ..container::Style::default()
    });
    Some(container(zone).padding(Padding { top: 4.0, right: 6.0, left: 6.0, bottom: 0.0 }).width(Length::Fill).height(Length::Fill).into())
}

/// Every open note window, in z-order, plus closed ones still shrinking
/// back into their tabs (under the open ones).
pub fn windows(app: &App, pal: Pal) -> Element<'_, Message> {
    let layers: Vec<Element<'_, Message>> =
        app.leaving.iter().chain(&app.windows).map(|w| note_window(app, w, pal)).collect();
    stack(layers).width(Length::Fill).height(Length::Fill).into()
}

/// One note window, part way through turning from its tab into a window
/// (`win:` animation at 1 = fully a window).
fn note_window<'a>(app: &'a App, w: &'a NoteWindow, pal: Pal) -> Element<'a, Message> {
    let key = w.key.clone();
    let t = app.anims.get_or(&format!("win:{}", key.anim_key()), app.now, true).clamp(0.0, 1.0);
    let full = Rectangle::new(w.pos, w.size);
    let tab = tab_rect(app, pal, &key);
    // Without a tab (on the main menu) the window just grows in place.
    let from = tab.unwrap_or_else(|| {
        let shrink = Size::new(w.size.width * 0.92, w.size.height * 0.92);
        Rectangle::new(full.center() - iced::Vector::new(shrink.width / 2.0, shrink.height / 2.0), shrink)
    });
    // Whole pixels: text inside a clipped container at fractional bounds
    // can fail to draw.
    let rect = {
        let r = lerp_rect(from, full, t);
        Rectangle { x: r.x.round(), y: r.y.round(), width: r.width.round(), height: r.height.round() }
    };
    let fade = if tab.is_some() { 1.0 } else { t };

    // The tab's colours, which the window starts from and returns to.
    let tab_bg = darker(w.color);
    let fg = mix(w.color, Color::WHITE, 0.12);
    let tab_border = Color { a: 0.16, ..fg };
    let shell_bg = mix(tab_bg, pal.page, t.min(1.0));
    let radius = if tab.is_some() {
        iced::border::Radius::default().top(lerp(0.0, 12.0, t)).bottom(lerp(10.0, 12.0, t))
    } else {
        12.0.into()
    };
    let mut shadow = pal.shadow();
    shadow.color.a *= t;

    let accent = w.color;
    let docking = app.docking.as_ref() == Some(&key);
    let border = Border {
        color: if docking { accent } else { mix(tab_border, mix(pal.border, accent, 0.35), t) },
        width: if docking { 2.0 } else { 1.0 },
        radius,
    };

    if t < SHOW {
        // Still mostly a tab: a plain shape carrying the tab's icon.
        // A fixed box for the glyph, so it is not re-shaped every frame.
        let glyph = container(icons::icon(&w.icon, 16.0).color(Color { a: fade, ..fg })).center_x(20).center_y(20);
        let icon = container(glyph)
            .center_x(Length::Fill)
            .height(lerp(TAB_SIZE.height, 38.0, t / SHOW).round())
            .align_y(Alignment::Center);
        let shape = container(icon)
            .width(rect.width)
            .height(rect.height)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color { a: fade, ..shell_bg })),
                border: Border { color: Color { a: border.color.a * fade, ..border.color }, ..border },
                shadow,
                ..container::Style::default()
            });
        return pin(shape).position(rect.position()).width(Length::Fill).height(Length::Fill).into();
    }

    let ui = app.fonts.ui;
    let tint = darker(w.color);
    let title_bar = mouse_area(
        container(
            row![
                icons::icon(&w.icon, 15.0).color(fg),
                text(if docking { "Let go to tuck it away".to_owned() } else { w.title.clone() })
                    .size(UI)
                    .font(bold(ui))
                    .color(pal.heading)
                    .width(Length::Fill)
                    .wrapping(text::Wrapping::None),
                if w.is_dirty() {
                    Element::from(text("•").size(UI).color(pal.muted))
                } else {
                    Space::new().into()
                },
                icon_button("x", pal, Some(Message::CloseNote(key.clone()))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .height(38)
        .padding(Padding { left: 12.0, right: 4.0, ..Padding::ZERO })
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.55, ..tint })),
            border: Border { radius: iced::border::Radius::default().top(12.0), ..Border::default() },
            ..container::Style::default()
        }),
    )
    .on_press(Message::WindowGrab(key.clone()))
    .on_right_press(Message::NoteContext(key.clone()))
    .interaction(mouse::Interaction::Grab);

    let editor_key = key.clone();
    let editor = luthier_editor::editor(&w.content)
        .appearance(app.note_appearance())
        .smart_typography(app.config.editor.smart_typography)
        .on_event(move |e| Message::NoteEditor(editor_key.clone(), e));

    let grip = mouse_area(container(icons::icon("grip", 11.0).color(pal.muted)).center_x(20).center_y(20))
        .on_press(Message::WindowResizeGrab(key.clone()))
        .interaction(mouse::Interaction::ResizingDiagonallyDown);

    let body = stack![
        container(editor).padding(Padding { bottom: 10.0, ..Padding::ZERO }).width(Length::Fill).height(Length::Fill),
        container(grip).width(Length::Fill).height(Length::Fill).align_x(Alignment::End).align_y(Alignment::End),
    ];

    let mut content = stack![column![title_bar, body]];
    // Fading in from the tab's shape: a veil in the shape's colour.
    let veil = 1.0 - (t - SHOW) / (1.0 - SHOW);
    if veil > 0.001 {
        let veil_color = Color { a: veil.clamp(0.0, 1.0) * fade.max(0.0), ..shell_bg };
        content = content.push(container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| {
            container::Style {
                background: Some(Background::Color(veil_color)),
                border: Border { radius, ..Border::default() },
                ..container::Style::default()
            }
        }));
    }

    let window = container(content)
        .width(rect.width)
        .height(rect.height)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: fade, ..pal.page })),
            border: Border { color: Color { a: border.color.a * fade, ..border.color }, ..border },
            shadow,
            text_color: Some(pal.text),
            ..container::Style::default()
        });
    pin(opaque(window)).position(rect.position()).width(Length::Fill).height(Length::Fill).into()
}
