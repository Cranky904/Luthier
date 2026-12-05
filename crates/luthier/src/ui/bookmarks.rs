//! Bookmarks (rounded squares that widen to show their name) and the
//! panels they open.

use super::style::{Pal, UI, bold, card, icon_button, label_width};
use crate::app::{App, Message, Panel};
use crate::icons::{self, darker, mix};
use crate::widgets::Facing;
use iced::widget::{column, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, mouse};

/// Everything needed to draw one ribbon.
pub struct Spec<'a> {
    pub icon: &'a str,
    pub label: &'a str,
    pub color: Color,
    pub facing: Facing,
    /// Hover expansion, 0..1.
    pub hover: f32,
    /// Whether its panel/window is open (stays expanded).
    pub active: bool,
    /// 0 visible … 1 fully tucked away.
    pub hidden: f32,
    /// Whether a hidden tab also gives up its width (so neighbours close
    /// the gap) rather than leaving its slot.
    pub collapse: bool,
}

#[derive(Clone)]
pub struct Handlers {
    pub enter: Message,
    pub exit: Message,
    pub press: Message,
    pub right_press: Option<Message>,
}

/// One tab in a row of tabs (see [`strip`]).
pub struct Tab<'a> {
    pub spec: Spec<'a>,
    pub handlers: Handlers,
    /// Hovered or open: its widened copy takes the pointer, not its slot.
    pub live: bool,
    /// Extra space before this tab.
    pub gap_before: f32,
}

/// Which way widened tabs grow over their neighbours.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Grow {
    Right,
    Left,
}

/// How much of a tab stays tucked under the UI it belongs to.
pub const TUCK: f32 = 14.0;

/// (thickness across, resting visible length, extra length on hover)
fn metrics(facing: Facing) -> (f32, f32, f32) {
    match facing {
        Facing::Right => (40.0, 40.0, 0.0),
        Facing::Down => (36.0, 30.0, 8.0),
    }
}

/// Outer size of a tab in its current state, including the tucked part.
pub fn size(spec: &Spec<'_>) -> (f32, f32) {
    let (thick, rest, extra) = metrics(spec.facing);
    let open = if spec.active { 1.0 } else { spec.hover };
    let label = label_width(spec.label, UI) + 10.0;
    let shown = 1.0 - spec.hidden.clamp(0.0, 1.0);
    match spec.facing {
        Facing::Right => (TUCK + (rest + label * open) * shown, thick),
        Facing::Down => {
            let width = thick + label * open;
            (if spec.collapse { width * shown } else { width }, TUCK + (rest + extra * open) * shown)
        }
    }
}

/// A tab sticking out from behind an edge of the interface. It widens to
/// show its name on hover and stays out while its panel/window is open.
/// Without handlers it is only drawn (it ignores the mouse).
pub fn ribbon<'a>(spec: Spec<'_>, ui: Font, h: Option<Handlers>) -> Element<'a, Message> {
    let (w, hgt) = size(&spec);
    if w < 1.0 {
        return iced::widget::Space::new().width(0).height(hgt).into();
    }
    let (thick, _, _) = metrics(spec.facing);
    let open = if spec.active { 1.0 } else { spec.hover };
    let bg = darker(spec.color);
    let fg = mix(spec.color, Color::WHITE, 0.12);
    let label_color = Color { a: open.clamp(0.0, 1.0), ..fg };
    let active = spec.active;
    let facing = spec.facing;

    let label = text(spec.label.to_owned()).size(UI).font(bold(ui)).color(label_color).wrapping(text::Wrapping::None);
    let (visible_w, visible_h, pad) = match spec.facing {
        Facing::Right => (w - TUCK, hgt, iced::Padding { left: TUCK, ..iced::Padding::ZERO }),
        Facing::Down => (w, hgt - TUCK, iced::Padding { top: TUCK, ..iced::Padding::ZERO }),
    };
    let glyph = container(icons::icon(spec.icon, 16.0).color(fg)).center_x(thick).center_y(visible_h.max(0.0));
    let body = container(
        container(row![glyph, label].align_y(Alignment::Center)).width(visible_w.max(0.0)).height(visible_h.max(0.0)),
    )
    .padding(pad)
    .width(w)
    .height(hgt)
    .clip(true)
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: Color { a: if active { 0.7 } else { 0.16 + 0.3 * open }, ..fg },
            width: 1.0,
            // Square where the tab meets the edge, rounded on the outside.
            radius: match facing {
                Facing::Right => iced::border::Radius::default().right(10.0),
                Facing::Down => iced::border::Radius::default().bottom(10.0),
            },
        },
        ..container::Style::default()
    });

    let Some(h) = h else { return body.into() };
    let mut area = mouse_area(body)
        .on_enter(h.enter)
        .on_exit(h.exit)
        .on_press(h.press)
        .interaction(mouse::Interaction::Pointer);
    if let Some(m) = h.right_press {
        area = area.on_right_press(m);
    }
    area.into()
}

/// A row of tabs whose resting squares never move: a widened tab is drawn
/// over its neighbours instead of pushing them aside. Returns the row and
/// its width.
pub fn strip<'a>(tabs: Vec<Tab<'_>>, spacing: f32, grow: Grow, ui: Font) -> (Element<'a, Message>, f32) {
    let mut base = iced::widget::Row::new().spacing(spacing).align_y(Alignment::Start);
    let mut overlays: Vec<Element<'a, Message>> = Vec::new();
    let mut x = 0.0;
    for tab in tabs {
        if tab.gap_before > 0.0 {
            base = base.push(iced::widget::Space::new().width(tab.gap_before));
            x += tab.gap_before + spacing;
        }
        let resting = Spec { hover: 0.0, active: false, ..tab.spec };
        let slot_w = size(&resting).0;
        let open = if tab.spec.active { 1.0 } else { tab.spec.hover };
        let shown = tab.spec.hidden < 0.999;
        base = base.push(ribbon(resting, ui, (!tab.live).then(|| tab.handlers.clone())));
        if open > 0.01 && shown {
            let full_w = size(&tab.spec).0;
            let offset = match grow {
                Grow::Right => x,
                Grow::Left => (x + slot_w - full_w).max(0.0),
            };
            let live = tab.live;
            overlays.push(
                row![iced::widget::Space::new().width(offset), ribbon(tab.spec, ui, live.then_some(tab.handlers))].into(),
            );
        }
        // Same arithmetic as the row: every child is followed by `spacing`.
        x += slot_w + spacing;
    }
    let width = (x - spacing).max(0.0);
    let mut layers: Vec<Element<'a, Message>> = vec![base.into()];
    layers.extend(overlays);
    (iced::widget::stack(layers).into(), width)
}

/// A system tab (settings, stats…).
pub fn panel_tab<'a>(app: &App, panel: Panel, facing: Facing, pal: Pal) -> Tab<'a> {
    let p = app.anims.get("panel", app.now);
    let active = app.panel == Some(panel) && app.panel_open;
    let other_open = app.panel.is_some_and(|q| q != panel);
    Tab {
        spec: Spec {
            icon: panel.icon(),
            label: panel.label(),
            color: pal.accent,
            facing,
            hover: app.anims.get(panel.key(), app.now),
            active,
            hidden: if other_open { crate::anim::ease(p) } else { 0.0 },
            collapse: false,
        },
        handlers: Handlers {
            enter: Message::BookmarkHover(panel, true),
            exit: Message::BookmarkHover(panel, false),
            press: Message::TogglePanel(panel),
            right_press: None,
        },
        live: active || app.hovered_bookmark == Some(panel),
        gap_before: 0.0,
    }
}

/// A system tab on its own (the main menu's column, where widening pushes
/// nothing aside).
pub fn panel_ribbon<'a>(app: &App, panel: Panel, facing: Facing, pal: Pal) -> Element<'a, Message> {
    let tab = panel_tab(app, panel, facing, pal);
    ribbon(tab.spec, app.fonts.ui, Some(tab.handlers))
}

/// The frame around a panel's content: a card with a header.
pub fn panel_frame<'a>(app: &App, panel: Panel, body: Element<'a, Message>, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let header = row![
        icons::icon(panel.icon(), 18.0).color(pal.accent),
        text(panel.label()).size(UI + 3.0).font(bold(ui)).color(pal.heading).width(Length::Fill),
        icon_button("x", pal, Some(Message::ClosePanel)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    container(
        column![header, scrollable(container(body).padding(iced::Padding { right: 12.0, ..iced::Padding::ZERO }))
            .height(Length::Fill)
            .spacing(4)]
        .spacing(14),
    )
    .padding(iced::Padding { top: 14.0, right: 10.0, bottom: 16.0, left: 18.0 })
    .width(Length::Fill)
    .height(Length::Fill)
    .style(card(pal, 14.0))
    .into()
}
