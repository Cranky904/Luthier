//! Drives the real app state with the messages the UI would send:
//! creating a project, dragging rows, pulling notes, trash and undo.

use crate::app::{App, Dialog, Drag, DropTarget, Message, Panel};
use iced::{Point, Size};

fn names(app: &App, folder: &str) -> Vec<String> {
    app.project.as_ref().unwrap().children_names(folder)
}

/// Simulates press → move → release at `to` on the row `path`, landing at
/// `y` within the hovered row `over`.
fn drag_row(app: &mut App, path: &str, over: &str, y: f32) {
    app.cursor.set(Point::new(50.0, 100.0));
    let _ = app.update(Message::RowPress(path.into()));
    let _ = app.update(Message::DragMove(Point::new(60.0, 140.0)));
    let _ = app.update(Message::RowDropAt(over.into(), y));
    let _ = app.update(Message::DragEnd);
}

#[test]
fn end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    // Safety: this is the only test touching the environment.
    unsafe { std::env::set_var("XDG_CONFIG_HOME", tmp.path().join("config")) };
    let (mut app, _) = App::boot();
    app.window = Size::new(1400.0, 900.0);
    app.config.projects_dir = Some(tmp.path().join("Projects"));

    // New project: name, icon, colour → just "Chapter 1".
    let _ = app.update(Message::NewProjectDialog);
    let _ = app.update(Message::DialogName("Glass".into()));
    let _ = app.update(Message::DialogIcon("trees"));
    let _ = app.update(Message::DialogColor("#5fb35f"));
    let _ = app.update(Message::DialogSubmit);
    assert!(app.dialog.is_none(), "dialog should close: {:?}", app.dialog.as_ref().map(|_| ()));
    let root = tmp.path().join("Projects/Glass");
    assert_eq!(app.project.as_ref().unwrap().root(), root);
    assert_eq!(names(&app, ""), ["Chapter 1.md"]);
    assert_eq!(app.open.as_ref().unwrap().rel, "Chapter 1.md");
    assert_eq!(app.project.as_ref().unwrap().manifest.project.icon, "trees");

    // A second project with the same name is refused with a message.
    let _ = app.update(Message::NewProjectDialog);
    let _ = app.update(Message::DialogName("Glass".into()));
    let _ = app.update(Message::DialogSubmit);
    match &app.dialog {
        Some(Dialog::NewProject(f)) => assert!(f.error.as_deref().unwrap_or("").contains("already")),
        _ => panic!("dialog should stay open with an error"),
    }
    let _ = app.update(Message::DialogCancel);

    // Folders and pages.
    let _ = app.update(Message::NewFolder(Some(String::new())));
    let _ = app.update(Message::RenameInput("Arc 1".into()));
    let _ = app.update(Message::RenameSubmit);
    let _ = app.update(Message::NewFile(Some(String::new())));
    let _ = app.update(Message::RenameInput("Two".into()));
    let _ = app.update(Message::RenameSubmit);
    assert_eq!(names(&app, ""), ["Chapter 1.md", "Arc 1", "Two.md"]);
    assert_eq!(app.open.as_ref().unwrap().rel, "Two.md");

    // Clicking away from a rename keeps what was typed; clicking inside it
    // (the row is hovered) does not.
    let _ = app.update(Message::StartRename("Two.md".into()));
    let _ = app.update(Message::RenameInput("Second".into()));
    let _ = app.update(Message::RowHover("Two.md".into(), true));
    let _ = app.update(Message::PointerDown);
    assert!(app.rename.is_some());
    let _ = app.update(Message::RowHover("Two.md".into(), false));
    let _ = app.update(Message::PointerDown);
    assert!(app.rename.is_none());
    assert_eq!(names(&app, ""), ["Chapter 1.md", "Arc 1", "Second.md"]);
    let _ = app.update(Message::StartRename("Second.md".into()));
    let _ = app.update(Message::RenameInput("Two".into()));
    let _ = app.update(Message::Editor(luthier_editor::EditorEvent::Focused));
    assert_eq!(names(&app, ""), ["Chapter 1.md", "Arc 1", "Two.md"]);

    // A short click on a row opens it (no drag).
    app.cursor.set(Point::new(10.0, 10.0));
    let _ = app.update(Message::RowPress("Chapter 1.md".into()));
    let _ = app.update(Message::DragEnd);
    assert_eq!(app.open.as_ref().unwrap().rel, "Chapter 1.md");

    // Drag "Two" into the middle of the folder row → moves inside.
    drag_row(&mut app, "Two.md", "Arc 1", 14.0);
    assert_eq!(names(&app, ""), ["Chapter 1.md", "Arc 1"]);
    assert_eq!(names(&app, "Arc 1"), ["Two.md"]);
    // Drag the open chapter into the folder, above "Two": the editor follows.
    drag_row(&mut app, "Chapter 1.md", "Arc 1/Two.md", 3.0);
    assert_eq!(names(&app, "Arc 1"), ["Chapter 1.md", "Two.md"]);
    assert_eq!(app.open.as_ref().unwrap().rel, "Arc 1/Chapter 1.md");
    // A folder can't be dropped into itself.
    let _ = app.update(Message::RowPress("Arc 1".into()));
    let _ = app.update(Message::DragMove(Point::new(80.0, 200.0)));
    let _ = app.update(Message::RowDropAt("Arc 1/Two.md".into(), 20.0));
    assert!(matches!(&app.drag, Some(Drag::Row { target: None, .. })));
    let _ = app.update(Message::DropAtEnd);
    assert!(matches!(&app.drag, Some(Drag::Row { target: Some(DropTarget::End), .. })));
    let _ = app.update(Message::DragEnd);
    assert_eq!(names(&app, ""), ["Arc 1"]);

    // Folder icon.
    let _ = app.update(Message::FolderIcon("Arc 1".into()));
    let _ = app.update(Message::DialogIcon("snowflake"));
    let _ = app.update(Message::DialogSubmit);
    assert_eq!(app.project.as_ref().unwrap().manifest.folders["Arc 1"].icon, "snowflake");

    // Notes: create (opens a window and focuses it), then pull another.
    let _ = app.update(Message::NewNoteDialog);
    let _ = app.update(Message::DialogName("Mira".into()));
    let _ = app.update(Message::DialogSubmit);
    assert_eq!(app.notes.len(), 1);
    assert_eq!(app.windows.len(), 1);
    assert!(app.windows[0].content.is_focused());
    assert!(!app.open.as_ref().unwrap().content.is_focused());
    let mira = app.notes[0].key.clone();

    let _ = app.update(Message::NewNoteDialog);
    let _ = app.update(Message::DialogName("Town".into()));
    let _ = app.update(Message::DialogSubmit);
    let town = app.notes[1].key.clone();
    let _ = app.update(Message::CloseNote(town.clone()));
    assert_eq!(app.windows.len(), 1);

    // The page keeps the same room on the right whatever the note's size.
    let reserve = app.appearance().reserve_right;
    if let Some(w) = app.windows.first_mut() {
        w.size.width = 300.0;
    }
    assert_eq!(app.appearance().reserve_right, reserve);

    // Pulling the "Town" bookmark down opens it and keeps dragging it.
    app.cursor.set(Point::new(1200.0, 60.0));
    let _ = app.update(Message::NotePress(town.clone()));
    let _ = app.update(Message::DragMove(Point::new(1190.0, 120.0)));
    assert!(matches!(&app.drag, Some(Drag::Window { .. })));
    let _ = app.update(Message::DragMove(Point::new(600.0, 300.0)));
    let _ = app.update(Message::DragEnd);
    let w = app.windows.iter().find(|w| w.key == town).unwrap();
    assert!((w.pos.x - (600.0 - w.size.width / 2.0)).abs() < 1.0, "window follows the pull: {:?}", w.pos);

    // Dragging Mira's window back onto the tab row tucks it away again.
    let pos = app.windows.iter().find(|w| w.key == mira).unwrap().pos;
    app.cursor.set(pos + iced::Vector::new(40.0, 12.0));
    let _ = app.update(Message::WindowGrab(mira.clone()));
    let _ = app.update(Message::DragMove(Point::new(900.0, 400.0)));
    assert!(app.docking.is_none());
    // Anywhere along the top band counts, even far from the tabs.
    let _ = app.update(Message::DragMove(Point::new(300.0, 70.0)));
    assert_eq!(app.docking.as_ref(), Some(&mira));
    let _ = app.update(Message::DragEnd);
    assert!(app.windows.iter().all(|w| w.key != mira));
    assert!(app.docking.is_none());

    let _ = app.update(Message::CloseNote(town.clone()));

    // Trash a page and undo.
    let _ = app.update(Message::Trash("Arc 1/Two.md".into()));
    assert_eq!(names(&app, "Arc 1"), ["Chapter 1.md"]);
    let undo = app.toast.as_ref().and_then(|t| t.undo.clone()).expect("undo offered");
    let _ = app.update(Message::Undo(undo));
    assert_eq!(names(&app, "Arc 1"), ["Chapter 1.md", "Two.md"]);

    // Trash a note, restore it from the trash panel.
    let _ = app.update(Message::TrashNote(mira.clone()));
    assert_eq!(app.notes.len(), 1);
    let _ = app.update(Message::TogglePanel(Panel::Trash));
    assert_eq!(app.trash_items.len(), 1);
    let id = app.trash_items[0].id.clone();
    let _ = app.update(Message::Restore(id));
    assert_eq!(app.notes.len(), 2);

    // Home from the project's menu: the menu closes too.
    let _ = app.update(Message::ProjectContext);
    let pick = app.menu.as_ref().unwrap().items.iter().find(|i| matches!(i.message, Message::GoHome)).unwrap();
    let _ = app.update(Message::MenuPick(Box::new(pick.message.clone())));
    assert!(app.menu.is_none());
    assert!(app.project.is_none());
    let _ = app.update(Message::NewProjectDialog);
    let _ = app.update(Message::DialogName("Iron".into()));
    let _ = app.update(Message::DialogCopyNotes(crate::app::ProjectChoice { path: Some(root.clone()), title: "Glass".into() }));
    let _ = app.update(Message::DialogSubmit);
    assert_eq!(app.notes.len(), 2, "notes copied from Glass");
    assert_eq!(app.recent.len(), 2);

    // Shared notes show the other project's too.
    let _ = app.update(Message::SetShareNotes(true));
    assert_eq!(app.notes.len(), 4);
    assert_eq!(app.notes.iter().filter(|n| !n.local).count(), 2);

    // Overview panels on the main menu.
    let _ = app.update(Message::GoHome);
    let _ = app.update(Message::TogglePanel(Panel::Notes));
    assert_eq!(app.overview.as_ref().unwrap().notes.len(), 2);
}
