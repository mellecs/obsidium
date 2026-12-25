//! Motion helpers. Everything is short, can be interrupted, and stops when animations are off
//! (egui's `animation_time` is zero then).
use eframe::egui::{Context, Id, Ui, emath::easing};

pub fn on(ctx: &Context) -> bool {
    ctx.global_style().animation_time > 0.0
}

/// GNOME's "reduce motion" switch, read once.
pub fn allowed_by_system() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let out = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "enable-animations"]).output();
        !out.is_ok_and(|o| o.stdout.starts_with(b"false"))
    })
}

/// 0..1 following `target`, fast at first.
pub fn ease(ctx: &Context, id: Id, target: bool, secs: f32) -> f32 {
    let secs = if on(ctx) { secs } else { 0.0 };
    ctx.animate_bool_with_time_and_easing(id, target, secs, easing::cubic_out).clamp(0.0, 1.0)
}

/// Values that glide to a moving target; retargeting midway keeps them continuous.
pub fn glide<const N: usize>(ctx: &Context, id: Id, target: [f32; N], close: f32) -> [f32; N] {
    let now = ctx.input(|i| i.stable_dt.min(0.1));
    let old = ctx.data(|d| d.get_temp::<[f32; N]>(id)).unwrap_or(target);
    let k = if on(ctx) { 1.0 - (-20.0 * now).exp() } else { 1.0 };
    let mut v: [f32; N] = std::array::from_fn(|i| old[i] + (target[i] - old[i]) * k);
    if (0..N).all(|i| (v[i] - target[i]).abs() < close) {
        v = target;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, v));
    v
}

/// 0..1 since the moment `start` (in egui time).
pub fn since(ctx: &Context, start: f64, secs: f32) -> f32 {
    if !on(ctx) {
        return 1.0;
    }
    let k = ((ctx.input(|i| i.time) - start) as f32 / secs).clamp(0.0, 1.0);
    if k < 1.0 {
        ctx.request_repaint();
    }
    easing::cubic_out(k)
}

/// Fades the rest of `ui` in whenever `key` changes, but not the first time.
pub fn enter(ui: &mut Ui, id: Id, key: u64) {
    let now = ui.input(|i| i.time);
    let (old, start) = ui.data(|d| d.get_temp::<(u64, f64)>(id)).unwrap_or((key, f64::NEG_INFINITY));
    let start = if old == key { start } else { now };
    ui.data_mut(|d| d.insert_temp(id, (key, start)));
    let k = since(ui.ctx(), start, 0.2);
    ui.multiply_opacity(k);
}
