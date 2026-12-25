//! Large vault: `cargo test --release --test performance -- --ignored --nocapture`
use std::time::Instant;
use obsidianrust::core::{search::Query, vault::Vault};
use obsidianrust::ui::app::App;

#[test]
#[ignore = "manual measurement"]
fn vault_with_5000_notes() {
    let d = tempfile::tempdir().unwrap();
    let words = ["water", "stone", "path", "rain", "map", "ink", "paper", "north"];
    for i in 0..5000usize {
        let mut t = format!("# Note {i}\n[[Note {}]] [[Note {}]] #t{}\n", (i * 7) % 5000, i / 10, i % 40);
        for k in 0..60 {
            t += &format!("{} {} **{}** and `{}` note {}.\n", words[k % 8], words[(k + i) % 8], words[(k * 3) % 8], k, k);
        }
        std::fs::create_dir_all(d.path().join(format!("c{}", i % 20))).unwrap();
        std::fs::write(d.path().join(format!("c{}/Note {i}.md", i % 20)), t).unwrap();
    }
    let time = |n: &str, f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        println!("{n:<28}{:>8.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    };
    let mut v = None;
    time("open", &mut || v = Some(Vault::open(d.path()).unwrap()));
    let mut v = v.unwrap();
    time("rescan, no changes", &mut || assert!(v.refresh().is_empty()));
    time("save one note", &mut || v.write("c0/Note 0.md", "x").unwrap());
    time("search", &mut || assert!(!Query::parse("rain -zzz").unwrap().run(&v, 300).is_empty()));
    time("unlinked mentions", &mut || drop(v.unlinked("c1/Note 1.md")));
    let root = d.path().to_path_buf();
    let mut h = egui_kittest::Harness::builder().with_size([1280.0, 800.0]).build_ui_state(
        move |ui, s: &mut Option<App>| {
            s.get_or_insert_with(|| App::new(ui.ctx(), Some(root.clone()), false)).draw(ui);
        },
        None,
    );
    h.run_steps(3);
    time("plain frame (x20)", &mut || h.run_steps(20));
    let ctx = h.ctx.clone();
    h.state_mut().as_mut().unwrap().run(&ctx, "graph");
    h.run_steps(2);
    time("graph frame (x20)", &mut || h.run_steps(20));
}
