//! The main menu: a card with the Luthier name, the two big buttons and
//! recent projects, with tabs peeking out from behind its right edge.
//!
//! Opening a tab makes the card thinner and slide left while the tab's
//! panel comes out from behind it as a second card on its right (covering
//! the other tabs); the open tab then sticks out of the panel's edge.

use super::bookmarks::{TUCK, panel_frame, panel_ribbon};
use super::panels;
use super::style::{Pal, UI, badge, big_button, bold, flat, pretty_path};
use crate::app::{App, Message, Panel};
use crate::icons;
use crate::widgets::Facing;
use iced::widget::{Column, Space, column, container, mouse_area, pin, row, scrollable, stack, svg, text};
use iced::{Alignment, Background, Border, Element, Length, Point, Size};

/// Width reserved on each side of the card for tabs (closed state).
const RIB_W: f32 = 200.0;
/// Space between the card and an open panel.
const GAP: f32 = 14.0;
/// Room kept right of the panel for its tab.
const TAB_ROOM: f32 = 70.0;
const TAB_STEP: f32 = 48.0;
const TAB_TOP: f32 = 44.0;

/// Where the card, the panel and the tabs are, for panel progress `p`.
pub struct Geo {
    pub top: f32,
    pub height: f32,
    pub card_x: f32,
    pub card_w: f32,
    pub panel_x: f32,
    pub panel_w: f32,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Geo {
    pub fn new(window: Size, p: f32) -> Self {
        let height = (window.height - 72.0).clamp(300.0, 660.0);
        let top = ((window.height - height) / 2.0).max(0.0);
        let closed_w = (window.width - 2.0 * RIB_W - 16.0).clamp(360.0, 900.0);
        let closed_x = (window.width - closed_w) / 2.0;

        let panel_w = (window.width - 420.0 - GAP - TAB_ROOM - 40.0).clamp(300.0, 440.0);
        let open_w = (window.width - panel_w - GAP - TAB_ROOM - 40.0).clamp(420.0, 620.0).min(closed_w);
        let group = open_w + GAP + panel_w;
        let open_x = ((window.width - group) / 2.0).min(window.width - group - TAB_ROOM).max(16.0);

        let card_x = lerp(closed_x, open_x, p);
        let card_w = lerp(closed_w, open_w, p);
        // The panel starts tucked behind the card's right edge.
        let panel_x = lerp(card_x + card_w - panel_w, open_x + open_w + GAP, p);
        Self { top, height, card_x, card_w, panel_x, panel_w }
    }
}

fn margin<'a>(content: impl Into<Element<'a, Message>>, pal: Pal, fill: bool) -> Element<'a, Message> {
    let c = container(content).center(Length::Fill);
    if fill {
        c.style(move |_| container::Style {
            background: Some(Background::Color(pal.margin)),
            ..container::Style::default()
        })
        .into()
    } else {
        c.into()
    }
}

pub fn base<'a>(app: &'a App, pal: Pal, geo: &Geo) -> Element<'a, Message> {
    let ui = app.fonts.ui;

    let title = row![
        svg(svg::Handle::from_memory(icons::LUTHIER_SVG)).width(40).height(40),
        text("Luthier").size(32).font(app.fonts.editor).color(pal.heading),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let buttons = row![
        big_button("New project", "plus", true, pal, ui).on_press(Message::NewProjectDialog),
        big_button("Open project", "folder-open", false, pal, ui).on_press(Message::OpenProject),
    ]
    .spacing(12);

    let mut recent = Column::new().spacing(2);
    let cards: Vec<_> = app.recent.iter().collect();
    if cards.is_empty() {
        recent = recent.push(
            text("Your projects will show up here.").size(UI).font(ui).color(pal.muted),
        );
    }
    for card in cards {
        let mut line = row![
            badge(&card.icon, card.color, 34.0),
            column![
                text(card.title.clone()).size(UI + 1.0).font(bold(ui)).color(if card.exists { pal.text } else { pal.muted }),
                text(if card.exists { pretty_path(&card.path) } else { format!("Missing — {}", pretty_path(&card.path)) })
                    .size(UI - 2.0)
                    .font(ui)
                    .color(pal.muted),
            ]
            .spacing(1)
            .width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if !card.exists {
            line = line.push(text("Remove").size(UI - 2.0).font(ui).color(pal.muted));
        }
        let message = if card.exists { Message::OpenRecent(card.path.clone()) } else { Message::ForgetRecent(card.path.clone()) };
        recent = recent.push(
            mouse_area(flat(line, pal, false).width(Length::Fill).padding([7, 10]).on_press(message))
                .on_right_press(Message::RecentContext(card.path.clone())),
        );
    }

    let content = column![
        title,
        Space::new().height(30),
        buttons,
        Space::new().height(30),
        text("Recent projects").size(UI - 1.0).font(bold(ui)).color(pal.muted),
        scrollable(recent).height(Length::Fill).spacing(4),
    ]
    .spacing(8);

    let card = container(content)
        .padding(iced::Padding { top: 36.0, right: 36.0, bottom: 24.0, left: 40.0 })
        .width(geo.card_w)
        .height(geo.height)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.page)),
            border: Border::default().rounded(18.0),
            text_color: Some(pal.text),
            ..container::Style::default()
        });

    pin(card).position(Point::new(geo.card_x, geo.top)).width(Length::Fill).height(Length::Fill).into()
}

/// The see-through margin behind everything on the main menu. Clicking it
/// closes an open panel.
pub fn background<'a>(app: &App, pal: Pal) -> Element<'a, Message> {
    let fill = margin(Space::new(), pal, true);
    if app.panel_open { mouse_area(fill).on_press(Message::ClosePanel).into() } else { fill }
}

/// Tabs peeking out from behind the card's right edge (drawn under it).
/// While a panel is open they all tuck away behind it.
pub fn tabs<'a>(app: &'a App, pal: Pal, geo: &Geo) -> Element<'a, Message> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();
    for (i, panel) in Panel::MENU.into_iter().enumerate() {
        let at = Point::new(geo.card_x + geo.card_w - TUCK, geo.top + TAB_TOP + i as f32 * TAB_STEP);
        layers.push(pin(panel_ribbon(app, panel, Facing::Right, pal)).position(at).width(Length::Fill).height(Length::Fill).into());
    }
    stack(layers).width(Length::Fill).height(Length::Fill).into()
}

/// The open panel: a card beside the main one (drawn under it, so it
/// slides out from behind it).
pub fn panel_layer<'a>(app: &'a App, pal: Pal, geo: &Geo) -> Element<'a, Message> {
    let Some(panel) = app.panel else { return Space::new().into() };
    if app.anims.get("panel", app.now) <= 0.001 {
        return Space::new().into();
    }
    let body = panels::body(app, panel, pal);
    let frame = container(panel_frame(app, panel, body, pal)).width(geo.panel_w).height(geo.height);
    pin(frame).position(Point::new(geo.panel_x, geo.top)).width(Length::Fill).height(Length::Fill).into()
}
