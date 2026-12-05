//! Note bookmarks hanging from the top right, and note windows.

use super::bookmarks::{Handlers, Spec, ribbon, size};
use super::style::{Pal, UI, bold, icon_button};
use crate::app::{App, Message, NoteEntry};
use crate::icons::{self, darker, mix};
use crate::notes::TOP_BAR;
use crate::widgets::Facing;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Row, Space, column, container, mouse_area, opaque, pin, row, scrollable, stack, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, mouse};

fn note_spec<'a>(app: &App, note: &'a NoteEntry) -> Spec<'a> {
    // A note whose window is open has popped out of its tab: the tab tucks
    // away, unless that window is being dragged back over the tab row.
    let out = crate::anim::ease(app.anims.get(&format!("win:{}", note.key.anim_key()), app.now));
    let docking = crate::anim::ease(app.anims.get(&format!("dock:{}", note.key.anim_key()), app.now));
    Spec {
        icon: &note.icon,
        label: &note.title,
        color: note.color,
        facing: Facing::Down,
        hover: app.anims.get(&note.key.anim_key(), app.now).max(docking),
        active: false,
        hidden: out * (1.0 - docking),
        collapse: true,
    }
}

/// Width of the notes tab row (used to know where a window can dock).
pub fn strip_width(app: &App) -> f32 {
    let tabs: f32 = app.notes.iter().map(|n| size(&note_spec(app, n)).0 + 6.0).sum();
    tabs + 42.0
}

/// The row of note bookmarks (plus the "new note" one) at the top right.
pub fn ribbons(app: &App, pal: Pal) -> Element<'_, Message> {
    let ui = app.fonts.ui;
    let mut strip = Row::new().spacing(6).align_y(Alignment::Start);
    let mut width = 0.0;
    let mut previous_local = true;
    for note in &app.notes {
        if previous_local && !note.local {
            // A little gap between this project's notes and shared ones.
            strip = strip.push(Space::new().width(10));
            width += 15.0;
        }
        previous_local = note.local;
        let spec = note_spec(app, note);
        width += size(&spec).0 + 6.0;
        let key = note.key.clone();
        let hover_key = note.key.clone();
        strip = strip.push(ribbon(
            spec,
            ui,
            Handlers {
                hover: Box::new(move |on| Message::NoteHover(hover_key.clone(), on)),
                press: Message::NotePress(key.clone()),
                right_press: Some(Message::NoteContext(key)),
            },
        ));
    }
    let plus = Spec {
        icon: "plus",
        label: "New note",
        color: pal.muted,
        facing: Facing::Down,
        hover: app.anims.get("note:+", app.now),
        active: false,
        hidden: 0.0,
        collapse: false,
    };
    width += size(&plus).0;
    strip = strip.push(ribbon(
        plus,
        ui,
        Handlers {
            hover: Box::new(Message::PlusHover),
            press: Message::NewNoteDialog,
            right_press: Some(Message::PlusContext),
        },
    ));

    let max = (app.window.width * 0.55).max(200.0);
    let strip: Element<'_, Message> = if width > max {
        scrollable(strip).direction(Direction::Horizontal(Scrollbar::hidden())).width(max).into()
    } else {
        strip.into()
    };
    container(strip)
        .width(Length::Fill)
        .height(Length::Shrink)
        .align_x(Alignment::End)
        .padding(Padding { top: TOP_BAR - super::bookmarks::TUCK, right: 18.0, ..Padding::ZERO })
        .into()
}

/// Every open note window, in z-order.
pub fn windows(app: &App, pal: Pal) -> Element<'_, Message> {
    let ui = app.fonts.ui;
    let mut layers: Vec<Element<'_, Message>> = Vec::new();
    for w in &app.windows {
        let key = w.key.clone();
        let appear = crate::anim::ease(app.anims.get_or(&format!("win:{}", key.anim_key()), app.now, true));
        let tint = darker(w.color);
        let fg = mix(w.color, Color::WHITE, 0.12);

        let title_bar = mouse_area(
            container(
                row![
                    icons::icon(&w.icon, 15.0).color(fg),
                    text(if app.docking.as_ref() == Some(&key) { "Let go to tuck it away".to_owned() } else { w.title.clone() })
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

        let grip = mouse_area(
            container(icons::icon("grip", 11.0).color(pal.muted)).center_x(20).center_y(20),
        )
        .on_press(Message::WindowResizeGrab(key.clone()))
        .interaction(mouse::Interaction::ResizingDiagonallyDown);

        let body = stack![
            container(editor).padding(Padding { bottom: 10.0, ..Padding::ZERO }).width(Length::Fill).height(Length::Fill),
            container(grip).width(Length::Fill).height(Length::Fill).align_x(Alignment::End).align_y(Alignment::End),
        ];

        let accent = w.color;
        let docking = app.docking.as_ref() == Some(&key);
        // While being dragged onto the tab row the window compacts to its
        // title bar just below the tabs, so the slot it returns to shows.
        let d = crate::anim::ease(app.anims.get(&format!("dock:{}", key.anim_key()), app.now));
        let lerp = |a: f32, b: f32| a + (b - a) * d;
        let width = lerp(w.size.width, w.size.width.min(260.0));
        let height = lerp(w.size.height, 40.0);
        let docked_y = w.pos.y.max(TOP_BAR + 58.0);
        let docked_x = w.pos.x + (w.size.width - width);
        let window = container(column![title_bar, body])
            .width(width)
            .height(height)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.page)),
                border: Border {
                    color: if docking { accent } else { mix(pal.border, accent, 0.35) },
                    width: if docking { 2.0 } else { 1.0 },
                    radius: 12.0.into(),
                },
                shadow: pal.shadow(),
                text_color: Some(pal.text),
                ..container::Style::default()
            });

        let pos = iced::Point::new(lerp(w.pos.x, docked_x), lerp(w.pos.y, docked_y) + (1.0 - appear) * 14.0);
        layers.push(pin(opaque(window)).position(pos).width(Length::Fill).height(Length::Fill).into());
    }
    stack(layers).width(Length::Fill).height(Length::Fill).into()
}
