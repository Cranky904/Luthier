//! Modal dialogs: new project, name/icon/colour, import notes, adopt folder.

use super::style::{Pal, UI, badge, big_button, bold, card, flat, input_style, section_title};
use crate::app::{App, DIALOG_NAME_INPUT, DIALOG_SEARCH_INPUT, DecorTarget, Dialog, Message, Picker, ProjectChoice};
use crate::icons::{self, darker, mix};
use iced::widget::{Column, Row, Space, button, column, container, mouse_area, opaque, pick_list, row, scrollable, svg, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding};

const ICON_COLUMNS: usize = 10;

pub fn view<'a>(app: &'a App, dialog: &'a Dialog, pal: Pal) -> Element<'a, Message> {
    let p = crate::anim::ease(app.anims.get_or("dialog", app.now, true));
    let (body, width): (Element<'a, Message>, f32) = match dialog {
        Dialog::NewProject(form) => (new_project(app, form, pal), 540.0),
        Dialog::Decor(form) => (decor(app, form, pal), 520.0),
        Dialog::ImportNotes { from } => (import_notes(app, from.as_deref(), pal), 460.0),
        Dialog::Adopt(path) => (adopt(app, path, pal), 460.0),
    };
    let max_h = (app.window.height - 48.0).max(240.0);
    let card = container(scrollable(container(body).padding(Padding { right: 10.0, ..Padding::ZERO })).spacing(2))
        .padding(Padding { top: 22.0, right: 14.0, bottom: 20.0, left: 24.0 })
        .width(width.min(app.window.width - 24.0))
        .max_height(max_h)
        .style(card(pal, 16.0));

    let backdrop = opaque(
        mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.32 * p))),
                ..container::Style::default()
            }),
        )
        .on_press(Message::DialogCancel),
    );
    iced::widget::stack![
        backdrop,
        container(opaque(card))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .padding(Padding { top: (1.0 - p) * 28.0, ..Padding::ZERO }),
    ]
    .into()
}

fn heading<'a>(title: &'a str, pal: Pal, ui: Font) -> Element<'a, Message> {
    text(title).size(UI + 6.0).font(bold(ui)).color(pal.heading).into()
}

fn buttons<'a>(submit: &'a str, icon: &str, enabled: bool, pal: Pal, ui: Font) -> Element<'a, Message> {
    let mut go = big_button(submit, icon, true, pal, ui);
    if enabled {
        go = go.on_press(Message::DialogSubmit);
    }
    row![
        Space::new().width(Length::Fill),
        flat(text("Cancel").size(UI + 1.0).font(ui), pal, false).padding([10, 16]).on_press(Message::DialogCancel),
        go,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn error<'a>(e: &Option<String>, pal: Pal, ui: Font) -> Element<'a, Message> {
    match e {
        Some(e) => row![icons::icon("circle-alert", 15.0).color(pal.danger), text(e.clone()).size(UI).font(ui).color(pal.danger)]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        None => Space::new().into(),
    }
}

fn name_input<'a>(placeholder: &'a str, value: &str, pal: Pal, ui: Font) -> Element<'a, Message> {
    text_input(placeholder, value)
        .id(DIALOG_NAME_INPUT)
        .on_input(Message::DialogName)
        .on_submit(Message::DialogSubmit)
        .size(UI + 2.0)
        .font(ui)
        .padding([9, 12])
        .style(input_style(pal))
        .into()
}

// ---- new project ---------------------------------------------------------------

fn kind_choice<'a>(label: &'a str, note: &'a str, logo: Element<'a, Message>, chosen: bool, enabled: bool, pal: Pal, ui: Font) -> Element<'a, Message> {
    let text_color = if enabled { pal.text } else { Color { a: 0.45, ..pal.muted } };
    let content = row![
        container(logo).center_x(26).center_y(26),
        column![
            text(label).size(UI + 1.0).font(bold(ui)).color(text_color),
            text(note).size(UI - 2.0).font(ui).color(if enabled { pal.muted } else { Color { a: 0.45, ..pal.muted } }),
        ]
        .spacing(1),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let b = button(content).width(Length::Fill).padding([10, 12]).style(move |_, status| button::Style {
        background: Some(Background::Color(if chosen {
            pal.selection
        } else if matches!(status, button::Status::Hovered) {
            pal.hover()
        } else {
            Color::TRANSPARENT
        })),
        border: Border { color: if chosen { pal.accent } else { pal.border }, width: 1.0, radius: 10.0.into() },
        text_color,
        ..button::Style::default()
    });
    if enabled { b.on_press(Message::DialogPurfle(label == "Purfle")).into() } else { b.into() }
}

fn new_project<'a>(app: &'a App, form: &'a crate::app::NewProjectForm, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let md_logo = svg(svg::Handle::from_memory(icons::MARKDOWN_SVG))
        .width(24)
        .height(24)
        .style(move |_, _| svg::Style { color: Some(pal.text) });
    let purf_logo = svg(svg::Handle::from_memory(icons::PURFLE_SVG))
        .width(20)
        .height(20)
        .style(move |_, _| svg::Style { color: Some(Color { a: 0.45, ..pal.muted }) });
    let kinds = row![
        kind_choice("Markdown", "The first page is .md", md_logo.into(), !form.purfle, true, pal, ui),
        kind_choice("Purfle", "Coming soon", purf_logo.into(), form.purfle, false, pal, ui),
    ]
    .spacing(10);

    let name_shown = if form.name.trim().is_empty() { "…".to_owned() } else { form.name.trim().to_owned() };
    let parent = form.location.clone().unwrap_or_else(|| app.config.projects_dir());
    let mut location = row![
        icons::icon("folder", 15.0).color(pal.muted),
        text(super::style::pretty_path(&parent.join(&name_shown))).size(UI - 1.0).font(ui).color(pal.muted).width(Length::Fill),
        flat(text("Change…").size(UI - 1.0).font(ui), pal, false).on_press(Message::DialogPickLocation),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if form.location.is_some() {
        location = location.push(flat(text("Default").size(UI - 1.0).font(ui), pal, false).on_press(Message::DialogResetLocation));
    }

    let mut choices = vec![ProjectChoice { path: None, title: "Don’t copy any notes".into() }];
    choices.extend(app.recent.iter().filter(|c| c.exists).map(|c| ProjectChoice { path: Some(c.path.clone()), title: c.title.clone() }));
    let selected = choices.iter().find(|c| c.path == form.copy_notes).cloned();
    let copy = pick_list(choices, selected, Message::DialogCopyNotes).font(ui).text_size(UI).padding([7, 10]).width(Length::Fill);

    column![
        heading("New project", pal, ui),
        Space::new().height(6),
        section_title("First page", pal, ui),
        kinds,
        section_title("Name", pal, ui),
        name_input("My novel", &form.name, pal, ui),
        picker(app, &form.picker, pal),
        section_title("Copy notes from", pal, ui),
        copy,
        section_title("Saved in", pal, ui),
        location,
        error(&form.error, pal, ui),
        buttons("Create", "plus", true, pal, ui),
    ]
    .spacing(10)
    .into()
}

// ---- icon + colour picker ------------------------------------------------------

pub fn picker<'a>(app: &'a App, picker: &'a Picker, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let color = icons::color_or(&picker.color, &picker.icon);
    let results = icons::search(&picker.query, 300);

    let search = text_input("Search icons (e.g. dragon, ship, heart)", &picker.query)
        .id(DIALOG_SEARCH_INPUT)
        .on_input(Message::DialogQuery)
        .on_submit(Message::DialogSubmit)
        .size(UI)
        .font(ui)
        .padding([7, 10])
        .style(input_style(pal));
    let preview = row![
        badge(&picker.icon, color, 46.0),
        column![
            text(picker.icon.replace('-', " ")).size(UI).font(bold(ui)).color(pal.text),
            text(if picker.query.trim().is_empty() {
                "A few to start with; search for more".to_owned()
            } else {
                match results.len() {
                    0 => "No icons match".to_owned(),
                    n if n >= 300 => "300+ matches".to_owned(),
                    n => format!("{n} matches"),
                }
            })
            .size(UI - 2.0)
            .font(ui)
            .color(pal.muted),
        ]
        .spacing(2),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut grid = Column::new().spacing(4);
    for chunk in results.chunks(ICON_COLUMNS) {
        let mut line = Row::new().spacing(4);
        for info in chunk {
            let chosen = info.name == picker.icon;
            let tile = button(container(icons::icon(info.name, 18.0).color(if chosen { color } else { pal.text })).center(34))
                .padding(0)
                .style(move |_, status| button::Style {
                    background: if chosen {
                        Some(Background::Color(darker(color)))
                    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        Some(Background::Color(pal.hover()))
                    } else {
                        None
                    },
                    border: Border {
                        color: if chosen { color } else { Color::TRANSPARENT },
                        width: if chosen { 1.0 } else { 0.0 },
                        radius: 8.0.into(),
                    },
                    ..button::Style::default()
                })
                .on_press(Message::DialogIcon(info.name));
            line = line.push(tile);
        }
        grid = grid.push(line);
    }

    let mut swatches = Column::new().spacing(6);
    for chunk in icons::PALETTE.chunks(15) {
        let mut line = Row::new().spacing(6);
        for (name, hex) in chunk {
            let c = icons::parse_hex(hex).expect("palette");
            let chosen = picker.color.eq_ignore_ascii_case(hex);
            let swatch = button(Space::new().width(20).height(20))
                .padding(0)
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(c)),
                    border: Border {
                        color: if chosen {
                            pal.heading
                        } else if matches!(status, button::Status::Hovered) {
                            mix(c, Color::WHITE, 0.5)
                        } else {
                            Color::TRANSPARENT
                        },
                        width: 2.0,
                        radius: 11.0.into(),
                    },
                    ..button::Style::default()
                })
                .on_press(Message::DialogColor(hex));
            line = line.push(super::style::tip(swatch, name, pal, ui, iced::widget::tooltip::Position::Top));
        }
        swatches = swatches.push(line);
    }

    column![
        section_title("Icon", pal, ui),
        preview,
        search,
        container(scrollable(grid).height(Length::Fixed(160.0)).spacing(4)).padding(Padding { top: 2.0, ..Padding::ZERO }),
        section_title("Colour", pal, ui),
        swatches,
    ]
    .spacing(10)
    .into()
}

// ---- name / icon / colour ------------------------------------------------------------

fn decor<'a>(app: &'a App, form: &'a crate::app::DecorForm, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let mut col = column![heading(form.target.title(), pal, ui), Space::new().height(4)].spacing(10);
    if let Some(name) = &form.name {
        let placeholder = match form.target {
            DecorTarget::Project => "Project name",
            _ => "Note name (e.g. Mira, The Glass Orchard, Timeline)",
        };
        col = col.push(section_title("Name", pal, ui)).push(name_input(placeholder, name, pal, ui));
    }
    let submit = match form.target {
        DecorTarget::NewNote => ("Create note", "plus"),
        _ => ("Save", "check"),
    };
    col.push(picker(app, &form.picker, pal))
        .push(error(&form.error, pal, ui))
        .push(buttons(submit.0, submit.1, true, pal, ui))
        .into()
}

// ---- import notes -----------------------------------------------------------------

fn import_notes<'a>(app: &'a App, from: Option<&std::path::Path>, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let here = app.project.as_ref().map(|p| p.root().to_path_buf());
    let mut list = Column::new().spacing(2);
    let mut any = false;
    for card in app.recent.iter().filter(|c| c.exists && Some(&c.path) != here.as_ref()) {
        any = true;
        let chosen = from == Some(card.path.as_path());
        list = list.push(
            flat(
                row![
                    badge(&card.icon, card.color, 28.0),
                    text(card.title.clone()).size(UI + 1.0).font(ui).width(Length::Fill),
                    if chosen { Element::from(icons::icon("check", 16.0).color(pal.accent)) } else { Space::new().into() },
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                pal,
                chosen,
            )
            .width(Length::Fill)
            .padding([6, 10])
            .on_press(Message::DialogImportFrom(card.path.clone())),
        );
    }
    if !any {
        list = list.push(text("There are no other projects to import from yet.").size(UI).font(ui).color(pal.muted));
    }
    column![
        heading("Import notes", pal, ui),
        text("Copies every note of the project you pick into this one. The originals stay where they are.")
            .size(UI)
            .font(ui)
            .color(pal.muted),
        list,
        buttons("Import", "import", from.is_some(), pal, ui),
    ]
    .spacing(12)
    .into()
}

// ---- adopt a folder -----------------------------------------------------------------

fn adopt<'a>(app: &'a App, path: &'a std::path::Path, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    column![
        heading("Make it a project?", pal, ui),
        text(format!(
            "“{name}” isn’t a Luthier project yet. Everything in it stays exactly where it is; \
             Luthier only adds a luthier.toml file and a hidden .luthier folder for notes and history."
        ))
        .size(UI)
        .font(ui)
        .color(pal.text),
        buttons("Make it a project", "check", true, pal, ui),
    ]
    .spacing(14)
    .into()
}
