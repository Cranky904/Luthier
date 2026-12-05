//! Everything the user sees, as a stack of layers:
//!
//! 1. the page (or the main menu's margin), then the tabs, then the UI the
//!    tabs tuck under (menu card, or project bar + sidebar)
//! 2. note windows
//! 3. the open tab's panel (with a click-catcher behind it)
//! 4. dialogs, context menus, the drag ghost and toasts

pub mod bookmarks;
pub mod dialogs;
pub mod menu;
pub mod notes;
pub mod overlays;
pub mod panels;
pub mod style;
pub mod workspace;

use crate::app::{App, Message};
use crate::widgets::Tracker;
use iced::widget::{Space, mouse_area, opaque, stack};
use iced::{Element, Length};
use style::Pal;

pub fn view(app: &App) -> Element<'_, Message> {
    let pal = Pal::of(app.theme());
    let mut layers: Vec<Element<'_, Message>> = Vec::new();

    match &app.project {
        None => {
            let p = crate::anim::ease(app.anims.get("panel", app.now));
            let geo = menu::Geo::new(app.window, if app.panel.is_some() { p } else { 0.0 });
            // Margin, tabs, the panel, then the card on top: the panel
            // slides out from behind the card and covers the other tabs.
            layers.push(menu::background(app, pal));
            layers.push(menu::tabs(app, pal, &geo));
            layers.push(menu::panel_layer(app, pal, &geo));
            layers.push(menu::base(app, pal, &geo));
            if !app.windows.is_empty() || !app.leaving.is_empty() {
                layers.push(notes::windows(app, pal));
            }
        }
        Some(_) => {
            // The page sits at the bottom, tabs above it, and the project
            // bar and sidebar above the tabs so the tabs peek out from
            // under their edges.
            layers.push(workspace::page_layer(app, pal));
            layers.push(workspace::tabs(app, pal));
            layers.push(workspace::chrome(app, pal));
            if let Some(zone) = notes::dock_zone(app, pal) {
                layers.push(zone);
            }
            if !app.windows.is_empty() || !app.leaving.is_empty() {
                layers.push(notes::windows(app, pal));
            }
            if app.panel_open {
                layers.push(catcher());
            }
            if app.config.show_sidebar {
                layers.push(workspace::panel_layer(app, pal));
            }
        }
    }

    if let Some(dialog) = &app.dialog {
        layers.push(dialogs::view(app, dialog, pal));
    }
    if let Some(menu) = &app.menu {
        layers.push(overlays::context_menu(app, menu, pal));
    }
    if let Some(ghost) = overlays::drag_ghost(app, pal) {
        layers.push(ghost);
    }
    if let Some(toast) = &app.toast {
        layers.push(overlays::toast(app, toast, pal));
    }

    Tracker::new(stack(layers).width(Length::Fill).height(Length::Fill), app.cursor.clone()).into()
}

/// Covers everything below an open panel; a click on it closes the panel.
fn catcher<'a>() -> Element<'a, Message> {
    opaque(mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::ClosePanel))
}
