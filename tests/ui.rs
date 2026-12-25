//! Whole-interface tests without a window.
//! With OBSIDIUM_SHOTS=<folder> they also save images.
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::{Harness, kittest::Queryable};
use std::path::Path;
use obsidium::ui::app::App;

type H = Harness<'static, Option<App>>;

/// One device for every test, never closed. The Vulkan loader can crash when a device is opened
/// or closed while another thread is using it.
fn gpu() -> egui_wgpu::WgpuSetup {
    static GPU: std::sync::OnceLock<egui_wgpu::WgpuSetupExisting> = std::sync::OnceLock::new();
    let shared = GPU.get_or_init(|| {
        let mut setup = egui_kittest::wgpu::default_wgpu_setup();
        // Every test lists the adapters again, and EGL cannot do that from two threads.
        if let egui_wgpu::WgpuSetup::CreateNew(c) = &mut setup {
            c.instance_descriptor.backends.remove(egui_wgpu::wgpu::Backends::GL);
        }
        let s = egui_kittest::wgpu::create_render_state(setup, egui_wgpu::RendererOptions::PREDICTABLE);
        egui_wgpu::WgpuSetupExisting { instance: s.instance, adapter: s.adapter, device: s.device, queue: s.queue }
    });
    egui_wgpu::WgpuSetup::Existing(shared.clone())
}

const HOME: &str = "---\ntags: [demo]\nstatus: active\n---\n# Welcome\n\nText with **bold**, *italic*, ==highlight==, `code` and #tag/child.\nLinks to [[Ideas]] and [[Not written]].\n\n> [!tip] Good to know\n> Callouts carry a colour.\n\n## Tasks\n\n- [ ] Open item\n- [x] Done item\n- Point\n  1. Nested\n\n| Fruit | Price |\n|---|---:|\n| Pear | 2 |\n| Grape | 3 |\n\n```rust\nfn main() { println!(\"hello\"); }\n```\n\n$$\\sum_{i=1}^{n} x_i^2 \\leq \\frac{a}{b}$$\n\n![[Ideas#Second]]\n";

fn vault() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let w = |p: &str, t: &str| {
        let p = d.path().join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    w("Home.md", HOME);
    w("Ideas.md", "# First\nBack to [[Home]]\n# Second\nEmbedded content about Project.\n");
    w("Work/Project.md", "Depends on [[Ideas]] and [[Home]].\n");
    w("Work/Meeting.md", "About [[Project]] #demo\n");
    w("Templates/Daily.md", "# {{title}}\n");
    w("Map.canvas", r###"{"nodes":[{"id":"g","type":"group","x":-30,"y":-60,"width":330,"height":220,"label":"Group","color":"4"},{"id":"a","type":"text","text":"## Hello\nCard **one**","x":0,"y":0,"width":260,"height":120},{"id":"b","type":"file","file":"Ideas.md","x":420,"y":40,"width":300,"height":240,"color":"1"}],"edges":[{"id":"e","fromNode":"a","fromSide":"right","toNode":"b","toSide":"left","label":"leads to"}]}"###);
    d
}

fn app(root: &Path) -> H {
    let root = root.to_path_buf();
    let mut h = Harness::builder().with_size([1280.0, 800.0]).with_max_steps(8).wgpu_setup(gpu()).build_ui_state(
        move |ui, s: &mut Option<App>| {
            s.get_or_insert_with(|| App::new(ui.ctx(), Some(root.clone()), false)).draw(ui);
        },
        None,
    );
    h.run_steps(4);
    // Start from a known appearance whatever the desktop uses.
    if !h.ctx.global_style().visuals.dark_mode {
        cmd(&mut h, "toggle-theme");
    }
    h
}

fn cmd(h: &mut H, c: &str) {
    let ctx = h.ctx.clone();
    h.state_mut().as_mut().unwrap().run(&ctx, c);
    h.run_steps(4);
}
fn text(h: &mut H, p: &str) -> String {
    h.state_mut().as_mut().unwrap().text(p).unwrap().clone()
}
fn write(h: &mut H, s: &str) {
    h.event(egui::Event::Text(s.into()));
    h.run_steps(2);
}
fn key(h: &mut H, m: Modifiers, k: Key) {
    h.key_press_modifiers(m, k);
    h.run_steps(3);
}
fn click(h: &mut H, label: &str) {
    h.get_all_by_label(label).next().unwrap().click();
    h.run_steps(4);
}
fn shot(h: &mut H, name: &str) {
    if let Ok(d) = std::env::var("OBSIDIUM_SHOTS") {
        h.run_steps(3);
        h.render().unwrap().save(Path::new(&d).join(format!("{name}.png"))).unwrap();
    }
}
fn save(h: &mut H) {
    assert!(h.state_mut().as_mut().unwrap().save_all());
}

#[test]
fn open_edit_and_save() {
    let d = vault();
    let mut h = app(d.path());
    shot(&mut h, "empty");
    click(&mut h, "Home");
    shot(&mut h, "edit");
    cmd(&mut h, "new-note");
    cmd(&mut h, "bold");
    write(&mut h, "strong");
    assert_eq!(text(&mut h, "Untitled.md"), "**strong**");
    save(&mut h);
    assert_eq!(std::fs::read_to_string(d.path().join("Untitled.md")).unwrap(), "**strong**");
}

#[test]
fn lists_and_completion() {
    let d = vault();
    let mut h = app(d.path());
    cmd(&mut h, "new-note");
    cmd(&mut h, "list");
    write(&mut h, "one");
    key(&mut h, Modifiers::NONE, Key::Enter);
    write(&mut h, "two");
    key(&mut h, Modifiers::NONE, Key::Tab);
    assert_eq!(text(&mut h, "Untitled.md"), "- one\n\t- two");
    write(&mut h, " [[ide");
    h.run_steps(3);
    shot(&mut h, "complete");
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(text(&mut h, "Untitled.md"), "- one\n\t- two [[Ideas]]");
}

#[test]
fn undo_after_formatting() {
    let d = vault();
    let mut h = app(d.path());
    cmd(&mut h, "new-note");
    cmd(&mut h, "bold");
    write(&mut h, "x");
    h.run_steps(90);
    key(&mut h, Modifiers::COMMAND, Key::Z);
    assert_ne!(text(&mut h, "Untitled.md"), "**x**");
}

#[test]
fn reading_view_and_tasks() {
    let d = vault();
    let mut h = app(d.path());
    click(&mut h, "Home");
    cmd(&mut h, "toggle-reading");
    shot(&mut h, "read");
    let c = h.get_all_by_role(egui::accesskit::Role::CheckBox).next().unwrap();
    c.click();
    h.run_steps(4);
    assert!(text(&mut h, "Home.md").contains("- [x] Open item"));
    cmd(&mut h, "toggle-theme");
    shot(&mut h, "read-light");
}

#[test]
fn rename_keeps_tabs_and_links() {
    let d = vault();
    let mut h = app(d.path());
    click(&mut h, "Ideas");
    cmd(&mut h, "rename");
    shot(&mut h, "rename");
    key(&mut h, Modifiers::COMMAND, Key::A);
    write(&mut h, "Work/Plans");
    key(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().as_ref().unwrap().current_path().unwrap(), "Work/Plans.md");
    assert!(text(&mut h, "Home.md").contains("[[Plans]]"));
    assert!(std::fs::read_to_string(d.path().join("Map.canvas")).unwrap().contains("Work/Plans.md"));
}

#[test]
fn external_conflict_loses_nothing() {
    let d = vault();
    let mut h = app(d.path());
    cmd(&mut h, "new-note");
    write(&mut h, "mine");
    std::fs::write(d.path().join("Untitled.md"), "theirs").unwrap();
    save(&mut h);
    let read = |p: &str| std::fs::read_to_string(d.path().join(p)).unwrap();
    assert_eq!(read("Untitled.md"), "mine");
    assert_eq!(read("Untitled (conflict).md"), "theirs");
}

#[test]
fn palette_search_and_replace() {
    let d = vault();
    let mut h = app(d.path());
    click(&mut h, "Home");
    key(&mut h, Modifiers::COMMAND, Key::P);
    write(&mut h, "open gra");
    shot(&mut h, "palette");
    key(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(150);
    shot(&mut h, "graph");
    key(&mut h, Modifiers::COMMAND, Key::W);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    write(&mut h, "tag:#demo");
    shot(&mut h, "search");
    assert!(h.query_by_label("2 notes").is_some());
    key(&mut h, Modifiers::COMMAND, Key::H);
    write(&mut h, "pear");
    click(&mut h, "Replace All");
    assert!(text(&mut h, "Home.md").contains("|  | 2 |"));
}

#[test]
fn canvas_and_dialogs() {
    let d = vault();
    let mut h = app(d.path());
    let before = std::fs::read_to_string(d.path().join("Map.canvas")).unwrap();
    click(&mut h, "Map");
    shot(&mut h, "canvas");
    save(&mut h);
    assert_eq!(std::fs::read_to_string(d.path().join("Map.canvas")).unwrap(), before, "opening must not modify");
    click(&mut h, "Card");
    write(&mut h, "new idea");
    shot(&mut h, "canvas-card");
    save(&mut h);
    assert!(std::fs::read_to_string(d.path().join("Map.canvas")).unwrap().contains("new idea"));
    cmd(&mut h, "settings");
    shot(&mut h, "settings");
}

#[test]
fn daily_split_and_restore_session() {
    let d = vault();
    let mut h = app(d.path());
    cmd(&mut h, "daily");
    let day = h.state().as_ref().unwrap().current_path().unwrap();
    assert!(day.starts_with("Daily/2"), "{day}");
    click(&mut h, "Home");
    cmd(&mut h, "split");
    cmd(&mut h, "toggle-reading");
    shot(&mut h, "split");
    drop(h);
    let h = app(d.path());
    assert_eq!(h.state().as_ref().unwrap().current_path().unwrap(), "Home.md");
    assert_eq!(h.query_all_by_label("Tab Home").count(), 2);
}

/// Light appearance of the main surfaces, and a narrow window.
#[test]
fn light_and_narrow() {
    let d = vault();
    let mut h = app(d.path());
    cmd(&mut h, "toggle-theme");
    if !h.ctx.global_style().visuals.dark_mode {
        shot(&mut h, "empty-light");
    } else {
        cmd(&mut h, "toggle-theme");
    }
    click(&mut h, "Home");
    shot(&mut h, "edit-light");
    cmd(&mut h, "palette");
    shot(&mut h, "palette-light");
    key(&mut h, Modifiers::NONE, Key::Escape);
    cmd(&mut h, "settings");
    shot(&mut h, "settings-light");
    click(&mut h, "Shortcuts");
    shot(&mut h, "shortcuts-light");
    key(&mut h, Modifiers::NONE, Key::Escape);
    click(&mut h, "Map");
    shot(&mut h, "canvas-light");
    h.set_size(egui::vec2(720.0, 480.0));
    shot(&mut h, "narrow");
}

/// Every icon must exist in both weights of the bundled font.
#[test]
fn icons_exist() {
    use obsidium::ui::icons::{Icon, font};
    let d = vault();
    let h = app(d.path());
    for i in Icon::ALL {
        for filled in [false, true] {
            assert!(h.ctx.fonts_mut(|f| f.has_glyph(&font(16.0, filled), i.glyph())), "{i:?} filled={filled}");
        }
    }
}

/// Glass works in both appearances and with every backdrop, and is remembered.
#[test]
fn glass_mode() {
    let d = vault();
    let mut h = app(d.path());
    cmd(&mut h, "toggle-glass");
    click(&mut h, "Home");
    shot(&mut h, "glass");
    cmd(&mut h, "settings");
    click(&mut h, "Indigo glass theme");
    shot(&mut h, "glass-settings");
    let saved = || std::fs::read_to_string(d.path().join(".obsidium/settings.json")).unwrap();
    assert!(saved().contains("\"backdrop\": \"indigo\""));
    key(&mut h, Modifiers::NONE, Key::Escape);
    click(&mut h, "Open Graph");
    shot(&mut h, "glass-graph");
    cmd(&mut h, "toggle-theme");
    click(&mut h, "Map");
    shot(&mut h, "glass-light");
    assert!(std::fs::read_to_string(d.path().join(".obsidium/settings.json")).unwrap().contains("\"glass\": true"));
    cmd(&mut h, "toggle-glass");
    assert_eq!(h.query_all_by_label("Tab Map").count(), 1);
}

/// Night themes bring the dark appearance with them; the command walks through all themes.
#[test]
fn glass_themes() {
    let d = vault();
    let mut h = app(d.path());
    cmd(&mut h, "toggle-theme");
    assert!(!h.ctx.global_style().visuals.dark_mode);
    cmd(&mut h, "toggle-glass");
    cmd(&mut h, "settings");
    click(&mut h, "Midnight glass theme");
    assert!(h.ctx.global_style().visuals.dark_mode);
    key(&mut h, Modifiers::NONE, Key::Escape);
    for _ in obsidium::ui::glass::THEMES {
        cmd(&mut h, "next-glass");
    }
    assert!(std::fs::read_to_string(d.path().join(".obsidium/settings.json")).unwrap().contains("\"backdrop\": \"midnight\""));
}

/// Folding, panels and dialogs settle in the right state, whatever happens mid-animation.
#[test]
fn animations_settle() {
    let d = vault();
    let mut h = app(d.path());
    h.set_size(egui::vec2(1280.0, 800.0));
    click(&mut h, "Work");
    assert_eq!(h.query_all_by_label("Project").count(), 1);
    // Reverse halfway: close and reopen without waiting.
    h.get_all_by_label("Work").next().unwrap().click();
    h.step();
    h.get_all_by_label("Work").next().unwrap().click();
    h.run_steps(6);
    assert_eq!(h.query_all_by_label("Project").count(), 1);
    click(&mut h, "Work");
    h.run_steps(4);
    assert_eq!(h.query_all_by_label("Project").count(), 0);
    cmd(&mut h, "toggle-sidebar");
    h.run_steps(4);
    assert_eq!(h.query_all_by_label("Work").count(), 0);
    cmd(&mut h, "toggle-sidebar");
    h.run_steps(4);
    assert_eq!(h.query_all_by_label("Work").count(), 1);
}

/// Shortcuts are recorded from the keyboard, never typed as text.
#[test]
fn shortcuts_are_recorded() {
    let d = vault();
    let mut h = app(d.path());
    let saved = || std::fs::read_to_string(d.path().join(".obsidium/settings.json")).unwrap_or_default();
    cmd(&mut h, "settings");
    click(&mut h, "Shortcuts");
    click(&mut h, "Shortcut for New Canvas: None");
    shot(&mut h, "shortcut-recording");
    // A bare letter would type text: refused, and still listening.
    key(&mut h, Modifiers::NONE, Key::J);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::J);
    assert!(saved().contains("\"new-canvas\": \"Ctrl+Shift+J\""));
    // Taking a combination leaves its old command without one.
    click(&mut h, "Shortcut for New Folder…: None");
    key(&mut h, Modifiers::COMMAND, Key::N);
    assert!(saved().contains("\"new-folder\": \"Ctrl+N\"") && saved().contains("\"new-note\": \"\""));
    shot(&mut h, "shortcut-moved");
    // Copy is refused; Esc only leaves the recording, not the dialog.
    click(&mut h, "Shortcut for New Folder…: Ctrl+N");
    h.event(egui::Event::Copy);
    h.run_steps(2);
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.query_all_by_label("Shortcut for New Folder…: Ctrl+N").count(), 1);
    // Backspace removes, and the default can be restored.
    click(&mut h, "Shortcut for New Folder…: Ctrl+N");
    key(&mut h, Modifiers::NONE, Key::Backspace);
    click(&mut h, "Restore Default (Ctrl+N)");
    assert!(!saved().contains("new-note") && !saved().contains("new-folder"));
    // Tab is a valid key here, and the result works outside the dialog.
    click(&mut h, "Shortcut for Command Palette: Ctrl+P");
    key(&mut h, Modifiers::ALT, Key::Tab);
    assert!(saved().contains("\"palette\": \"Alt+Tab\""));
    key(&mut h, Modifiers::NONE, Key::Escape);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::J);
    let made: Vec<_> = std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(h.query_all_by_label("Appearance").count(), 0, "the dialog closed");
    assert!(d.path().join("Canvas.canvas").exists(), "{made:?}");
}

/// Obsidian colour themes: bundled ones, ones installed in the vault, and glass left alone.
#[test]
fn colour_themes() {
    let d = vault();
    let css = d.path().join(".obsidian/themes/Mine");
    std::fs::create_dir_all(&css).unwrap();
    std::fs::write(css.join("theme.css"), ".theme-light { --background-primary: #fdf6e3; --text-normal: #333; --interactive-accent: #b58900 }").unwrap();
    std::fs::create_dir_all(d.path().join(".obsidian/themes/Odd")).unwrap();
    std::fs::write(d.path().join(".obsidian/themes/Odd/theme.css"), "body { color: red }").unwrap();
    let mut h = app(d.path());
    let saved = || std::fs::read_to_string(d.path().join(".obsidium/settings.json")).unwrap();
    let bg = |h: &H| h.ctx.global_style().visuals.panel_fill;
    click(&mut h, "Home");
    let standard = bg(&h);
    cmd(&mut h, "settings");
    click(&mut h, "Browse…");
    shot(&mut h, "themes");
    // A light-only theme brings the light appearance.
    click(&mut h, "Mine colour theme");
    assert_eq!(bg(&h), egui::Color32::from_rgb(0xfd, 0xf6, 0xe3));
    assert!(saved().contains("\"palette\": \"vault:Mine\"") && saved().contains("\"theme\": \"light\""));
    shot(&mut h, "themes-light");
    key(&mut h, Modifiers::NONE, Key::Escape);
    // Opening the browser puts the cursor in its search field.
    cmd(&mut h, "themes");
    write(&mut h, "nord");
    h.run_steps(2);
    click(&mut h, "Dark");
    click(&mut h, "Nord colour theme");
    assert_eq!(bg(&h), egui::Color32::from_rgb(0x2e, 0x34, 0x40));
    shot(&mut h, "themes-search");
    key(&mut h, Modifiers::NONE, Key::Escape);
    shot(&mut h, "nord");
    // Kept after a restart, ignored by glass, back when glass goes.
    save(&mut h);
    drop(h);
    let mut h = app(d.path());
    assert_eq!(bg(&h), egui::Color32::from_rgb(0x2e, 0x34, 0x40));
    cmd(&mut h, "toggle-glass");
    assert_ne!(bg(&h), egui::Color32::from_rgb(0x2e, 0x34, 0x40));
    cmd(&mut h, "themes");
    assert_eq!(h.query_all_by_label("Colour Themes").count(), 0);
    cmd(&mut h, "toggle-glass");
    assert_eq!(bg(&h), egui::Color32::from_rgb(0x2e, 0x34, 0x40));
    cmd(&mut h, "themes");
    click(&mut h, "Standard colour theme");
    assert_eq!(bg(&h), standard);
}

/// Without a vault the app greets with its icon and a way to choose one.
#[test]
fn welcome() {
    let mut h: H = Harness::builder().with_size([1280.0, 800.0]).with_max_steps(8).wgpu_setup(gpu()).build_ui_state(
        |ui, s: &mut Option<App>| s.get_or_insert_with(|| App::new(ui.ctx(), None, false)).draw(ui),
        None,
    );
    h.run_steps(8);
    h.get_by_label("Welcome to Obsidium");
    h.get_by_label("Choose a Folder");
    shot(&mut h, "welcome");
}

/// A change of appearance in the middle of a frame rebuilds the font texture on the next one;
/// notes laid out in between must not keep using the old one.
#[test]
fn text_survives_a_new_font_texture() {
    let d = vault();
    std::fs::create_dir_all(d.path().join(".obsidium")).unwrap();
    std::fs::write(d.path().join(".obsidium/settings.json"), r#"{"theme":"light"}"#).unwrap();
    std::fs::write(d.path().join(".obsidium/workspace.json"), r#"{"panes":[["Home.md"]],"active":[0],"focus":0}"#).unwrap();
    let root = d.path().to_path_buf();
    // The vault, and with it the light appearance, is loaded inside the first frame.
    let mut h: H = Harness::builder().with_size([1280.0, 800.0]).with_max_steps(8).wgpu_setup(gpu()).build_ui_state(
        move |ui, s: &mut Option<App>| s.get_or_insert_with(|| App::new(ui.ctx(), Some(root.clone()), false)).draw(ui),
        None,
    );
    h.run_steps(4);
    let i = h.render().unwrap();
    // The middle of the editor, where the note's paragraphs are.
    let ink = (350..950).flat_map(|x| (120..600).map(move |y| (x, y))).filter(|(x, y)| i.get_pixel(*x, *y).0[0] < 110).count();
    assert!(ink > 2000, "only {ink} dark pixels of text");
}

#[test]
fn completion_only_while_typing() {
    let d = vault();
    let mut h = app(d.path());
    cmd(&mut h, "new-note");
    write(&mut h, "[[Ideas]] a");
    key(&mut h, Modifiers::NONE, Key::Enter);
    write(&mut h, "bbbb");
    // Crossing a link with the arrows must not open the list, which would take them.
    key(&mut h, Modifiers::NONE, Key::ArrowUp);
    key(&mut h, Modifiers::NONE, Key::ArrowDown);
    write(&mut h, "z");
    assert!(text(&mut h, "Untitled.md").starts_with("[[Ideas]] a\n"));

    // Completing inside a link replaces all of it.
    cmd(&mut h, "new-note");
    write(&mut h, "[[Ideas]]");
    for _ in 0..4 {
        key(&mut h, Modifiers::NONE, Key::ArrowLeft);
    }
    write(&mut h, "a");
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(text(&mut h, "Untitled 1.md"), "[[Ideas]]");
}

#[test]
fn typing_with_find_open() {
    let d = vault();
    std::fs::write(d.path().join("Accents.md"), "é").unwrap();
    let mut h = app(d.path());
    click(&mut h, "Accents");
    cmd(&mut h, "find");
    write(&mut h, "é");
    cmd(&mut h, "bold");
    key(&mut h, Modifiers::COMMAND, Key::Home);
    write(&mut h, "a");
    assert!(text(&mut h, "Accents.md").starts_with('a'));
}

#[test]
fn saves_without_history() {
    let d = vault();
    std::fs::create_dir_all(d.path().join(".obsidium")).unwrap();
    std::fs::write(d.path().join(".obsidium/history"), "not a folder").unwrap();
    let mut h = app(d.path());
    click(&mut h, "Home");
    cmd(&mut h, "bold");
    save(&mut h);
}
