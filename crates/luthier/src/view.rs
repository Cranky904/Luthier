//! Everything the user sees.

use crate::app::{App, FIND_INPUT, Message, REPLACE_INPUT, RENAME_INPUT};
use crate::theme::Theme;
use iced::widget::{
    Column, Space, button, column, container, row, scrollable, space, svg, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, font};
use luthier_core::{Node, NodeKind};

const ICON: &[u8] = include_bytes!("../../../assets/icon.svg");
const ICON_SYMBOLIC: &[u8] = include_bytes!("../../../assets/icon-symbolic.svg");
const UI_SIZE: f32 = 14.0;
const SIDEBAR_WIDTH: f32 = 264.0;

/// Colours pulled out of the theme so style closures can own them.
#[derive(Debug, Clone, Copy)]
struct Pal {
    text: Color,
    muted: Color,
    accent: Color,
    sidebar: Color,
    page: Color,
    border: Color,
    danger: Color,
    success: Color,
    selection: Color,
    margin: Color,
}

impl Pal {
    fn of(t: &Theme) -> Self {
        Self {
            text: t.text.0,
            muted: t.muted.0,
            accent: t.accent.0,
            sidebar: t.sidebar.0,
            page: t.page.0,
            border: t.border.0,
            danger: t.danger.0,
            success: t.success.0,
            selection: t.selection.0,
            margin: t.margin_color(),
        }
    }

    fn hover(&self) -> Color {
        Color { a: 0.10, ..self.text }
    }
}

fn bold(font: Font) -> Font {
    Font { weight: font::Weight::Bold, ..font }
}

/// A borderless button that only shows a background when hovered/active.
fn flat<'a>(content: impl Into<Element<'a, Message>>, pal: Pal, active: bool) -> button::Button<'a, Message> {
    button(content)
        .padding([4, 8])
        .style(move |_, status| {
            let background = match status {
                _ if active => Some(Background::Color(pal.selection)),
                button::Status::Hovered | button::Status::Pressed => Some(Background::Color(pal.hover())),
                _ => None,
            };
            button::Style {
                background,
                text_color: match status {
                    button::Status::Disabled => pal.muted,
                    _ => pal.text,
                },
                border: Border::default().rounded(6.0),
                ..button::Style::default()
            }
        })
}

/// A filled accent button.
fn primary<'a>(label: &'a str, pal: Pal, font: Font) -> button::Button<'a, Message> {
    button(text(label).font(bold(font)).size(UI_SIZE + 1.0))
        .padding([8, 18])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => Color { a: 0.85, ..pal.accent },
                _ => pal.accent,
            })),
            text_color: Color::WHITE,
            border: Border::default().rounded(8.0),
            ..button::Style::default()
        })
}

fn input_style(pal: Pal) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, status| text_input::Style {
        background: Background::Color(pal.page),
        border: Border {
            color: match status {
                text_input::Status::Focused { .. } => pal.accent,
                _ => pal.border,
            },
            width: 1.0,
            radius: 6.0.into(),
        },
        icon: pal.muted,
        placeholder: pal.muted,
        value: pal.text,
        selection: pal.selection,
    }
}

fn fmt_num(n: usize) -> String {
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

pub fn view(app: &App) -> Element<'_, Message> {
    let theme = app.theme();
    let pal = Pal::of(theme);

    let body: Element<'_, Message> = match &app.project {
        None => welcome(app, pal),
        Some(_) => {
            let mut main = Column::new();
            if app.find.is_some() {
                main = main.push(find_bar(app, pal));
            }
            main = main.push(editor_area(app, pal)).push(status_bar(app, pal));
            if app.config.show_sidebar {
                row![sidebar(app, pal), main].into()
            } else {
                main.into()
            }
        }
    };

    let mut layout = Column::new();
    if let Some(notice) = &app.notice {
        layout = layout.push(notice_bar(app, notice, pal));
    }
    if let Some(path) = &app.adopt {
        layout = layout.push(adopt_bar(app, path, pal));
    }
    layout.push(body).into()
}

fn notice_bar<'a>(app: &'a App, notice: &'a crate::app::Notice, pal: Pal) -> Element<'a, Message> {
    let color = if notice.error { pal.danger } else { pal.success };
    container(
        row![
            text(&notice.text).size(UI_SIZE).font(app.fonts.ui).color(pal.text).width(Length::Fill),
            flat(text("Dismiss").size(UI_SIZE).font(app.fonts.ui), pal, false).on_press(Message::DismissNotice),
        ]
        .align_y(Alignment::Center)
        .spacing(12),
    )
    .padding([6, 14])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.sidebar)),
        border: Border { color, width: 0.0, radius: 0.0.into() },
        text_color: Some(pal.text),
        ..container::Style::default()
    })
    .into()
}

fn adopt_bar<'a>(app: &'a App, path: &'a std::path::Path, pal: Pal) -> Element<'a, Message> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    container(
        row![
            text(format!(
                "“{name}” isn’t a Luthier project yet. Make it one? Existing files stay where they are; \
                 manuscript/, notes/, characters/ and places/ folders and a luthier.toml are added."
            ))
            .size(UI_SIZE)
            .font(app.fonts.ui)
            .width(Length::Fill),
            flat(text("Cancel").size(UI_SIZE).font(app.fonts.ui), pal, false).on_press(Message::AdoptCancel),
            primary("Make it a project", pal, app.fonts.ui).on_press(Message::AdoptConfirm),
        ]
        .align_y(Alignment::Center)
        .spacing(12),
    )
    .padding([8, 14])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.sidebar)),
        text_color: Some(pal.text),
        ..container::Style::default()
    })
    .into()
}

// ---- welcome ---------------------------------------------------------------

fn welcome(app: &App, pal: Pal) -> Element<'_, Message> {
    let ui = app.fonts.ui;
    let mut recent = Column::new().spacing(2).width(Length::Fixed(420.0));
    if !app.config.recent_projects.is_empty() {
        recent = recent.push(text("Recent").size(UI_SIZE - 1.0).font(bold(ui)).color(pal.muted));
        for path in &app.config.recent_projects {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            recent = recent.push(
                flat(
                    column![
                        text(name).size(UI_SIZE + 1.0).font(ui),
                        text(path.display().to_string()).size(UI_SIZE - 2.0).font(ui).color(pal.muted),
                    ]
                    .spacing(2),
                    pal,
                    false,
                )
                .width(Length::Fill)
                .padding([6, 10])
                .on_press(Message::OpenRecent(path.clone())),
            );
        }
    }

    let card = column![
        svg(svg::Handle::from_memory(ICON)).width(112).height(112),
        text("Luthier").size(40).font(app.fonts.editor).color(pal.text),
        text("A quiet place to write.").size(UI_SIZE + 2.0).font(ui).color(pal.muted),
        Space::new().height(16),
        row![
            primary("New project…", pal, ui).on_press(Message::NewProject),
            flat(text("Open project…").size(UI_SIZE + 1.0).font(ui), pal, false)
                .padding([8, 18])
                .on_press(Message::OpenProject),
        ]
        .spacing(12),
        Space::new().height(24),
        recent,
    ]
    .spacing(8)
    .align_x(Alignment::Center);

    container(container(card).padding(48).style(move |_| container::Style {
        background: Some(Background::Color(pal.page)),
        border: Border::default().rounded(16.0),
        text_color: Some(pal.text),
        ..container::Style::default()
    }))
    .center(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.margin)),
        ..container::Style::default()
    })
    .into()
}

// ---- sidebar ---------------------------------------------------------------

fn sidebar(app: &App, pal: Pal) -> Element<'_, Message> {
    let project = app.project.as_ref().expect("sidebar needs a project");
    let ui = app.fonts.ui;

    let header = row![
        svg(svg::Handle::from_memory(ICON_SYMBOLIC))
            .width(20)
            .height(20)
            .style(move |_, _| svg::Style { color: Some(pal.accent) }),
        text(project.title()).size(UI_SIZE + 2.0).font(bold(ui)).width(Length::Fill),
        flat(text("✕").size(UI_SIZE - 2.0).font(ui).color(pal.muted), pal, false)
            .on_press(Message::CloseProject)
            .padding([2, 6]),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut tree = Column::new().spacing(1);
    for node in project.tree() {
        tree = push_node(app, tree, node, 0, pal);
    }

    let has_selection = app.selected.is_some();
    let tool = |label: &'static str, msg: Message, enabled: bool| {
        let b = flat(text(label).size(UI_SIZE - 1.0).font(ui), pal, false).padding([4, 7]);
        if enabled { b.on_press(msg) } else { b }
    };
    let toolbar: Element<'_, Message> = if let Some(path) = &app.confirm_trash {
        let name = luthier_core::split(path).1.to_owned();
        column![
            text(format!("Move “{name}” to the trash?")).size(UI_SIZE - 1.0).font(ui),
            row![
                flat(text("Cancel").size(UI_SIZE - 1.0).font(ui), pal, false).on_press(Message::Shortcut(crate::app::Shortcut::Escape)),
                button(text("Trash").size(UI_SIZE - 1.0).font(bold(ui)))
                    .padding([4, 10])
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(pal.danger)),
                        text_color: Color::WHITE,
                        border: Border::default().rounded(6.0),
                        ..button::Style::default()
                    })
                    .on_press(Message::TrashConfirm),
            ]
            .spacing(8),
        ]
        .spacing(6)
        .into()
    } else {
        row![
            tool("+ Page", Message::NewFile, true),
            tool("+ Folder", Message::NewFolder, true),
            space().width(Length::Fill),
            tool("↑", Message::MoveUp, has_selection),
            tool("↓", Message::MoveDown, has_selection),
            tool("Rename", Message::StartRename, has_selection),
            tool("Trash", Message::Trash, has_selection),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .into()
    };

    container(
        column![
            header,
            scrollable(tree).height(Length::Fill),
            container(toolbar).padding(Padding { top: 8.0, ..Padding::ZERO }).style(move |_| container::Style {
                border: Border { color: pal.border, width: 0.0, radius: 0.0.into() },
                ..container::Style::default()
            }),
        ]
        .spacing(12),
    )
    .padding(12)
    .width(SIDEBAR_WIDTH)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.sidebar)),
        text_color: Some(pal.text),
        border: Border { color: pal.border, width: 0.0, radius: 0.0.into() },
        ..container::Style::default()
    })
    .into()
}

fn push_node<'a>(app: &'a App, mut col: Column<'a, Message>, node: &'a Node, depth: usize, pal: Pal) -> Column<'a, Message> {
    let ui = app.fonts.ui;
    let indent = Space::new().width(depth as f32 * 14.0);
    let selected = app.selected.as_deref() == Some(node.path.as_str());
    let is_open_file = app.open.as_ref().is_some_and(|f| f.rel == node.path);
    let collapsed = app.collapsed.contains(&node.path);

    let renaming = app.rename.as_ref().filter(|r| r.path == node.path);
    let label: Element<'a, Message> = match renaming {
        Some(r) => text_input("Name", &r.value)
            .id(RENAME_INPUT)
            .on_input(Message::RenameInput)
            .on_submit(Message::RenameSubmit)
            .size(UI_SIZE)
            .font(ui)
            .padding([2, 6])
            .style(input_style(pal))
            .into(),
        None => {
            let weight = if node.is_folder() && depth == 0 { bold(ui) } else { ui };
            text(node.title()).size(UI_SIZE).font(weight).width(Length::Fill).into()
        }
    };

    let marker = match &node.kind {
        NodeKind::Folder(_) if collapsed => "▸",
        NodeKind::Folder(_) => "▾",
        NodeKind::File(_) if is_open_file => "•",
        NodeKind::File(_) => " ",
    };
    let words = app
        .word_counts
        .get(&node.path)
        .filter(|_| !node.is_folder())
        .map(|w| text(fmt_num(*w)).size(UI_SIZE - 2.0).font(ui).color(pal.muted));

    let mut line = row![indent, text(marker).size(UI_SIZE - 1.0).font(ui).color(pal.muted).width(12), label]
        .spacing(4)
        .align_y(Alignment::Center);
    if let Some(words) = words {
        line = line.push(words);
    }

    let row_button = flat(line, pal, selected).width(Length::Fill).padding([3, 6]);
    col = col.push(if renaming.is_some() { row_button } else { row_button.on_press(Message::Select(node.path.clone())) });

    if let NodeKind::Folder(children) = &node.kind
        && !collapsed
    {
        for child in children {
            col = push_node(app, col, child, depth + 1, pal);
        }
    }
    col
}

// ---- editor, find, status ---------------------------------------------------------

fn editor_area(app: &App, pal: Pal) -> Element<'_, Message> {
    match &app.open {
        Some(file) => luthier_editor::editor(&file.content)
            .appearance(app.appearance())
            .smart_typography(app.config.editor.smart_typography)
            .on_event(Message::Editor)
            .into(),
        None => container(
            column![
                text("No page open").size(UI_SIZE + 4.0).font(app.fonts.editor).color(pal.muted),
                text("Pick one in the sidebar, or press Ctrl+N for a new page.")
                    .size(UI_SIZE)
                    .font(app.fonts.ui)
                    .color(pal.muted),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.margin)),
            ..container::Style::default()
        })
        .into(),
    }
}

fn toggle<'a>(label: &'static str, on: bool, msg: Message, pal: Pal, font: Font) -> Element<'a, Message> {
    button(text(label).size(UI_SIZE - 1.0).font(font))
        .padding([3, 7])
        .on_press(msg)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if on {
                pal.selection
            } else if matches!(status, button::Status::Hovered) {
                pal.hover()
            } else {
                Color::TRANSPARENT
            })),
            text_color: if on { pal.text } else { pal.muted },
            border: Border::default().rounded(5.0),
            ..button::Style::default()
        })
        .into()
}

fn find_bar(app: &App, pal: Pal) -> Element<'_, Message> {
    let find = app.find.as_ref().expect("find bar open");
    let ui = app.fonts.ui;
    let (current, total) = app.open.as_ref().map_or((0, 0), |f| f.content.search_status());
    let status = match &find.error {
        Some(e) => text(e.clone()).color(pal.danger),
        None if find.query.is_empty() => text(""),
        None if total == 0 => text("No matches").color(pal.muted),
        None => text(format!("{current} of {total}")).color(pal.muted),
    }
    .size(UI_SIZE - 1.0)
    .font(ui);

    let find_row = row![
        text_input("Find", &find.query)
            .id(FIND_INPUT)
            .on_input(Message::FindInput)
            .on_submit(Message::FindNext)
            .size(UI_SIZE)
            .font(ui)
            .padding([5, 8])
            .width(Length::Fixed(300.0))
            .style(input_style(pal)),
        toggle("Aa", find.case_sensitive, Message::ToggleCase, pal, ui),
        toggle("Word", find.whole_word, Message::ToggleWholeWord, pal, ui),
        toggle(".*", find.regex, Message::ToggleRegex, pal, ui),
        container(status).width(Length::Fixed(110.0)).padding([0, 6]),
        flat(text("↑").size(UI_SIZE).font(ui), pal, false).on_press(Message::FindPrev),
        flat(text("↓").size(UI_SIZE).font(ui), pal, false).on_press(Message::FindNext),
        toggle("Replace", find.show_replace, Message::ToggleReplace, pal, ui),
        space().width(Length::Fill),
        flat(text("✕").size(UI_SIZE - 1.0).font(ui).color(pal.muted), pal, false).on_press(Message::CloseFind),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut bar = column![find_row].spacing(6);
    if find.show_replace {
        bar = bar.push(
            row![
                text_input("Replace with", &find.replacement)
                    .id(REPLACE_INPUT)
                    .on_input(Message::ReplaceInput)
                    .on_submit(Message::ReplaceOne)
                    .size(UI_SIZE)
                    .font(ui)
                    .padding([5, 8])
                    .width(Length::Fixed(300.0))
                    .style(input_style(pal)),
                flat(text("Replace").size(UI_SIZE - 1.0).font(ui), pal, false).on_press(Message::ReplaceOne),
                flat(text("Replace all").size(UI_SIZE - 1.0).font(ui), pal, false).on_press(Message::ReplaceAll),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    container(bar)
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.sidebar)),
            text_color: Some(pal.text),
            ..container::Style::default()
        })
        .into()
}

fn status_bar(app: &App, pal: Pal) -> Element<'_, Message> {
    let ui = app.fonts.ui;
    let small = |s: String| text(s).size(UI_SIZE - 2.0).font(ui).color(pal.muted);
    let mut left = row![].spacing(16).align_y(Alignment::Center);
    let mut right = row![].spacing(16).align_y(Alignment::Center);

    if let (Some(project), Some(file)) = (&app.project, &app.open) {
        left = left.push(small(file.rel.clone()));

        let words = file.content.word_count();
        let selected = file.content.selection_word_count();
        let mut page = if selected > 0 {
            format!("{} of {} words selected", fmt_num(selected), fmt_num(words))
        } else {
            format!("{} words", fmt_num(words))
        };
        if let Some(goal) = project.manifest.goals.files.get(&file.rel) {
            page.push_str(&format!(" / {}", fmt_num(*goal as usize)));
        }
        right = right.push(small(page));

        if project.is_manuscript(&file.rel) || !app.word_counts.is_empty() {
            let total = app.manuscript_words();
            let mut manuscript = format!("Manuscript {}", fmt_num(total));
            if let Some(goal) = project.manifest.goals.project_words {
                manuscript.push_str(&format!(" / {}", fmt_num(goal as usize)));
            }
            right = right.push(small(manuscript));
            let session = total as isize - app.session_start_words as isize;
            if session != 0 {
                right = right.push(small(format!("{:+} this session", session)));
            }
        }

        let (label, color) = match &file.save_error {
            Some(e) => (format!("Save failed: {e}"), pal.danger),
            None if file.is_dirty() => ("Editing…".to_owned(), pal.muted),
            None => ("Saved".to_owned(), pal.muted),
        };
        right = right.push(text(label).size(UI_SIZE - 2.0).font(ui).color(color));
    }

    container(row![left, space().width(Length::Fill), right].align_y(Alignment::Center))
        .padding([5, 14])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.sidebar)),
            text_color: Some(pal.text),
            ..container::Style::default()
        })
        .into()
}
