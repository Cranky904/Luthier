//! Inside a project: the project bar, the sidebar tree, the page, the find
//! card and the word count, plus the sidebar's bookmarks.

use super::bookmarks::{TUCK, panel_frame, panel_tab};
use super::panels;
use super::style::{Pal, UI, badge, bold, card, file_icon, flat, fmt_num, icon_button, input_style, tip};
use crate::app::{App, Drag, DropTarget, FIND_INPUT, Message, Panel, RENAME_INPUT, REPLACE_INPUT, Shortcut};
use crate::files::ROW_H;
use crate::icons;
use crate::notes::TOP_BAR;
use crate::widgets::{Facing, Guides};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    Column, Row, Space, button, column, container, mouse_area, row, scrollable, stack, text, text_input, tooltip,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};
use luthier_core::{Node, NodeKind};

pub const SIDEBAR_W: f32 = 268.0;
/// Space at the bottom of the sidebar where its bookmarks rise.
pub const RIBBON_ZONE: f32 = 54.0;
const GUIDE: f32 = 16.0;

/// Bottom layer: the page, plus the margin under the sidebar's tabs.
pub fn page_layer(app: &App, pal: Pal) -> Element<'_, Message> {
    let main: Element<'_, Message> = if app.config.show_sidebar {
        let under = container(Space::new()).width(SIDEBAR_W).height(Length::Fill).style(move |_| container::Style {
            background: Some(Background::Color(pal.margin)),
            ..container::Style::default()
        });
        row![under, editor_area(app, pal)].into()
    } else {
        editor_area(app, pal)
    };
    column![Space::new().height(TOP_BAR), main].into()
}

/// Top layer: the project bar and the sidebar (the tabs tuck under them).
/// Everywhere else is empty so clicks reach the page.
pub fn chrome(app: &App, pal: Pal) -> Element<'_, Message> {
    let main: Element<'_, Message> = if app.config.show_sidebar {
        row![column![sidebar(app, pal), Space::new().height(RIBBON_ZONE)].width(SIDEBAR_W), Space::new().width(Length::Fill)]
            .into()
    } else {
        Space::new().width(Length::Fill).height(Length::Fill).into()
    };
    column![top_bar(app, pal), main].into()
}

/// Tabs hanging from under the sidebar's bottom edge and the project bar.
pub fn tabs(app: &App, pal: Pal) -> Element<'_, Message> {
    let mut layers: Vec<Element<'_, Message>> = vec![super::notes::ribbons(app, pal)];
    if app.config.show_sidebar {
        let tabs = Panel::PROJECT.iter().map(|p| panel_tab(app, *p, Facing::Down, pal)).collect();
        let (row_, _) = super::bookmarks::strip(tabs, 6.0, super::bookmarks::Grow::Right, app.fonts.ui);
        // The tabs start TUCK above the sidebar's bottom edge, under it.
        layers.push(
            column![
                Space::new().height(Length::Fill),
                container(row_).height(RIBBON_ZONE + TUCK).padding(Padding { left: 12.0, ..Padding::ZERO }),
            ]
            .into(),
        );
    }
    stack(layers).width(Length::Fill).height(Length::Fill).into()
}

// ---- project bar -------------------------------------------------------------

fn top_bar(app: &App, pal: Pal) -> Element<'_, Message> {
    let ui = app.fonts.ui;
    let project = app.project.as_ref().expect("workspace needs a project");
    let info = &project.manifest.project;
    let color = icons::color_or(&info.color, &project.root().to_string_lossy());

    let chip = mouse_area(
        flat(
            row![badge(&info.icon, color, 26.0), text(project.title()).size(UI + 1.0).font(bold(ui)).color(pal.heading)]
                .spacing(9)
                .align_y(Alignment::Center),
            pal,
            false,
        )
        .padding([4, 8])
        .on_press(Message::ProjectContext),
    )
    .on_right_press(Message::ProjectContext);

    let mut others = Row::new().spacing(4).align_y(Alignment::Center);
    for card in app.recent.iter().filter(|c| c.exists && c.path != project.root()) {
        let b = button(badge(&card.icon, card.color, 26.0))
            .padding(2)
            .style(move |_, status| button::Style {
                background: match status {
                    button::Status::Hovered | button::Status::Pressed => Some(Background::Color(pal.hover())),
                    _ => None,
                },
                border: Border::default().rounded(9.0),
                ..button::Style::default()
            })
            .on_press(Message::OpenRecent(card.path.clone()));
        others = others.push(tip(b, &card.title, pal, ui, tooltip::Position::Bottom));
    }
    others = others.push(tip(
        icon_button("plus", pal, Some(Message::NewProjectDialog)),
        "New project",
        pal,
        ui,
        tooltip::Position::Bottom,
    ));

    let divider = container(Space::new().width(1).height(22)).style(move |_| container::Style {
        background: Some(Background::Color(pal.border)),
        ..container::Style::default()
    });

    container(
        row![
            tip(
                icon_button("panel-left", pal, Some(Message::Shortcut(Shortcut::ToggleSidebar))),
                "Sidebar (Ctrl+B)",
                pal,
                ui,
                tooltip::Position::Bottom
            ),
            tip(icon_button("house", pal, Some(Message::GoHome)), "Main menu", pal, ui, tooltip::Position::Bottom),
            chip,
            divider,
            scrollable(others).direction(Direction::Horizontal(Scrollbar::hidden())).width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .height(TOP_BAR)
    .width(Length::Fill)
    .padding([0, 8])
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.sidebar)),
        text_color: Some(pal.text),
        ..container::Style::default()
    })
    .into()
}

// ---- sidebar -----------------------------------------------------------------

fn sidebar(app: &App, pal: Pal) -> Element<'_, Message> {
    let ui = app.fonts.ui;
    let project = app.project.as_ref().expect("sidebar needs a project");

    let header = row![
        text("Pages").size(UI - 1.0).font(bold(ui)).color(pal.muted).width(Length::Fill),
        tip(icon_button("file-plus", pal, Some(Message::NewFile(None))), "New page (Ctrl+N)", pal, ui, tooltip::Position::Bottom),
        tip(
            icon_button("folder-plus", pal, Some(Message::NewFolder(None))),
            "New folder (Ctrl+Shift+N)",
            pal,
            ui,
            tooltip::Position::Bottom
        ),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .padding(Padding { left: 10.0, right: 2.0, ..Padding::ZERO });

    let mut tree = nodes(app, project.tree(), 0, &[], pal);
    let dragging = matches!(app.drag, Some(Drag::Row { active: true, .. }));
    let end_target = matches!(&app.drag, Some(Drag::Row { target: Some(DropTarget::End), .. }));
    let mut filler = mouse_area(
        container(if end_target { drop_line(pal) } else { Space::new().into() })
            .height(96)
            .width(Length::Fill)
            .align_y(Alignment::Start),
    )
    .on_right_press(Message::RowContext(None));
    if dragging {
        filler = filler.on_move(|_| Message::DropAtEnd);
    }
    tree = tree.push(filler);
    if project.tree().is_empty() {
        tree = tree.push(
            container(text("No pages yet. Right-click here or use the buttons above.").size(UI - 1.0).font(ui).color(pal.muted))
                .padding(10),
        );
    }

    container(
        column![header, scrollable(tree).height(Length::Fill).spacing(2)].spacing(6),
    )
    .padding(Padding { top: 8.0, right: 6.0, bottom: 8.0, left: 6.0 })
    .width(SIDEBAR_W)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(pal.sidebar)),
        border: Border { radius: iced::border::Radius::default().bottom_right(14.0), ..Border::default() },
        text_color: Some(pal.text),
        ..container::Style::default()
    })
    .into()
}

fn drop_line<'a>(pal: Pal) -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(2))
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.accent)),
            border: Border::default().rounded(1.0),
            ..container::Style::default()
        })
        .into()
}

fn visible_rows(app: &App, nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|n| {
            1 + match &n.kind {
                NodeKind::Folder(children) if !app.collapsed.contains(&n.path) => visible_rows(app, children),
                _ => 0,
            }
        })
        .sum()
}

fn nodes<'a>(app: &'a App, list: &'a [Node], depth: usize, prefix: &[bool], pal: Pal) -> Column<'a, Message> {
    let mut col = Column::new();
    for (i, node) in list.iter().enumerate() {
        let last = i + 1 == list.len();
        col = col.push(row_view(app, node, depth, prefix, last, pal));
        if let NodeKind::Folder(children) = &node.kind
            && !children.is_empty()
        {
            let expanded = !app.collapsed.contains(&node.path);
            let p = app.anims.get_or(&format!("fold:{}", node.path), app.now, expanded);
            if p > 0.001 {
                let mut child_prefix = prefix.to_vec();
                if depth >= 1 {
                    child_prefix.push(!last);
                }
                let inner = nodes(app, children, depth + 1, &child_prefix, pal);
                if p >= 0.999 {
                    col = col.push(inner);
                } else {
                    let full = visible_rows(app, children).max(1) as f32 * ROW_H;
                    col = col.push(container(inner).height(full * p).clip(true));
                }
            }
        }
    }
    col
}

fn row_view<'a>(app: &'a App, node: &'a Node, depth: usize, prefix: &[bool], last: bool, pal: Pal) -> Element<'a, Message> {
    let ui = app.fonts.ui;
    let project = app.project.as_ref().expect("tree needs a project");
    let path = &node.path;
    let selected = app.selected.as_deref() == Some(path.as_str());
    let hovered = app.hovered_row.as_deref() == Some(path.as_str());
    let (dragging, target) = match &app.drag {
        Some(Drag::Row { path: p, active: true, target, .. }) => (Some(p.as_str()), target.as_ref()),
        _ => (None, None),
    };
    let is_dragged = dragging.is_some_and(|d| d == path || path.starts_with(&format!("{d}/")));

    let icon: Element<'a, Message> = match &node.kind {
        NodeKind::Folder(_) => {
            let open = !app.collapsed.contains(path);
            match project.manifest.folders.get(path) {
                Some(d) => icons::icon(&d.icon, 15.0).color(icons::color_or(&d.color, path)).into(),
                None => icons::icon(if open { "folder-open" } else { "folder" }, 15.0).color(pal.muted).into(),
            }
        }
        NodeKind::File(_) => file_icon(&node.name, pal),
    };
    let mut lead = Row::new().align_y(Alignment::Center);
    if depth >= 1 {
        let color = icons::mix(pal.border, pal.muted, 0.35);
        lead = lead.push(Guides::new(prefix.to_vec(), last, GUIDE, ROW_H, color));
    }
    lead = lead.push(container(icon).center_x(GUIDE).center_y(ROW_H));

    let renaming = app.rename.as_ref().filter(|r| &r.path == path);
    let label: Element<'a, Message> = match renaming {
        Some(r) => text_input("Name", &r.value)
            .id(RENAME_INPUT)
            .on_input(Message::RenameInput)
            .on_submit(Message::RenameSubmit)
            .size(UI)
            .font(ui)
            .padding([2, 6])
            .style(input_style(pal))
            .into(),
        None => {
            let color = if is_dragged { pal.muted } else { pal.text };
            let font = if node.is_folder() { bold(ui) } else { ui };
            text(node.title()).size(UI).font(font).color(color).wrapping(text::Wrapping::None).width(Length::Fill).into()
        }
    };

    let mut line = row![lead, label].spacing(6).align_y(Alignment::Center);
    if !node.is_folder()
        && let Some(words) = app.word_counts.get(path)
    {
        line = line.push(text(fmt_num(*words)).size(UI - 2.0).font(ui).color(pal.muted));
    }

    let into = matches!(target, Some(DropTarget::Into(t) | DropTarget::IntoStart(t)) if t == path);
    let row_box = container(line)
        .height(ROW_H)
        .width(Length::Fill)
        .padding(Padding { left: 8.0, right: 10.0, ..Padding::ZERO })
        .clip(true)
        .style(move |_| container::Style {
            background: if into || selected {
                Some(Background::Color(pal.selection))
            } else if hovered && dragging.is_none() {
                Some(Background::Color(pal.hover()))
            } else {
                None
            },
            border: Border {
                color: if into { pal.accent } else { Color::TRANSPARENT },
                width: if into { 1.5 } else { 0.0 },
                radius: 7.0.into(),
            },
            ..container::Style::default()
        });

    let indicator = match target {
        Some(DropTarget::Before(t)) if t == path => Some(Alignment::Start),
        Some(DropTarget::After(t)) if t == path => Some(Alignment::End),
        _ => None,
    };
    let content: Element<'a, Message> = match indicator {
        Some(align) => stack![row_box, container(drop_line(pal)).height(ROW_H).width(Length::Fill).align_y(align)].into(),
        None => row_box.into(),
    };

    let mut area = mouse_area(content)
        .on_right_press(Message::RowContext(Some(path.clone())))
        .on_enter(Message::RowHover(path.clone(), true))
        .on_exit(Message::RowHover(path.clone(), false));
    if renaming.is_none() {
        area = area.on_press(Message::RowPress(path.clone()));
    }
    if dragging.is_some() {
        let p = path.clone();
        area = area.on_move(move |at| Message::RowDropAt(p.clone(), at.y));
    }
    area.into()
}

// ---- page ----------------------------------------------------------------------

fn editor_area(app: &App, pal: Pal) -> Element<'_, Message> {
    let ui = app.fonts.ui;
    let page: Element<'_, Message> = match &app.open {
        Some(file) => luthier_editor::editor(&file.content)
            .appearance(app.appearance())
            .smart_typography(app.config.editor.smart_typography)
            .on_event(Message::Editor)
            .into(),
        None => container(
            column![
                icons::icon("file-text", 30.0).color(pal.muted),
                text("No page open").size(UI + 5.0).font(app.fonts.editor).color(pal.muted),
                text("Pick one on the left, or press Ctrl+N for a new page.").size(UI).font(ui).color(pal.muted),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.margin)),
            ..container::Style::default()
        })
        .into(),
    };

    let mut layers = vec![page];
    if app.find.is_some() {
        layers.push(
            container(find_card(app, pal))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Start)
                .padding(Padding { top: 12.0 - 10.0 * (1.0 - app.anims.get("find", app.now)), ..Padding::ZERO })
                .into(),
        );
    }
    if let Some(pill) = status(app, pal) {
        layers.push(
            container(pill)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .padding(14)
                .into(),
        );
    }
    stack(layers).width(Length::Fill).height(Length::Fill).into()
}

fn status(app: &App, pal: Pal) -> Option<Element<'_, Message>> {
    let file = app.open.as_ref()?;
    let ui = app.fonts.ui;
    let words = file.content.word_count();
    let selected = file.content.selection_word_count();
    let count = if selected > 0 {
        format!("{} of {} words", fmt_num(selected), fmt_num(words))
    } else if words == 1 {
        "1 word".to_owned()
    } else {
        format!("{} words", fmt_num(words))
    };
    let (state, color) = match &file.save_error {
        Some(_) => ("Save failed".to_owned(), pal.danger),
        None if file.is_dirty() => ("Editing…".to_owned(), pal.muted),
        None => ("Saved".to_owned(), pal.muted),
    };
    let mut line = row![text(count).size(UI - 2.0).font(ui).color(pal.muted), text("·").size(UI - 2.0).color(pal.markup)]
        .spacing(7)
        .align_y(Alignment::Center);
    line = line.push(text(state).size(UI - 2.0).font(ui).color(color));
    let pill = container(line).padding([4, 10]).style(move |_| container::Style {
        background: Some(Background::Color(Color { a: 0.85, ..pal.sidebar })),
        border: Border::default().rounded(10.0),
        ..container::Style::default()
    });
    Some(match &file.save_error {
        Some(e) => tip(pill, e.as_str(), pal, ui, tooltip::Position::Top),
        None => pill.into(),
    })
}

fn toggle<'a>(label: &'static str, on: bool, msg: Message, pal: Pal, ui: iced::Font) -> Element<'a, Message> {
    button(text(label).size(UI - 1.0).font(ui))
        .padding([4, 8])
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
            border: Border::default().rounded(6.0),
            ..button::Style::default()
        })
        .into()
}

fn find_card(app: &App, pal: Pal) -> Element<'_, Message> {
    let find = app.find.as_ref().expect("find card open");
    let ui = app.fonts.ui;
    let (current, total) = app.open.as_ref().map_or((0, 0), |f| f.content.search_status());
    let status = match &find.error {
        Some(e) => text(e.clone()).color(pal.danger),
        None if find.query.is_empty() => text(""),
        None if total == 0 => text("No matches").color(pal.muted),
        None => text(format!("{current} of {total}")).color(pal.muted),
    }
    .size(UI - 1.0)
    .font(ui)
    .wrapping(text::Wrapping::None);

    let find_row = row![
        icons::icon("search", 15.0).color(pal.muted),
        text_input("Find", &find.query)
            .id(FIND_INPUT)
            .on_input(Message::FindInput)
            .on_submit(Message::FindNext)
            .size(UI)
            .font(ui)
            .padding([5, 8])
            .width(Length::Fixed(240.0))
            .style(input_style(pal)),
        container(status).width(Length::Fixed(86.0)).padding([0, 4]),
        toggle("Aa", find.case_sensitive, Message::ToggleCase, pal, ui),
        toggle("Word", find.whole_word, Message::ToggleWholeWord, pal, ui),
        toggle(".*", find.regex, Message::ToggleRegex, pal, ui),
        icon_button("arrow-up", pal, Some(Message::FindPrev)),
        icon_button("arrow-down", pal, Some(Message::FindNext)),
        toggle("Replace", find.show_replace, Message::ToggleReplace, pal, ui),
        icon_button("x", pal, Some(Message::CloseFind)),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let mut body = column![find_row].spacing(6);
    if find.show_replace {
        body = body.push(
            row![
                icons::icon("replace", 15.0).color(pal.muted),
                text_input("Replace with", &find.replacement)
                    .id(REPLACE_INPUT)
                    .on_input(Message::ReplaceInput)
                    .on_submit(Message::ReplaceOne)
                    .size(UI)
                    .font(ui)
                    .padding([5, 8])
                    .width(Length::Fixed(240.0))
                    .style(input_style(pal)),
                flat(text("Replace").size(UI - 1.0).font(ui), pal, false).on_press(Message::ReplaceOne),
                flat(text("Replace all").size(UI - 1.0).font(ui), pal, false).on_press(Message::ReplaceAll),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    container(body).padding([8, 12]).style(card(pal, 12.0)).into()
}

// ---- sidebar bookmarks ---------------------------------------------------------------

/// The open tab's panel: a sheet rising from the sidebar's bottom edge,
/// just above its tabs.
pub fn panel_layer(app: &App, pal: Pal) -> Element<'_, Message> {
    let p = crate::anim::ease(app.anims.get("panel", app.now));
    let sheet: Element<'_, Message> = match app.panel {
        Some(panel) if p > 0.001 => {
            let width = (app.window.width - 20.0).min(420.0);
            let height = (app.window.height - TOP_BAR - RIBBON_ZONE - 24.0).clamp(160.0, 620.0);
            let frame = container(panel_frame(app, panel, panels::body(app, panel, pal), pal)).width(width).height(height);
            container(frame).height(height * p).clip(true).into()
        }
        _ => Space::new().into(),
    };
    container(sheet)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::End)
        .padding(Padding { left: 8.0, bottom: RIBBON_ZONE + 6.0, ..Padding::ZERO })
        .into()
}
