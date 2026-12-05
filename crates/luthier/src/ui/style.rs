//! Colours and small building blocks shared by every view.

use crate::app::Message;
use crate::icons::{self, darker, mix};
use crate::theme::Theme;
use iced::widget::{button, container, row, svg, text, text_input, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Shadow, Vector, font};

pub const UI: f32 = 14.0;

/// Colours pulled out of the theme so style closures can own them.
#[derive(Debug, Clone, Copy)]
pub struct Pal {
    pub text: Color,
    pub heading: Color,
    pub muted: Color,
    pub markup: Color,
    pub accent: Color,
    pub sidebar: Color,
    pub page: Color,
    pub border: Color,
    pub danger: Color,
    pub selection: Color,
    pub margin: Color,
    pub dark: bool,
}

impl Pal {
    pub fn of(t: &Theme) -> Self {
        Self {
            text: t.text.0,
            heading: t.heading.0,
            muted: t.muted.0,
            markup: t.markup.0,
            accent: t.accent.0,
            sidebar: t.sidebar.0,
            page: t.page.0,
            border: t.border.0,
            danger: t.danger.0,
            selection: t.selection.0,
            margin: t.margin_color(),
            dark: t.dark,
        }
    }

    pub fn hover(&self) -> Color {
        Color { a: if self.dark { 0.07 } else { 0.06 }, ..self.text }
    }

    /// The light half of the inverted button pair.
    pub fn light(&self) -> Color {
        if self.dark { self.heading } else { mix(self.accent, Color::WHITE, 0.88) }
    }

    /// Text drawn on top of the accent colour.
    pub fn on_accent(&self) -> Color {
        if self.dark { self.heading } else { Color::WHITE }
    }

    pub fn shadow(&self) -> Shadow {
        Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if self.dark { 0.45 } else { 0.18 }),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 28.0,
        }
    }
}

pub fn bold(f: Font) -> Font {
    Font { weight: font::Weight::Bold, ..f }
}

pub fn fmt_num(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Rough width of `s` in the interface font, for animating to fit a label.
pub fn label_width(s: &str, size: f32) -> f32 {
    s.chars().map(|c| if c.is_uppercase() { 0.62 } else { 0.52 }).sum::<f32>() * size + 4.0
}

/// A borderless button that only shows a background when hovered/active.
pub fn flat<'a>(content: impl Into<Element<'a, Message>>, pal: Pal, active: bool) -> button::Button<'a, Message> {
    button(content).padding([5, 9]).style(move |_, status| {
        let background = match status {
            _ if active => Some(Background::Color(pal.selection)),
            button::Status::Hovered | button::Status::Pressed => Some(Background::Color(pal.hover())),
            _ => None,
        };
        button::Style {
            background,
            text_color: match status {
                button::Status::Disabled => Color { a: 0.45, ..pal.muted },
                _ => pal.text,
            },
            border: Border::default().rounded(7.0),
            ..button::Style::default()
        }
    })
}

/// A square icon-only button.
pub fn icon_button<'a>(name: &str, pal: Pal, message: Option<Message>) -> button::Button<'a, Message> {
    let b = button(
        container(icons::icon(name, 16.0).color(pal.muted)).center(Length::Fill),
    )
    .width(30)
    .height(30)
    .padding(0)
    .style(move |_, status| button::Style {
        background: match status {
            button::Status::Hovered | button::Status::Pressed => Some(Background::Color(pal.hover())),
            _ => None,
        },
        text_color: pal.text,
        border: Border::default().rounded(7.0),
        ..button::Style::default()
    });
    match message {
        Some(m) => b.on_press(m),
        None => b,
    }
}

/// Wraps `content` in a tooltip with the house style.
pub fn tip<'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    pal: Pal,
    ui: Font,
    position: tooltip::Position,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(label).size(UI - 1.0).font(ui).color(pal.text)).padding([4, 8]).style(move |_| {
            container::Style {
                background: Some(Background::Color(pal.sidebar)),
                border: Border { color: pal.border, width: 1.0, radius: 6.0.into() },
                shadow: pal.shadow(),
                ..container::Style::default()
            }
        }),
        position,
    )
    .gap(6)
    .into()
}

/// One of the inverted pair of big buttons. `filled` is the accent one; the
/// other uses the opposite colours. Hovering draws an outline inside the
/// button in the other button's colour.
pub fn big_button<'a>(label: &'a str, icon: &str, filled: bool, pal: Pal, ui: Font) -> button::Button<'a, Message> {
    let (bg, fg) = if filled { (pal.accent, pal.on_accent()) } else { (pal.light(), pal.accent) };
    let outline = if filled { pal.light() } else { pal.accent };
    button(
        row![icons::icon(icon, 16.0).color(fg), text(label).size(UI + 1.0).font(bold(ui)).color(fg)]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([10, 20])
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border { color: outline, width: if hovered { 2.0 } else { 0.0 }, radius: 10.0.into() },
            ..button::Style::default()
        }
    })
}

pub fn input_style(pal: Pal) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, status| text_input::Style {
        background: Background::Color(if pal.dark { pal.sidebar } else { pal.page }),
        border: Border {
            color: match status {
                text_input::Status::Focused { .. } => pal.accent,
                _ => pal.border,
            },
            width: 1.0,
            radius: 7.0.into(),
        },
        icon: pal.muted,
        placeholder: pal.muted,
        value: pal.text,
        selection: pal.selection,
    }
}

/// A floating card (panels, dialogs, menus, note windows).
pub fn card(pal: Pal, radius: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(pal.page)),
        border: Border { color: pal.border, width: 1.0, radius: radius.into() },
        shadow: pal.shadow(),
        text_color: Some(pal.text),
        ..container::Style::default()
    }
}

/// An icon in its colour on a darker shade of it, in a rounded square.
pub fn badge<'a>(name: &str, color: Color, size: f32) -> Element<'a, Message> {
    container(icons::icon(name, (size * 0.58).round()).color(color))
        .center(size)
        .style(move |_| container::Style {
            background: Some(Background::Color(darker(color))),
            border: Border::default().rounded(size * 0.28),
            ..container::Style::default()
        })
        .into()
}

/// The icon for a file in the tree: Markdown or Purfle.
pub fn file_icon<'a>(name: &str, pal: Pal) -> Element<'a, Message> {
    match luthier_core::FileKind::from_name(name) {
        Some(luthier_core::FileKind::Purfle) => svg(svg::Handle::from_memory(icons::PURFLE_SVG)).width(15).height(15).into(),
        Some(luthier_core::FileKind::Markdown) => svg(svg::Handle::from_memory(icons::MARKDOWN_SVG))
            .width(16)
            .height(16)
            .style(move |_, _| svg::Style { color: Some(pal.muted) })
            .into(),
        _ => icons::icon("file-text", 15.0).color(pal.muted).into(),
    }
}

pub fn section_title<'a>(label: &'a str, pal: Pal, ui: Font) -> Element<'a, Message> {
    text(label).size(UI - 2.0).font(bold(ui)).color(pal.muted).into()
}

/// A path for display, with the home folder shown as `~`.
pub fn pretty_path(path: &std::path::Path) -> String {
    if let Some(home) = directories::UserDirs::new().map(|d| d.home_dir().to_path_buf())
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return format!("~/{}", rest.display());
    }
    path.display().to_string()
}
