# Luthier

<img src="assets/icon.svg" width="96" align="right" alt="">

A quiet, fast writing app for novels, written in Rust with [iced](https://iced.rs).
It edits Markdown today; **Purfle** (`.purf`) support is next.

## Running

```sh
# NixOS: enter the dev shell first (winit/wgpu load Wayland & Vulkan at runtime)
nix develop
cargo run --release -p luthier
```

On other distributions, `cargo run --release -p luthier` is enough. It works on any
Wayland compositor (and falls back to X11).

`nix build` produces a wrapped binary plus the icon and `.desktop` file.

## What it does

- **Main menu**: the Luthier name, *New project* / *Open project*, and recent projects.
  Tabs peek out from behind the card: Settings, Stats (all projects), Notes (by project)
  and the Purfle docs. Hover a tab to see its name; click it to slide its panel out.
- **New project**: pick Markdown or Purfle for the first page (Purfle is greyed out for now),
  a name, a Lucide icon and one of 30 colours. It's saved in your projects folder
  (`projects_dir` in the config) unless you choose another place, and it can copy the notes of
  another project. A new project is just `Chapter 1`: you make your own folders.
- **Project bar**: back to the main menu, the current project, and your other projects as icons.
- **Sidebar**: pages and folders with drawn guide lines. Drag rows to reorder them or move them
  into folders. Right-click for new page/folder, rename, folder icon and delete.
  F2 renames and Delete deletes. Deleted things go to the trash (Undo, or restore them from the
  Trash tab under the sidebar), never straight off the disk.
- **Notes**: per project, shown as tabs under the project bar (top right). Click one to open it in
  a floating window you can move and resize, or pull a tab down to drag its window straight
  out. The *+* tab makes a note (or imports notes from another project). Settings can share
  notes across all projects and move the page aside while a note is open.
- **Editor**: a custom widget built for long manuscripts (see *Performance*). Markdown is styled
  in place, with markup dimmed. Smart typography is on by default (Ctrl+Z right after a
  substitution undoes it).
- **Saving**: autosave 1s after typing stops, on blur, on switching and on quit; atomic writes;
  snapshots in `.luthier/snapshots/` at most every 10 minutes. New projects get `git init`.
- **Stats**: words per page and project, today (a day ends at 4am), this session, streak, and a
  five-month heatmap, kept in `.luthier/stats.toml`.

### Project layout on disk

```
My Novel/
  luthier.toml          title, icon, colour, ordering, folder icons, note list
  Chapter 1.md          your pages and folders, however you like
  .luthier/notes/       notes (Markdown)
  .luthier/trash/       deleted items, restorable
  .luthier/snapshots/   local history
  .luthier/stats.toml   words written per day
```

## Configuration

`~/.config/luthier/config.toml` holds the theme (`"auto"` follows the system light/dark
setting), fonts, size, line height, column width and smart typography.

Themes live in `~/.config/luthier/themes/*.toml`. The two built-ins are written there on first
run as templates. Colours are `#rrggbb` or `#rrggbbaa`, and `margin_opacity` controls the
see-through margins.

## Layout of the code

```
crates/
  luthier-core     project model: manifest, tree, atomic saves, snapshots, word count (no UI)
  luthier-editor   rope buffer, undo, the Syntax trait, paragraph layout cache, the iced widget
  luthier-md       Markdown Syntax implementation          (luthier-purf comes next)
  luthier          the app: main menu, project bar, sidebar, tabs and panels, notes, dialogs
```

### Performance

These choices are what keep heavily styled text from getting laggy:

- Text lives in a rope (`ropey`), so edits cost the same anywhere in a 1 MB chapter.
- Each paragraph caches its style runs and shaped layout. Typing re-highlights and re-shapes
  only the paragraph you are in. The highlighter carries state from line to line and stops as
  soon as that state matches the cache.
- Only on-screen paragraphs are ever shaped. Scrolling is anchored to a paragraph, so off-screen
  height estimates never make the text jump.
- Syntaxes emit *roles* (emphasis, markup, quote…), and the theme decides the look. Purfle effects
  will plug in the same way and be drawn only for visible text.

`cargo run --release -p luthier-md --example bench -- some-file.md` times the hot paths.
On a 288,000-word file in a debug build, a keystroke costs about 1 ms, the worst under 2 ms.

### Dev aids

`LUTHIER_SCREENSHOT=out.png` renders one frame to a PNG and exits. `LUTHIER_DEV` puts the UI in a
state first, e.g. `LUTHIER_DEV=home,panel=stats` or `LUTHIER_DEV=note=0,newnote`.
`LUTHIER_SLOW_MORPH=ms` slows the note tab ↔ window animation down, to catch it mid-way.

## Licence

Code: MIT or Apache-2.0. Fonts: SIL Open Font License (see `assets/fonts/*-OFL.txt`).
Icons: [Lucide](https://lucide.dev), ISC licence (`assets/lucide/LICENSE`).
