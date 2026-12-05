//! The main menu: a card with the Luthier name, the two big buttons and
//! recent projects, with bookmarks sticking out of its right edge.

use super::bookmarks::{TUCK, panel_frame, panel_ribbon};
use super::panels;
use super::style::{Pal, UI, badge, big_button, bold, flat, pretty_path};
use crate::app::{App, Message, Panel};
use crate::icons;
use crate::widgets::Facing;
use iced::widget::{Column, Space, column, container, mouse_area, row, scrollable, svg, text};
use iced::{Alignment, Background, Border, Element, Length, Size};

/// Width reserved on each side of the card for bookmarks.
const RIB_W: f32 = 200.0;

pub struct Geo {
    pub card: Size,
}

impl Geo {
    pub fn new(window: Size) -> Self {
        let w = (window.width - 2.0 * RIB_W - 16.0).clamp(360.0, 900.0);
        let h = (window.height - 72.0).clamp(300.0, 660.0);
        Self { card: Size::new(w, h) }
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
        .width(geo.card.width)
        .height(geo.card.height)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.page)),
            border: Border::default().rounded(18.0),
            text_color: Some(pal.text),
            ..container::Style::default()
        });

    margin(row![Space::new().width(RIB_W), card, Space::new().width(RIB_W)], pal, false)
}

/// The see-through margin behind everything on the main menu.
pub fn background<'a>(pal: Pal) -> Element<'a, Message> {
    margin(Space::new(), pal, true)
}

/// Tabs peeking out from behind the card's right edge (drawn under it).
pub fn tabs<'a>(app: &'a App, pal: Pal, geo: &Geo) -> Element<'a, Message> {
    let mut tabs = Column::new().spacing(8).padding(iced::Padding { top: 44.0, ..iced::Padding::ZERO });
    for panel in Panel::MENU {
        tabs = tabs.push(panel_ribbon(app, panel, Facing::Right, pal));
    }
    margin(
        row![
            Space::new().width(RIB_W + geo.card.width - TUCK),
            container(tabs).width(RIB_W + TUCK).height(geo.card.height),
        ],
        pal,
        false,
    )
}

/// The open panel, sliding out over the card from its right edge.
pub fn panel_layer<'a>(app: &'a App, pal: Pal, geo: &Geo) -> Element<'a, Message> {
    let p = app.anims.get("panel", app.now);
    let drawer: Element<'a, Message> = match app.panel {
        Some(panel) if p > 0.001 => {
            let width = (geo.card.width - 48.0).min(430.0);
            let body = panels::body(app, panel, pal);
            let frame = container(panel_frame(app, panel, body, pal)).width(width).height(geo.card.height - 16.0);
            container(container(frame).width(width * crate::anim::ease(p)).clip(true))
                .width(geo.card.width)
                .height(geo.card.height)
                .align_x(Alignment::End)
                .align_y(Alignment::Center)
                .padding(iced::Padding { right: 8.0, ..iced::Padding::ZERO })
                .into()
        }
        _ => Space::new().width(geo.card.width).height(geo.card.height).into(),
    };

    margin(row![Space::new().width(RIB_W), drawer, Space::new().width(RIB_W)], pal, false)
}
