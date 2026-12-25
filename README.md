<img src="assets/obsidium.png" width="128" alt="">

# Obsidium

A linked Markdown notes app for Linux, written entirely in Rust with egui. It works on plain
folders of `.md` files: no database, no account, no network access.

[![Watch the trailer](docs/trailer.jpg)](https://github.com/mellecs/obsidium/releases/download/v0.1.2/obsidium-trailer.mp4)

![Glass appearance](docs/glass.png)

An independent project with its own design. Not affiliated with Obsidian.

## Install

Download the AppImage from [Releases](https://github.com/mellecs/obsidium/releases), then:

    chmod +x Obsidium-*-x86_64.AppImage
    ./Obsidium-*-x86_64.AppImage

It needs a 64-bit Linux desktop with glibc 2.31 or newer (Ubuntu 20.04, Debian 11, Fedora 32…).

From source, with Rust installed:

    cargo run --release -- /path/to/your/vault
    ./install.sh             # binary, icon and menu entry under ~/.local

Settings, session and version history live in `.obsidium/` inside the vault.

## Features

- Live preview editing, reading view, tabs and split panes.
- `[[links]]`, aliases, `#heading`, `^block`, `![[embeds]]`, completion.
- Backlinks, unlinked mentions, a global graph and a live local graph per note.
- Renaming or moving a note updates its links in notes and canvases.
- Search with operators; find and replace within a note.
- Canvases in the open JSON Canvas format (`.canvas`).
- YAML properties, nested tags, bookmarks, outline.
- Daily notes and templates (`{{title}}`, `{{date:YYYY-MM-DD}}`, `{{time}}`).
- Tasks, tables, callouts, footnotes, highlighted code.
- Atomic autosave, conflict copies and version history.
- Paste or drop images, export to HTML, shortcuts recorded from the keyboard.
- Light, dark, or matching the system.
- Glass: translucent panels over a soft backdrop, in light and dark. Themes: Dark, Midnight,
  Indigo, Ocean, Aurora, Forest, Ember, Dusk, or your blurred GNOME wallpaper.
  Settings › Appearance › Glass, or the command “Next Glass Theme”.
- Short, interruptible animations. They can be turned off, and follow GNOME's reduced motion.

## Colour themes

Settings › Appearance › Colour theme offers about 900 community Obsidian themes, and any theme
found in the vault's `.obsidian/themes`. Everything is on disk: the app never goes online.
Only colours are used (surfaces, text, accent, links, highlights), adjusted where needed so text
stays readable. Fonts, shapes and icons of the original theme are not. Glass has its own themes.

![Colour theme browser](docs/themes.png)

`assets/themes.json` holds the colours with each theme's author, repository and licence; themes
without a permissive licence are left out. To refresh it, see `tools/fetch_themes.py`.

## Your own themes

`.obsidium/themes/mine.json`:

    {"base": "dark", "bg": "#101418", "accent": "#ffb454"}

Keys: `bg panel float raised border text muted accent accent_fill link mark danger`.

## Limitations

- LaTeX is approximated with Unicode characters, not typeset.
- Mermaid diagrams are shown as code.
- No plugins, sync, database views, direct PDF export, audio or video.
- Remote images are not downloaded; they appear as links.

## Code

- `tools/appimage.sh`: builds the AppImage.

- `src/core`: vault, parsing, search, Obsidian theme colours, templates and canvas. No UI.
- `src/ui`: editor, reading view, graph, canvas, theme, widgets and app.
- `tests/ui.rs`: drives the whole interface without a window.
  `OBSIDIUM_SHOTS=<folder>` saves screenshots.

## License

Obsidium is under the [MIT License](LICENSE). Bundled work keeps its own: the colour themes as listed
in `assets/themes.json`, and the fonts and icons below.

Bundles the Inter typeface under the SIL Open Font License (`assets/fonts/Inter-LICENSE.txt`)
and Phosphor Icons under the MIT License (`assets/fonts/Phosphor-LICENSE.txt`),
with two icons from Lucide under the ISC License (`assets/Lucide-LICENSE.txt`).
