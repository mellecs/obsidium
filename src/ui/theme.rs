use crate::core::config::Settings;
use crate::core::palette::{Palette, luminance};
use crate::core::vault::DIR;
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, Visuals, vec2};
use std::path::Path;
use std::sync::Arc;

const BOLD: &str = "semibold";
const MEDIUM: &str = "medium";

/// Roles, not raw colours. `accent` means "interactive" everywhere and nothing else.
#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub dark: bool,
    pub glass: bool,
    /// Content surface.
    pub bg: Color32,
    /// Sidebar, inspector and toolbar.
    pub panel: Color32,
    /// Floating surfaces: menus, palette, dialogs.
    pub float: Color32,
    /// Control and selection fill.
    pub raised: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Accent for text and icons.
    pub accent: Color32,
    /// Accent behind white text.
    pub accent_fill: Color32,
    pub link: Color32,
    pub mark: Color32,
    pub danger: Color32,
}

const fn c(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

impl Theme {
    pub fn dark() -> Self {
        Theme {
            dark: true,
            glass: false,
            bg: c(0x1B1E1F),
            panel: c(0x232728),
            float: c(0x2A2F30),
            raised: c(0x343A3B),
            border: c(0x383E40),
            text: c(0xE9ECEC),
            muted: c(0xA3ABAD),
            accent: c(0x5CCBB9),
            accent_fill: c(0x137A6D),
            link: c(0x5CCBB9),
            mark: c(0x5E5320),
            danger: c(0xFF8A80),
        }
    }
    pub fn light() -> Self {
        Theme {
            dark: false,
            glass: false,
            bg: c(0xFFFFFF),
            panel: c(0xF3F5F5),
            float: c(0xFFFFFF),
            raised: c(0xE5E9E9),
            border: c(0xDDE2E2),
            text: c(0x1B1F20),
            muted: c(0x596264),
            accent: c(0x0B6E63),
            accent_fill: c(0x0B7468),
            link: c(0x0B6E63),
            mark: c(0xFFEFA6),
            danger: c(0xB3261E),
        }
    }

    /// Colours of an Obsidian theme on top of the standard ones.
    pub fn from_palette(p: &Palette) -> Self {
        let f = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        let dark = luminance(p.bg.map(|v| v as f32 / 255.0)) < 0.18;
        let base = if dark { Self::dark() } else { Self::light() };
        let accent = p.accent.map_or(base.accent, f);
        Theme {
            bg: f(p.bg),
            panel: f(p.panel),
            float: f(p.float),
            raised: f(p.raised),
            border: f(p.border),
            text: f(p.text),
            muted: f(p.muted),
            accent,
            accent_fill: p.accent_fill.map_or(base.accent_fill, f),
            link: p.link.map_or(accent, f),
            mark: p.mark.map_or(base.mark, f),
            danger: p.danger.map_or(base.danger, f),
            ..base
        }
    }

    /// "system", "light", "dark" or `.obsidianrust/themes/<name>.json`:
    /// `{"base":"dark","bg":"#101010","accent":"#ff8800"}`
    pub fn load(ctx: &egui::Context, root: Option<&Path>, name: &str) -> Self {
        match name {
            "light" => return Self::light(),
            "dark" => return Self::dark(),
            "system" => return if system_dark(ctx) { Self::dark() } else { Self::light() },
            _ => {}
        }
        let json = root
            .filter(|_| !name.contains(['/', '\\']))
            .and_then(|r| std::fs::read_to_string(r.join(DIR).join("themes").join(format!("{name}.json"))).ok())
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let Some(j) = json else { return Self::dark() };
        let mut t = if j["base"] == "light" { Self::light() } else { Self::dark() };
        for (k, slot) in [
            ("bg", &mut t.bg),
            ("panel", &mut t.panel),
            ("float", &mut t.float),
            ("raised", &mut t.raised),
            ("border", &mut t.border),
            ("text", &mut t.text),
            ("muted", &mut t.muted),
            ("accent", &mut t.accent),
            ("accent_fill", &mut t.accent_fill),
            ("link", &mut t.link),
            ("mark", &mut t.mark),
            ("danger", &mut t.danger),
        ] {
            if let Some(col) = j[k].as_str().and_then(|s| Color32::from_hex(s).ok()) {
                *slot = col;
            }
        }
        t
    }

    /// The same theme with surfaces that let the backdrop through.
    pub fn into_glass(self, g: &super::glass::GlassTheme) -> Self {
        let [on_dark, on_light, accent_fill, float] = g.accents.map(c);
        let (white, black) = (Color32::from_white_alpha, Color32::from_black_alpha);
        let base = Theme { glass: true, accent_fill, ..self };
        if base.dark {
            Theme { bg: black(88), panel: white(10), raised: white(26), border: white(34), muted: c(0xC6CDCE), accent: on_dark, link: on_dark, float, danger: c(0xFFB0A8), ..base }
        } else {
            Theme { bg: white(168), panel: white(96), raised: black(18), border: black(30), muted: c(0x444C4E), accent: on_light, link: on_light, danger: c(0x97160F), ..base }
        }
    }

    /// Colours on the way from `self` to `to`; everything else is already `to`.
    pub fn blend(&self, to: &Self, k: f32) -> Self {
        let f = |a: Color32, b: Color32| a.lerp_to_gamma(b, k);
        Theme {
            dark: to.dark,
            glass: to.glass,
            bg: f(self.bg, to.bg),
            panel: f(self.panel, to.panel),
            float: f(self.float, to.float),
            raised: f(self.raised, to.raised),
            border: f(self.border, to.border),
            text: f(self.text, to.text),
            muted: f(self.muted, to.muted),
            accent: f(self.accent, to.accent),
            accent_fill: f(self.accent_fill, to.accent_fill),
            link: f(self.link, to.link),
            mark: f(self.mark, to.mark),
            danger: f(self.danger, to.danger),
        }
    }

    /// Custom themes found in the vault.
    pub fn custom(root: Option<&Path>) -> Vec<String> {
        let dir = root.map(|r| r.join(DIR).join("themes"));
        let mut v: Vec<String> = dir
            .and_then(|d| std::fs::read_dir(d).ok())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter_map(|p| p.file_stem()?.to_str().map(String::from))
            .collect();
        v.sort();
        v
    }

    /// Canvas and callout colour: "1".."6" or hexadecimal.
    pub fn named(&self, s: &str) -> Color32 {
        match s {
            "1" => c(0xDB5A52),
            "2" => c(0xDB8A3C),
            "3" => c(0xC9A42E),
            "4" => c(0x4BA36A),
            "5" => c(0x3D98C4),
            "6" => c(0xB06AB3),
            h => Color32::from_hex(h).unwrap_or(self.muted),
        }
    }

    pub fn shadow(&self) -> Shadow {
        Shadow { offset: [0, 10], blur: 32, spread: 0, color: Color32::from_black_alpha(if self.dark { 120 } else { 44 }) }
    }

    pub fn apply(&self, ctx: &egui::Context, animate: bool) {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        v.override_text_color = Some(self.text);
        v.panel_fill = self.bg;
        v.window_fill = self.float;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.window_corner_radius = CornerRadius::same(14);
        v.menu_corner_radius = CornerRadius::same(12);
        v.window_shadow = self.shadow();
        v.popup_shadow = self.shadow();
        v.extreme_bg_color = self.raised;
        v.faint_bg_color = self.panel;
        v.hyperlink_color = self.link;
        v.selection.bg_fill = self.accent.gamma_multiply(0.28);
        v.selection.stroke = Stroke::new(1.5, self.accent);
        v.text_cursor.stroke = Stroke::new(2.0, self.accent);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        for (w, fill) in [
            (&mut v.widgets.inactive, self.raised),
            (&mut v.widgets.hovered, self.border),
            (&mut v.widgets.active, self.border),
            (&mut v.widgets.open, self.border),
        ] {
            w.corner_radius = CornerRadius::same(9);
            w.weak_bg_fill = fill;
            w.bg_fill = fill;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.5, self.text);
            w.expansion = 0.0;
        }
        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
        ctx.set_visuals(v);
        ctx.all_styles_mut(|s| {
            s.spacing.item_spacing = vec2(8.0, 6.0);
            s.spacing.button_padding = vec2(11.0, 5.0);
            s.spacing.interact_size.y = 28.0;
            s.spacing.menu_margin = egui::Margin::same(6);
            s.spacing.scroll = egui::style::ScrollStyle::floating();
            s.animation_time = if animate { 0.18 } else { 0.0 };
            for (k, z) in [
                (egui::TextStyle::Body, 13.0),
                (egui::TextStyle::Button, 13.0),
                (egui::TextStyle::Small, 11.5),
                (egui::TextStyle::Heading, 20.0),
            ] {
                s.text_styles.insert(k, FontId::proportional(z));
            }
        });
    }
}

/// egui only knows the system appearance on some platforms; GNOME exposes it through gsettings.
fn system_dark(ctx: &egui::Context) -> bool {
    if let Some(t) = ctx.system_theme() {
        return t == egui::Theme::Dark;
    }
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("dark"))
}

fn system_font(pattern: &str) -> Option<FontData> {
    let out = std::process::Command::new("fc-match").args(["-f", "%{file}", "--", pattern]).output().ok()?;
    let path = String::from_utf8(out.stdout).ok()?;
    let ext = crate::core::ext(&path);
    if !["ttf", "otf", "ttc"].contains(&ext.as_str()) {
        return None;
    }
    std::fs::read(path).ok().map(FontData::from_owned)
}

/// Bundled Inter, or a system family through fontconfig; egui's fonts stay as fallback.
pub fn install_fonts(ctx: &egui::Context, s: &Settings) {
    let mut f = FontDefinitions::default();
    let mut tail = f.families[&FontFamily::Proportional].clone();
    if let Some(d) = system_font("DejaVu Sans") {
        f.font_data.insert("symbols".into(), Arc::new(d));
        tail.push("symbols".into());
        f.families.get_mut(&FontFamily::Monospace).unwrap().push("symbols".into());
    }
    let inter: [&'static [u8]; 3] = [
        include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
        include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    ];
    let named = |n: &str| FontFamily::Name(n.into());
    for ((family, weight), bytes) in
        [(FontFamily::Proportional, 80), (named(MEDIUM), 100), (named(BOLD), 180)].into_iter().zip(inter)
    {
        let mut list = vec![];
        let own = s.font.trim();
        if !own.is_empty()
            && let Some(d) = system_font(&format!("{own}:weight={weight}:slant=0"))
        {
            f.font_data.insert(format!("own{weight}"), Arc::new(d));
            list.push(format!("own{weight}"));
        }
        f.font_data.insert(format!("inter{weight}"), Arc::new(FontData::from_static(bytes)));
        list.push(format!("inter{weight}"));
        list.extend(tail.clone());
        f.families.insert(family, list);
    }
    let icons: [(&str, &'static [u8]); 2] = [
        (super::icons::OUTLINE, include_bytes!("../../assets/fonts/Phosphor.ttf")),
        (super::icons::FILLED, include_bytes!("../../assets/fonts/Phosphor-Fill.ttf")),
    ];
    for (n, bytes) in icons {
        f.font_data.insert(n.into(), Arc::new(FontData::from_static(bytes)));
        f.families.insert(named(n), vec![n.into()]);
    }
    ctx.set_fonts(f);
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}

pub fn heading_size(level: u8, base: f32) -> f32 {
    base * [1.75, 1.4, 1.22, 1.1, 1.0, 1.0][(level.clamp(1, 6) - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Glass has no fixed background: try the worst backdrops its limits allow.
    #[test]
    fn glass_contrast() {
        use crate::ui::glass::limit;
        let over = |top: Color32, under: Color32| {
            let k = 1.0 - top.a() as f32 / 255.0;
            let f = |a: u8, b: u8| (a as f32 + b as f32 * k).round().min(255.0) as u8;
            Color32::from_rgb(f(top.r(), under.r()), f(top.g(), under.g()), f(top.b(), under.b()))
        };
        let gamma = |v: f32| ((if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8;
        let all = crate::ui::glass::THEMES.iter().flat_map(|g| [Theme::light().into_glass(g), Theme::dark().into_glass(g)].map(|t| (g.id, t)));
        for (id, t) in all {
            assert!(contrast(Color32::WHITE, t.accent_fill) >= 4.5, "{id}: accent fill");
            for (n, fg) in [("text", t.text), ("muted", t.muted), ("accent", t.accent), ("danger", t.danger)] {
                for bg in [t.float, over(t.raised, t.float)] {
                    assert!(contrast(fg, bg) >= 4.5, "{id} dark={}: {n} on float {:.2}", t.dark, contrast(fg, bg));
                }
            }
            for i in 0..125 {
                let raw = [i / 25, i / 5 % 5, i % 5].map(|v| v as f32 / 4.0);
                let [r, g, b] = limit(raw, t.dark).map(gamma);
                let back = Color32::from_rgb(r, g, b);
                for (m, s) in [("backdrop", back), ("bg", over(t.bg, back)), ("panel", over(t.panel, back))] {
                    for (n, fg) in [("text", t.text), ("muted", t.muted), ("accent", t.accent)] {
                        for (o, bg) in [("plain", s), ("raised", over(t.raised, s))] {
                            let k = contrast(fg, bg);
                            assert!(k >= 4.5, "{id} dark={} {n} on {o} {m} over {raw:?}: {k:.2}", t.dark);
                        }
                    }
                }
            }
        }
    }

    /// WCAG AA for every text role on every surface it appears on.
    #[test]
    fn text_contrast() {
        for t in [Theme::light(), Theme::dark()] {
            for (n, fg) in [("text", t.text), ("muted", t.muted), ("accent", t.accent), ("danger", t.danger)] {
                for (m, bg) in [("bg", t.bg), ("panel", t.panel), ("float", t.float), ("raised", t.raised)] {
                    let k = contrast(fg, bg);
                    assert!(k >= 4.5, "dark={} {n} on {m}: {k:.2}", t.dark);
                }
            }
            assert!(contrast(Color32::WHITE, t.accent_fill) >= 4.5);
            assert!(contrast(t.text, t.mark) >= 4.5);
        }
    }
}
