//! What the bookmarks open: settings, stats, notes, Purfle docs and trash.

use super::style::{Pal, UI, badge, bold, flat, fmt_num, section_title};
use crate::app::{App, Message, Panel, ThemeChoice};
use crate::icons;
use iced::widget::{Column, Row, Space, button, column, container, pick_list, row, slider, svg, text, toggler};
use iced::{Alignment, Background, Border, Color, Element, Font, Length};
use luthier_core::Stats;

pub fn body<'a>(app: &'a App, panel: Panel, pal: Pal) -> Element<'a, Message> {
    match panel {
        Panel::Settings => settings(app, pal),
        Panel::Stats => stats(app, pal),
        Panel::Notes => notes(app, pal),
        Panel::Docs => docs(app, pal),
        Panel::Trash => trash(app, pal),
    }
}

// ---- settings --------------------------------------------------------------------

fn setting<'a>(label: &'a str, hint: Option<&'a str>, control: Element<'a, Message>, pal: Pal, ui: Font) -> Element<'a, Message> {
    let mut words = column![text(label).size(UI).font(ui).color(pal.text)].spacing(2).width(Length::Fill);
    if let Some(h) = hint {
        words = words.push(text(h).size(UI - 2.0).font(ui).color(pal.muted));
    }
    row![words, control].spacing(12).align_y(Alignment::Center).into()
}

fn value_slider<'a>(
    range: std::ops::RangeInclusive<f32>,
    value: f32,
    step: f32,
    on_change: fn(f32) -> Message,
    shown: String,
    pal: Pal,
    ui: Font,
) -> Element<'a, Message> {
    row![
        slider(range, value, on_change).step(step).width(130),
        text(shown).size(UI - 1.0).font(ui).color(pal.muted).width(46),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn switch<'a>(on: bool, f: fn(bool) -> Message) -> Element<'a, Message> {
    toggler(on).on_toggle(f).size(20).into()
}

fn settings<'a>(app: &'a App, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let e = &app.config.editor;
    let mut themes = vec![ThemeChoice("auto".into())];
    themes.extend(app.themes.iter().map(|t| ThemeChoice(t.name.clone())));
    let current = ThemeChoice(app.config.theme.clone());
    let theme = pick_list(themes, Some(current), Message::SetTheme).font(ui).text_size(UI).padding([6, 10]).width(190);

    let projects_dir = app.config.projects_dir();
    let shortcuts = [
        ("Ctrl+N / Ctrl+Shift+N", "New page / folder"),
        ("Ctrl+Shift+M", "New note"),
        ("F2 / Delete", "Rename / delete selected"),
        ("Ctrl+F / Ctrl+H", "Find / replace"),
        ("Ctrl+B", "Show or hide the sidebar"),
        ("Ctrl+= / Ctrl+- / Ctrl+0", "Text size"),
        ("Ctrl+,", "Settings"),
    ];
    let mut keys = Column::new().spacing(5);
    for (k, what) in shortcuts {
        keys = keys.push(
            row![
                text(k).size(UI - 1.0).font(bold(ui)).color(pal.text).width(170),
                text(what).size(UI - 1.0).font(ui).color(pal.muted),
            ]
            .spacing(8),
        );
    }

    column![
        section_title("APPEARANCE", pal, ui),
        setting("Theme", None, theme.into(), pal, ui),
        setting(
            "Text size",
            None,
            value_slider(12.0..=32.0, e.size, 1.0, Message::SetTextSize, format!("{:.0}px", e.size), pal, ui),
            pal,
            ui
        ),
        setting(
            "Line spacing",
            None,
            value_slider(1.2..=2.2, e.line_height, 0.05, Message::SetLineHeight, format!("{:.2}", e.line_height), pal, ui),
            pal,
            ui
        ),
        setting(
            "Page width",
            None,
            value_slider(480.0..=1100.0, e.column_width, 10.0, Message::SetColumnWidth, format!("{:.0}", e.column_width), pal, ui),
            pal,
            ui
        ),
        Space::new().height(6),
        section_title("WRITING", pal, ui),
        setting(
            "Smart quotes and dashes",
            Some("“Curly” quotes, -- → —, ... → …"),
            switch(e.smart_typography, Message::SetSmartTypography),
            pal,
            ui
        ),
        Space::new().height(6),
        section_title("NOTES", pal, ui),
        setting(
            "Move the page aside",
            Some("Slides the page left while a note is open"),
            switch(app.config.notes_push_page, Message::SetNotesPushPage),
            pal,
            ui
        ),
        setting(
            "Share notes between projects",
            Some("Every project shows the notes of all of them"),
            switch(app.config.share_notes, Message::SetShareNotes),
            pal,
            ui
        ),
        Space::new().height(6),
        section_title("PROJECTS", pal, ui),
        column![
            text("New projects are saved in").size(UI).font(ui).color(pal.text),
            row![
                text(super::style::pretty_path(&projects_dir)).size(UI - 1.0).font(ui).color(pal.muted).width(Length::Fill),
                flat(text("Change…").size(UI - 1.0).font(ui), pal, false).on_press(Message::PickProjectsDir),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(4),
        flat(
            row![icons::icon("folder-cog", 15.0).color(pal.muted), text("Open the settings folder (themes live there)").size(UI - 1.0).font(ui)]
                .spacing(8)
                .align_y(Alignment::Center),
            pal,
            false
        )
        .on_press(Message::OpenConfigFolder),
        Space::new().height(6),
        section_title("KEYBOARD", pal, ui),
        keys,
    ]
    .spacing(12)
    .into()
}

// ---- stats -----------------------------------------------------------------------------

fn tile<'a>(value: String, label: &'a str, pal: Pal, ui: Font) -> Element<'a, Message> {
    container(
        column![
            text(value).size(22).font(bold(ui)).color(pal.heading),
            text(label).size(UI - 2.0).font(ui).color(pal.muted),
        ]
        .spacing(2),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.hover())),
        border: Border::default().rounded(10.0),
        ..container::Style::default()
    })
    .into()
}

const WEEKS: usize = 22;

fn heatmap<'a>(stats: &Stats, pal: Pal, ui: Font) -> Element<'a, Message> {
    let today = luthier_core::stats::today();
    let offset = today.weekday().to_monday_zero_offset() as usize;
    let mut start = today;
    for _ in 0..(offset + 7 * (WEEKS - 1)) {
        start = start.yesterday().unwrap_or(start);
    }
    let mut days = Vec::with_capacity(WEEKS * 7);
    let mut d = start;
    for _ in 0..WEEKS * 7 {
        days.push(d);
        d = d.tomorrow().unwrap_or(d);
    }
    let max = days.iter().map(|d| stats.on(*d)).max().unwrap_or(0).max(1) as f32;

    let cell = move |words: Option<u32>| {
        let color = match words {
            None => Color::TRANSPARENT,
            Some(0) => Color { a: if pal.dark { 0.07 } else { 0.08 }, ..pal.text },
            Some(w) => {
                let level = (w as f32 / max).clamp(0.0, 1.0);
                Color { a: 0.3 + 0.7 * level, ..pal.accent }
            }
        };
        container(Space::new().width(12).height(12)).style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border::default().rounded(3.0),
            ..container::Style::default()
        })
    };

    let mut grid = Row::new().spacing(3);
    for week in days.chunks(7) {
        let mut col = Column::new().spacing(3);
        for day in week {
            let words = (*day <= today).then(|| stats.on(*day));
            col = col.push(cell(words));
        }
        grid = grid.push(col);
    }
    let legend = row![
        text("Less").size(UI - 3.0).font(ui).color(pal.muted),
        cell(Some(0)),
        cell(Some((max * 0.25) as u32 + 1)),
        cell(Some((max * 0.6) as u32 + 1)),
        cell(Some(max as u32)),
        text("More").size(UI - 3.0).font(ui).color(pal.muted),
        Space::new().width(Length::Fill),
        text("A day ends at 4am").size(UI - 3.0).font(ui).color(pal.muted),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    column![grid, legend].spacing(8).into()
}

fn pretty_date(key: &str) -> String {
    match key.parse::<jiff::civil::Date>() {
        Ok(d) => d.strftime("%-d %b %Y").to_string(),
        Err(_) => key.to_owned(),
    }
}

fn stats<'a>(app: &'a App, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let today = luthier_core::stats::today();
    match &app.project {
        Some(project) => {
            let total: usize = app.word_counts.values().sum();
            let s = &app.stats;
            let mut col = column![
                row![
                    tile(fmt_num(total), "words in this project", pal, ui),
                    tile(fmt_num(s.on(today) as usize), "written today", pal, ui),
                ]
                .spacing(8),
                row![
                    tile(fmt_num(app.session_words as usize), "this session", pal, ui),
                    tile(format!("{} d", s.streak()), "writing streak", pal, ui),
                ]
                .spacing(8),
                section_title("LAST FIVE MONTHS", pal, ui),
                heatmap(s, pal, ui),
            ]
            .spacing(10);
            if let Some((day, words)) = s.best_day() {
                col = col.push(
                    text(format!("Best day: {} words on {}", fmt_num(words as usize), pretty_date(&day)))
                        .size(UI - 1.0)
                        .font(ui)
                        .color(pal.muted),
                );
            }
            let mut pages: Vec<_> = project.files().into_iter().map(|n| (n, app.word_counts.get(&n.path).copied().unwrap_or(0))).collect();
            pages.sort_by(|a, b| b.1.cmp(&a.1));
            if !pages.is_empty() {
                col = col.push(Space::new().height(4)).push(section_title("LONGEST PAGES", pal, ui));
                for (node, words) in pages.into_iter().take(6) {
                    col = col.push(
                        row![
                            text(node.title().to_owned()).size(UI).font(ui).color(pal.text).width(Length::Fill),
                            text(fmt_num(words)).size(UI - 1.0).font(ui).color(pal.muted),
                        ]
                        .spacing(8),
                    );
                }
            }
            col.into()
        }
        None => {
            let Some(o) = &app.overview else { return Space::new().into() };
            let total: usize = o.projects.iter().map(|(_, w)| w).sum();
            let mut col = column![
                row![
                    tile(fmt_num(total), "words, all projects", pal, ui),
                    tile(fmt_num(o.stats.on(today) as usize), "written today", pal, ui),
                    tile(format!("{} d", o.stats.streak()), "streak", pal, ui),
                ]
                .spacing(8),
                section_title("LAST FIVE MONTHS", pal, ui),
                heatmap(&o.stats, pal, ui),
                Space::new().height(4),
                section_title("PROJECTS", pal, ui),
            ]
            .spacing(10);
            if o.projects.is_empty() {
                col = col.push(text("No projects yet.").size(UI).font(ui).color(pal.muted));
            }
            for (card, words) in &o.projects {
                col = col.push(
                    flat(
                        row![
                            badge(&card.icon, card.color, 26.0),
                            text(card.title.clone()).size(UI).font(ui).width(Length::Fill),
                            text(fmt_num(*words)).size(UI - 1.0).font(ui).color(pal.muted),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                        pal,
                        false,
                    )
                    .width(Length::Fill)
                    .on_press(Message::OpenRecent(card.path.clone())),
                );
            }
            col.into()
        }
    }
}

// ---- notes (main menu) -------------------------------------------------------------------

fn notes<'a>(app: &'a App, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let Some(o) = &app.overview else { return Space::new().into() };
    if o.notes.is_empty() {
        return text("No notes yet. Inside a project, the + bookmark at the top right makes one.")
            .size(UI)
            .font(ui)
            .color(pal.muted)
            .into();
    }
    let mut col = Column::new().spacing(6);
    for (card, notes) in &o.notes {
        col = col.push(
            row![badge(&card.icon, card.color, 22.0), text(card.title.clone()).size(UI).font(bold(ui)).color(pal.heading)]
                .spacing(8)
                .align_y(Alignment::Center),
        );
        let mut list = Column::new().spacing(1).padding(iced::Padding { left: 18.0, ..iced::Padding::ZERO });
        for note in notes {
            list = list.push(
                flat(
                    row![icons::icon(&note.icon, 15.0).color(note.color), text(note.title.clone()).size(UI).font(ui)]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    pal,
                    false,
                )
                .width(Length::Fill)
                .on_press(Message::OpenNote(note.key.clone())),
            );
        }
        col = col.push(list).push(Space::new().height(6));
    }
    col.into()
}

// ---- Purfle docs ---------------------------------------------------------------------------

fn docs<'a>(app: &'a App, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    column![
        svg(svg::Handle::from_memory(icons::PURFLE_SVG)).width(72).height(72),
        text("Purfle").size(26).font(app.fonts.editor).color(pal.heading),
        text("Luthier’s own format is on its way. Its documentation will live right here once it’s ready.")
            .size(UI)
            .font(ui)
            .color(pal.muted)
            .align_x(Alignment::Center),
    ]
    .spacing(12)
    .align_x(Alignment::Center)
    .width(Length::Fill)
    .padding([30, 10])
    .into()
}

// ---- trash ------------------------------------------------------------------------------------

fn trash<'a>(app: &'a App, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    if app.trash_items.is_empty() {
        return column![
            icons::icon("trash-2", 28.0).color(pal.muted),
            text("The trash is empty.").size(UI).font(ui).color(pal.muted),
        ]
        .spacing(10)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .padding([30, 0])
        .into();
    }
    let mut col = column![
        text("Deleted pages, folders and notes wait here until you delete them for good.")
            .size(UI - 1.0)
            .font(ui)
            .color(pal.muted),
    ]
    .spacing(6);
    for entry in &app.trash_items {
        let icon = if entry.is_note {
            "sticky-note"
        } else if entry.is_folder {
            "folder"
        } else {
            "file-text"
        };
        let from = if entry.is_note {
            "Notes".to_owned()
        } else {
            match luthier_core::split(&entry.path).0 {
                "" => "Top level".to_owned(),
                p => p.to_owned(),
            }
        };
        let confirming = app.purge_confirm.as_deref() == Some(entry.id.as_str());
        let purge: Element<'a, Message> = if confirming {
            button(text("Delete forever").size(UI - 1.0).font(bold(ui)).color(Color::WHITE))
                .padding([5, 10])
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(pal.danger)),
                    border: Border::default().rounded(7.0),
                    ..button::Style::default()
                })
                .on_press(Message::Purge(entry.id.clone()))
                .into()
        } else {
            super::style::tip(
                super::style::icon_button("x", pal, Some(Message::ConfirmPurge(Some(entry.id.clone())))),
                "Delete forever",
                pal,
                ui,
                iced::widget::tooltip::Position::Left,
            )
        };
        col = col.push(
            container(
                row![
                    icons::icon(icon, 16.0).color(pal.muted),
                    column![
                        text(entry.name().to_owned()).size(UI).font(bold(ui)).color(pal.text),
                        text(format!("{from} · {}", entry.deleted)).size(UI - 2.0).font(ui).color(pal.muted),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    flat(
                        row![icons::icon("rotate-ccw", 14.0).color(pal.accent), text("Restore").size(UI - 1.0).font(ui)]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        pal,
                        false
                    )
                    .on_press(Message::Restore(entry.id.clone())),
                    purge,
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([6, 8])
            .style(move |_| container::Style {
                background: Some(Background::Color(pal.hover())),
                border: Border::default().rounded(9.0),
                ..container::Style::default()
            }),
        );
    }
    col.into()
}
