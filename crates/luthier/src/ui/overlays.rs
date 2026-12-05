//! Context menus, the drag ghost and toasts.

use super::style::{Pal, UI, card, file_icon, flat, icon_button};
use crate::app::{App, ContextMenu, Drag, Message, Toast};
use crate::icons;
use iced::widget::{Column, Space, button, container, mouse_area, opaque, pin, row, stack, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Point};

const MENU_W: f32 = 236.0;
const ITEM_H: f32 = 32.0;

pub fn context_menu<'a>(app: &'a App, menu: &'a ContextMenu, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let p = crate::anim::ease(app.anims.get_or("menu", app.now, true));
    let mut items = Column::new().spacing(1);
    for item in &menu.items {
        let color = if item.danger { pal.danger } else { pal.text };
        items = items.push(
            flat(
                container(
                    row![
                        icons::icon(item.icon, 15.0).color(if item.danger { pal.danger } else { pal.muted }),
                        text(item.label.clone()).size(UI).font(ui).color(color),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .height(Length::Fill)
                .align_y(Alignment::Center),
                pal,
                false,
            )
            .width(Length::Fill)
            .height(ITEM_H)
            .padding([0, 10])
            .on_press(Message::MenuPick(Box::new(item.message.clone()))),
        );
    }
    let height = menu.items.len() as f32 * (ITEM_H + 1.0) + 12.0;
    let x = menu.at.x.min(app.window.width - MENU_W - 8.0).max(4.0);
    let y = menu.at.y.min(app.window.height - height - 8.0).max(4.0);
    let card = container(items).width(MENU_W).padding(5).style(card(pal, 10.0));
    stack![
        opaque(
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                .on_press(Message::CloseMenu)
                .on_right_press(Message::CloseMenu)
        ),
        pin(opaque(card)).position(Point::new(x, y + (1.0 - p) * -6.0)).width(Length::Fill).height(Length::Fill),
    ]
    .into()
}

/// A small label following the cursor while a sidebar row is dragged.
pub fn drag_ghost<'a>(app: &'a App, pal: Pal) -> Option<Element<'a, Message>> {
    let Some(Drag::Row { path, at, active: true, .. }) = &app.drag else { return None };
    let node = app.project.as_ref()?.find(path)?;
    let icon: Element<'a, Message> = if node.is_folder() {
        icons::icon("folder", 14.0).color(pal.muted).into()
    } else {
        file_icon(&node.name, pal)
    };
    let label = row![icon, text(node.title().to_owned()).size(UI).font(app.fonts.ui).color(pal.text)]
        .spacing(8)
        .align_y(Alignment::Center);
    let ghost = container(label).padding([5, 10]).style(move |_| container::Style {
        background: Some(Background::Color(pal.page)),
        border: Border { color: pal.accent, width: 1.0, radius: 8.0.into() },
        shadow: pal.shadow(),
        ..container::Style::default()
    });
    Some(pin(ghost).position(Point::new(at.x + 14.0, at.y + 6.0)).width(Length::Fill).height(Length::Fill).into())
}

pub fn toast<'a>(app: &'a App, toast: &'a Toast, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let p = crate::anim::ease(app.anims.get_or("toast", app.now, true));
    let (icon, tint) = if toast.error { ("circle-alert", pal.danger) } else { ("info", pal.accent) };
    let mut line = row![icons::icon(icon, 16.0).color(tint), text(toast.text.clone()).size(UI).font(ui).color(pal.text)]
        .spacing(10)
        .align_y(Alignment::Center);
    if let Some(id) = &toast.undo {
        line = line.push(
            button(text("Undo").size(UI).font(super::style::bold(ui)).color(pal.accent))
                .padding([4, 10])
                .style(move |_, status| button::Style {
                    background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                        .then_some(Background::Color(pal.hover())),
                    border: Border::default().rounded(6.0),
                    ..button::Style::default()
                })
                .on_press(Message::Undo(id.clone())),
        );
    }
    line = line.push(icon_button("x", pal, Some(Message::DismissToast)));
    let body = container(line).padding(Padding { top: 4.0, right: 4.0, bottom: 4.0, left: 14.0 }).style(move |t| {
        let mut s = card(pal, 12.0)(t);
        s.border.color = Color { a: 0.6, ..tint };
        s
    });
    container(opaque(body))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::End)
        .padding(Padding { bottom: 6.0 + 16.0 * p, ..Padding::ZERO })
        .into()
}
