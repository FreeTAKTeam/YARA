//! About (`AboutPage.vue`): brand, app info, Reticulum status, own addresses and credits.

use crate::controllers::{ABOUT, choose, pick, text as field};
use crate::rem::{self, Btn, tone};
use crate::{Req, Ui};
use rune::{El, Link, Span, col, rich, row, text};
use rune_kit::Kit;
use serde_json::Value as Json;

pub const RELEASES: &str = "https://github.com/FreeTAKTeam/YARA/releases";

#[derive(Default)]
pub struct State {
    /// The last URL or folder handed to the system opener (tests read it instead of spawning).
    pub opened: Option<String>,
}

/// Loads app info and config once per visit; failures leave their panels hidden.
pub fn enter(s: &mut Ui) {
    s.fetch(Req::get("/api/v1/app/info"), |s, r| {
        if let Some(j) = r.json() {
            s.app_info = Some(j["app_info"].clone());
        }
    });
    s.load_config();
}

/// Opens a URL or folder in the system's default handler.
pub fn open(s: &mut Ui, target: &str) {
    s.about.opened = Some(target.to_owned());
    #[cfg(not(test))]
    {
        use std::process::Command;
        let r = if cfg!(target_os = "windows") {
            Command::new("cmd").args(["/C", "start", "", target]).spawn()
        } else if cfg!(target_os = "macos") {
            Command::new("open").arg(target).spawn()
        } else {
            Command::new("xdg-open").arg(target).spawn()
        };
        if r.is_err() {
            s.alert(format!("Could not open {target}"));
        }
    }
}

/// "Show in Folder": the folder that holds `path`.
fn show_in_folder(s: &mut Ui, path: &str) {
    let dir = std::path::Path::new(path).parent().map_or(path.to_owned(), |p| p.display().to_string());
    open(s, &dir);
}

/// `formatBytes` from Utils.js: base 1024, no decimals.
pub fn format_bytes(bytes: f64) -> String {
    const UNITS: [&str; 9] = ["Bytes", "KB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"];
    if bytes <= 0.0 {
        return "0 Bytes".into();
    }
    let i = (bytes.ln() / 1024f64.ln()).floor().clamp(0.0, 8.0) as i32;
    format!("{} {}", (bytes / 1024f64.powi(i)).round(), UNITS[i as usize])
}

fn str_of(v: &Json) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn value(s: impl Into<String>) -> El {
    text(s).font(rem::body(13.6)).color(tone::muted()).wrap()
}

fn mono(s: String) -> El {
    text(s).font(rem::mono(13.0)).color(tone::mono()).wrap()
}

/// One card row: label over value, with an optional control on the right.
fn line(name: &str, v: El, control: Option<El>) -> El {
    let r = row().w_full().gap(12.0).center_y().child(col().grow(1.0).shrink().child(rem::field(name, v)));
    match control {
        Some(c) => r.child(c).pr(12.0),
        None => r,
    }
}

fn rows_card(key: &str, rows: Vec<El>) -> El {
    let mut c = rem::card(key, false).padding(0.0).w_full();
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            c = c.child(rem::divider());
        }
        c = c.child(r);
    }
    c
}

fn section(key: &str, title: &str, rows: Vec<El>) -> El {
    rem::panel(key).w_full().gap(12.0).child(rem::heading(title)).child(rows_card(&format!("{key}-card"), rows))
}

/// A paragraph whose `Some(url)` parts are links that open in the system browser.
fn para(parts: &[(&str, Option<&str>)]) -> El {
    let (mut all, mut spans, mut links) = (String::new(), Vec::new(), Vec::new());
    for (t, url) in parts {
        let start = all.len();
        all.push_str(t);
        if let Some(u) = url {
            spans.push(Span::new(start, all.len()).color(tone::accent()));
            links.push(Link::new(start..all.len(), *u).href(*u));
        }
    }
    let mut e = rich(all, spans).font(rem::body(14.0)).color(tone::muted());
    for l in links {
        e = e.link(l);
    }
    // on_link hands over the link's url, so the gesture is built per click with `pick`.
    e.on_link(|s: &mut Ui, url: &str, _| pick(&ABOUT, "open_link", "url", url)(s))
}

fn brand() -> El {
    rem::panel("about-brand").w_full().child(
        row().w_full().flex_wrap().gap(16.0).center_y().child(rem::logo(72.0)).child(
            col()
                .grow(1.0)
                .min_w(256.0)
                .gap(4.0)
                .child(rem::eyebrow("Yet Another Reticulum Application"))
                .child(text("YARA").font(rem::ui(38.4, 700.0)).color(tone::strong()).role("heading"))
                .child(rem::muted("A superfast, lightweight Reticulum chat client.")),
        ),
    )
}

fn app_info(info: &Json) -> El {
    let config = str_of(&info["reticulum_config_path"]);
    let db = str_of(&info["database_path"]);
    let mut rows = vec![
        line("Versions", value(format!("LXMF-rs v{}", str_of(&info["lxmf_version"]))), Some(rem::btn("Check for Updates", Btn::Plain, true, choose(&ABOUT, "check_updates", None)))),
        line("Reticulum Config Path", mono(config.clone()), (!config.is_empty()).then(|| rem::btn("Show in Folder", Btn::Plain, true, pick(&ABOUT, "show_in_folder", "path", config.clone())))),
    ];
    if !db.is_empty() {
        let size = format_bytes(info["database_file_size"].as_f64().unwrap_or(0.0));
        rows.push(line("Database Path", mono(db.clone()), Some(rem::btn("Show in Folder", Btn::Plain, true, pick(&ABOUT, "show_in_folder", "path", db.clone())))));
        rows.push(line("Database File Size", value(size), None));
    }
    section("about-info", "App info", rows)
}

fn status(info: &Json) -> El {
    let flag = |k: &str| info[k].as_bool().unwrap_or(false);
    let (shared, transport) = (flag("is_connected_to_shared_instance"), flag("is_transport_enabled"));
    let instance = if shared { ("Connected to Shared Instance", tone::warning()) } else { ("Running as Standalone Instance", tone::ok()) };
    let mode = if transport { ("Transport Enabled", tone::ok()) } else { ("Transport Disabled", tone::warning()) };
    section(
        "about-status",
        "Reticulum status",
        vec![line("Instance Mode", value(instance.0).color(instance.1), None), line("Transport Mode", value(mode.0).color(mode.1), None)],
    )
}

fn addresses(s: &Ui) -> El {
    let v = |k: &str| value(str_of(s.cfg(k)));
    section(
        "about-addresses",
        "My addresses",
        vec![
            line("Identity Hash", v("identity_hash"), None),
            line("LXMF Address", v("lxmf_address_hash"), None),
            line("LXMF Propagation Node Address", v("lxmf_local_propagation_node_address_hash"), None),
            line("Audio Call Address", v("audio_call_address_hash"), None),
        ],
    )
}

fn credits() -> El {
    rem::panel("about-credits")
        .w_full()
        .gap(8.0)
        .child(rem::eyebrow("Credits"))
        .child(rem::heading("Built on open work"))
        .child(para(&[
            ("YARA is derived from ", None),
            ("Reticulum MeshChat", Some("https://github.com/liamcottle/reticulum-meshchat")),
            (" by ", None),
            ("Liam Cottle", Some("https://liamcottle.com")),
            (", and stays compatible with its REST/WebSocket API and interface behaviour.", None),
        ]))
        .child(para(&[
            ("Runs on ", None),
            ("Reticulum", Some("https://reticulum.network")),
            (" and LXMF by Mark Qvist, through the FreeTAKTeam Rust implementations reticulum-rs and LXMF-rs.", None),
        ]))
        .child(text("Reticulum MeshChat © Liam Cottle, MIT License. Original copyright and license notices are retained in the source.").font(rem::body(13.1)).color(tone::muted()).wrap())
}

pub fn view(s: &Ui, _k: &Kit) -> El {
    let mut page = col().w_full().max_w(820.0).self_center().gap(16.0).child(brand());
    if let Some(info) = &s.app_info {
        page = page.child(app_info(info)).child(status(info));
    }
    if s.config.is_some() {
        page = page.child(addresses(s));
    }
    col().key("about").w_full().scroll(rune::ScrollSpec { stick_bottom: false }).grow(1.0).shrink().child(page.child(credits()))
}

/// Recorded answers from the live rust-poc daemon (database path empty, as it is today).
pub fn scene_about(s: &mut Ui) {
    s.go(crate::shell::Screen::About);
    s.answer("/api/v1/app/info", crate::Reply::Ok(serde_json::json!({ "app_info": {
        "backend": "rust-poc", "database_file_size": 0, "database_path": "", "is_connected_to_shared_instance": false,
        "is_transport_enabled": false, "lxmf_version": "0.16.0", "python_version": "not applicable",
        "reticulum_config_path": "/home/user/.yara/config.toml", "rns_version": "0.16.0", "storage_path": "", "version": "0.16.0" } })));
    s.answer("/api/v1/config", crate::Reply::Ok(serde_json::json!({ "config": {
        "display_name": "Anonymous Peer", "identity_hash": "6d1f0b0c3e2a4f5b8c9d0e1f2a3b4c5d", "lxmf_address_hash": "39686bdd05146a8e2f1c3b4d5e6f7a8b",
        "lxmf_local_propagation_node_address_hash": null, "audio_call_address_hash": "" } })));
}

/// AboutClient's actions: hand a URL or folder to the system opener.
pub fn dispatch(s: &mut Ui, a: digitalrust_client_core::controller::Action) {
    match a.name {
        "check_updates" => open(s, RELEASES),
        "show_in_folder" => show_in_folder(s, field(&a, "path")),
        "open_link" => open(s, field(&a, "url")),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reply;
    use rune::{Env, Runtime};
    use serde_json::json;

    fn names(s: Ui) -> Vec<String> {
        let mut rt = Runtime::new(s, crate::view, (1280.0, 800.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        let tree = rt.accessibility_tree();
        tree.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(|l| l.to_string())).collect()
    }

    fn ui() -> Ui {
        let mut s = Ui::new(None, crate::DEFAULT_DAEMON);
        // Drain the start-up requests so the About ones are what's left.
        while let Some((id, _)) = s.waiting().first().cloned() {
            s.land(id, Reply::Failed);
        }
        s
    }

    #[test]
    fn bytes_format_as_the_web_build() {
        assert_eq!(format_bytes(0.0), "0 Bytes");
        assert_eq!(format_bytes(1536.0), "2 KB");
        assert_eq!(format_bytes(1023.0), "1023 Bytes");
        assert_eq!(format_bytes(5.0 * 1024.0 * 1024.0), "5 MB");
    }

    #[test]
    fn shows_loaded_info_and_hides_database_rows_without_a_path() {
        let mut s = ui();
        scene_about(&mut s);
        let n = names(s);
        for want in ["LXMF-rs v0.16.0", "Check for Updates", "Show in Folder", "Running as Standalone Instance", "Transport Disabled", "39686bdd05146a8e2f1c3b4d5e6f7a8b", "Reticulum MeshChat", "Liam Cottle"] {
            assert!(n.iter().any(|l| l.contains(want)), "missing {want}: {n:?}");
        }
        assert!(!n.iter().any(|l| l.contains("Database")), "{n:?}");
    }

    #[test]
    fn database_rows_and_failed_loads() {
        let mut s = ui();
        s.go(crate::shell::Screen::About);
        s.answer("/api/v1/app/info", Reply::Ok(json!({ "app_info": { "lxmf_version": "1", "reticulum_config_path": "/a/b/config", "database_path": "/a/db.sqlite", "database_file_size": 1536, "is_connected_to_shared_instance": true, "is_transport_enabled": true } })));
        s.answer("/api/v1/config", Reply::Failed);
        let n = names(s);
        for want in ["/a/db.sqlite", "2 KB", "Connected to Shared Instance", "Transport Enabled"] {
            assert!(n.iter().any(|l| l.contains(want)), "missing {want}: {n:?}");
        }
        assert!(!n.iter().any(|l| l == "My addresses"), "config failed, so no addresses: {n:?}");
    }

    #[test]
    fn opens_releases_and_the_containing_folder() {
        let mut s = ui();
        pick(&ABOUT, "show_in_folder", "path", "/a/b/config.toml")(&mut s);
        assert_eq!(s.about.opened.as_deref(), Some("/a/b"));
        pick(&ABOUT, "open_link", "url", "https://reticulum.network")(&mut s);
        assert_eq!(s.about.opened.as_deref(), Some("https://reticulum.network"));
        pick(&ABOUT, "show_in_folder", "path", "")(&mut s);
        assert_eq!(s.about.opened.as_deref(), Some("https://reticulum.network"), "an empty path is refused");
    }

    #[test]
    fn clicking_check_for_updates_raises_the_action() {
        let mut s = ui();
        scene_about(&mut s);
        let mut rt = Runtime::new(s, crate::view, (1280.0, 800.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        let e = rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Check for Updates")).expect("button rendered");
        let [x, y, w, h] = e.rect;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(cx, cy);
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.last_action, Some(("AboutClient", "check_updates")));
        assert_eq!(rt.state.about.opened.as_deref(), Some(RELEASES));
    }
}
