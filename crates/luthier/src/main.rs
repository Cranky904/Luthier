//! Luthier: a writing application for novels in Markdown and Purfle.

mod anim;
mod app;
mod config;
mod files;
mod icons;
mod notes;
mod theme;
mod ui;
mod widgets;

use app::App;
use iced::{Color, Font, Size, window};

macro_rules! font {
    ($file:literal) => {
        include_bytes!(concat!("../../../assets/fonts/", $file)).as_slice()
    };
}

fn main() -> iced::Result {
    iced::application(App::boot, App::update, ui::view)
        .title(App::title)
        .subscription(App::subscription)
        .theme(|app: &App| app.theme().iced())
        // Transparent window background: the editor paints the page column
        // solid and the margins with the theme's margin opacity.
        .style(|app: &App, _| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: app.theme().text.0,
        })
        .font(font!("Literata-Regular.ttf"))
        .font(font!("Literata-Bold.ttf"))
        .font(font!("Literata-Italic.ttf"))
        .font(font!("Literata-BoldItalic.ttf"))
        .font(font!("AtkinsonHyperlegible-Regular.ttf"))
        .font(font!("AtkinsonHyperlegible-Bold.ttf"))
        .font(font!("AtkinsonHyperlegible-Italic.ttf"))
        .font(font!("AtkinsonHyperlegible-BoldItalic.ttf"))
        .font(icons::FONT_BYTES)
        .default_font(Font::with_name("Atkinson Hyperlegible"))
        .window(window::Settings {
            size: Size::new(1280.0, 820.0),
            min_size: Some(Size::new(520.0, 360.0)),
            transparent: true,
            platform_specific: window::settings::PlatformSpecific {
                application_id: "luthier".into(),
                ..Default::default()
            },
            ..window::Settings::default()
        })
        .exit_on_close_request(false)
        .run()
}

#[cfg(test)]
mod tests;
