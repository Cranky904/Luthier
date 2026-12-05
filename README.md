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

## What's in phase 1

- **Projects**: a folder with `luthier.toml`, nested folders (Novel → Arcs → Chapters),
  plus `notes/`, `characters/`, `places/` (free-form, not word-counted).
  New pages and folders, rename, reorder (↑/↓), and trash to `.luthier/trash/` (never hard-deleted).
- **Editor**: a custom widget built for long manuscripts (see *Performance*).
  Markdown is styled in place: headings, *italic*, **bold**, quotes, `code`, links, scene breaks;
  markup is dimmed. Smart typography (“quotes”, -- → —, ... → …) is on by default, and
  Ctrl+Z right after a substitution brings back the literal characters.
- **Saving**: autosave 1s after you stop typing, on window blur, on file switch and on quit.
  Writes are atomic. A snapshot is kept in `.luthier/snapshots/` at most every 10 minutes,
  with the last 50 kept per file. New projects get `git init` (snapshots and trash are git-ignored).
- **Find & replace** in the current page: case, whole-word, regex (with `$1` groups).
  Replace-all is a single undo step.
- **Counts**: words per page, per selection, manuscript total, this session. Goals come
  from `luthier.toml` (`[goals] project_words`, `[goals.files]`).
- **Look**: a centred page column with translucent margins (the compositor blurs them
  if it supports that), Literata for prose, and Atkinson Hyperlegible for the interface.

## Keys

| | |
|---|---|
| Ctrl+S | save now |
| Ctrl+F / Ctrl+H | find / find & replace (F3, Ctrl+G: next, with Shift: previous) |
| Ctrl+N / Ctrl+Shift+N | new page / new folder |
| F2 | rename selected |
| Ctrl+B | toggle sidebar |
| Ctrl+O | open project |
| Ctrl+= / Ctrl+- / Ctrl+0 | text size |
| Ctrl+Z / Ctrl+Shift+Z or Ctrl+Y | undo / redo |
| Ctrl+←/→, Ctrl+Backspace/Delete | word-wise move / delete |
| double / triple click | select word / paragraph |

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
  luthier          the app: sidebar, find bar, status bar, config, themes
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

`LUTHIER_SCREENSHOT=out.png` renders one frame to a PNG and exits.
Add `LUTHIER_DEV_FIND=word` to open the find bar first.

## Licence

Code: MIT or Apache-2.0. Fonts: SIL Open Font License (see `assets/fonts/*-OFL.txt`).
