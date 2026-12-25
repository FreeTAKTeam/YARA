//! Settings hub (Interfaces / Propagation tabs), the Interfaces screen, its Transport panel and the
//! Import Interfaces dialog, as `NetworkSettingsPage`, `InterfacesPage` and `ImportInterfacesModal`.

use crate::daemon::{Reply, Req};
use crate::rem::{self, Btn, icons, tone};
use crate::shell::Screen;
use crate::Ui;
use crate::controllers::{INTERFACES, SHELL, choose, entity, on, pick, text as field};
use digitalrust_client_core::controller::Action;
use rune::{El, Icon, LiveRegion, col, icon, row, text};
use rune_kit::{Checkbox, Dialog, Kit, Menu, MenuItem};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

pub static CHEVRON: Icon = Icon::svg(
    "chevron",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="2" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="m8.25 4.5 7.5 7.5-7.5 7.5"/></svg>"#,
);
static SHIELD: Icon = Icon::svg(
    "shield",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M9 12.75 11.25 15 15 9.75m-3-7.036A11.959 11.959 0 0 1 3.598 6 11.99 11.99 0 0 0 3 9.749c0 5.592 3.824 10.29 9 11.623 5.176-1.332 9-6.03 9-11.622 0-1.31-.21-2.571-.598-3.751h-.152c-3.196 0-6.1-1.248-8.25-3.285Z"/></svg>"#,
);

#[derive(Default)]
pub struct State {
    /// Saved interfaces by name; None until the first load lands.
    pub interfaces: Option<serde_json::Map<String, Json>>,
    /// The last list load's failure, cleared by the next success.
    pub error: Option<String>,
    list_gen: u64,
    /// Interface stats by interface name, normalised as `InterfacesPage` does.
    pub stats: BTreeMap<String, Json>,
    stats_busy: bool,
    stats_at: f64,
    pub transport: bool,
    /// `GET /reticulum/discovered-interfaces`: None while loading, Err with its message on failure.
    pub discovery: Option<Result<Json, String>>,
    disc_gen: u64,
    pub discovered_open: bool,
    /// The panel's last result: (text, is_error).
    pub message: Option<(String, bool)>,
    /// The interface whose ⋮ menu is open.
    pub menu: Option<String>,
    pub import: Option<Import>,
}

#[derive(Default)]
pub struct Import {
    pub file: Option<String>,
    pub config: String,
    pub found: Vec<Json>,
    pub picked: BTreeSet<String>,
    epoch: u64,
}

/// What to say for a failed request; `fallback` when the daemon gave no message.
pub fn err_text(r: &Reply, fallback: &str) -> String {
    match r {
        Reply::Refused(m) => m.clone(),
        Reply::Unreachable => "The daemon is out of reach.".into(),
        Reply::Unsupported | Reply::NotFound => "This daemon does not offer this.".into(),
        Reply::NotAllowed => "The daemon did not allow this.".into(),
        _ => fallback.into(),
    }
}

// ---- formatters (Utils) ----

fn scaled(v: f64, base: f64, units: &[&str], decimals: Option<i32>) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("0 {}", units[0]);
    }
    let i = ((v.abs().ln() / base.ln()).floor() as usize).min(units.len() - 1);
    let x = v / base.powi(i as i32);
    let x = match decimals {
        Some(d) => (x * 10f64.powi(d)).round() / 10f64.powi(d),
        None => (x * 1e9).round() / 1e9,
    };
    format!("{x} {}", units[i])
}

pub fn fmt_bytes(v: f64) -> String {
    scaled(v, 1024.0, &["Bytes", "KB", "MB", "GB", "TB", "PB"], Some(0))
}
pub fn fmt_bps(v: f64) -> String {
    scaled(v, 1000.0, &["bps", "kbps", "Mbps", "Gbps", "Tbps"], Some(0))
}
pub fn fmt_freq(v: f64) -> String {
    scaled(v, 1000.0, &["Hz", "kHz", "MHz", "GHz", "THz"], None)
}

/// A JSON number or numeric string as f64.
pub fn num(j: &Json) -> Option<f64> {
    j.as_f64().or_else(|| j.as_str().and_then(|t| t.trim().parse().ok()))
}

/// A JSON scalar as display text ("" for null).
pub fn txt(j: &Json) -> String {
    match j {
        Json::Null => String::new(),
        Json::String(t) => t.clone(),
        Json::Array(a) => a.iter().map(txt).collect::<Vec<_>>().join(","),
        v => v.to_string(),
    }
}

/// `Utils.formatTimeAgo` for unix seconds (number or numeric string).
pub fn time_ago(t: &Json) -> String {
    // shortcut: ISO date strings are not parsed (the Rust daemon sends unix seconds); parse them if a daemon sends dates.
    let Some(t) = num(t) else { return String::new() };
    let d = (crate::chat::now() as f64 - t.floor()).max(0.0) as u64;
    let ago = |n: u64, w: &str| if n == 1 { format!("1 {w} ago") } else { format!("{n} {w}s ago") };
    match d {
        86400.. => ago(d / 86400, "day"),
        3600.. => ago(d / 3600, "hour"),
        60.. => ago(d / 60, "min"),
        0..=1 => "a second ago".into(),
        _ => format!("{d} seconds ago"),
    }
}

/// `enabled ?? interface_enabled` read as on/yes/true.
pub fn is_enabled(v: &Json) -> bool {
    let e = if v["enabled"].is_null() { &v["interface_enabled"] } else { &v["enabled"] };
    matches!(txt(e).to_lowercase().as_str(), "on" | "yes" | "true")
}

/// `{host}:{port}` for an interface's listen/target address, falling back to daemon-native `host`/`port`.
fn addr(v: &Json, host: &str, port: &str) -> String {
    let h = if v[host].is_null() { &v["host"] } else { &v[host] };
    let p = if v[port].is_null() { &v["port"] } else { &v[port] };
    format!("{}:{}", txt(h), txt(p))
}

/// The muted lines under an interface's name: subtitle and, for UDP/RNode, details.
pub fn describe(v: &Json) -> (String, Vec<String>) {
    let ty = txt(&v["type"]);
    let sub = match ty.as_str() {
        "AutoInterface" => format!("{ty} • Ethernet and WiFi"),
        "TCPClientInterface" | "BackboneClientInterface" => format!("{ty} • {}", addr(v, "target_host", "target_port")),
        "TCPServerInterface" => format!("{ty} • {}", addr(v, "listen_ip", "listen_port")),
        _ => ty.clone(),
    };
    let f = |k: &str| fmt_freq(num(&v[k]).unwrap_or(0.0));
    let details = match ty.as_str() {
        "UDPInterface" => vec![
            format!("Listen: {}:{}", txt(&v["listen_ip"]), txt(&v["listen_port"])),
            format!("Forward: {}:{}", txt(&v["forward_ip"]), txt(&v["forward_port"])),
        ],
        "RNodeInterface" => vec![
            format!("Port: {}", txt(&v["port"])),
            format!("Frequency: {}", f("frequency")),
            format!("Bandwidth: {}", f("bandwidth")),
            format!("Spreading Factor: {}", txt(&v["spreadingfactor"])),
            format!("Coding Rate: {}", txt(&v["codingrate"])),
            format!("Transmit Power: {}dBm", txt(&v["txpower"])),
        ],
        _ => vec![],
    };
    (sub, details)
}

// ---- actions ----

pub fn enter(s: &mut Ui) {
    s.settings.menu = None;
    s.settings.import = None;
    load(s);
    load_stats(s);
    s.fetch(Req::get("/api/v1/config"), |s, r| {
        if let Some(j) = r.json() {
            s.settings.transport = j["config"]["is_transport_enabled"] == true;
        }
    });
    load_discovery(s);
}

/// The 1 s stats poll while the Interfaces screen shows.
pub fn tick(s: &mut Ui) {
    if !s.settings.stats_busy && s.now - s.settings.stats_at >= 1.0 {
        load_stats(s);
    }
}

pub fn load(s: &mut Ui) {
    s.settings.list_gen += 1;
    let g = s.settings.list_gen;
    s.fetch(Req::get("/api/v1/reticulum/interfaces"), move |s, r| {
        if s.settings.list_gen != g {
            return;
        }
        match r.json().map(|j| &j["interfaces"]) {
            Some(Json::Object(m)) => {
                s.settings.interfaces = Some(m.clone());
                s.settings.error = None;
            }
            _ => s.settings.error = Some(err_text(&r, "The daemon could not list its saved interfaces.")),
        }
    });
}

fn load_stats(s: &mut Ui) {
    s.settings.stats_busy = true;
    s.settings.stats_at = s.now;
    s.fetch(Req::get("/api/v1/interface-stats"), |s, r| {
        s.settings.stats_busy = false;
        // Errors are ignored: the last stats stay.
        let Some(list) = r.json().and_then(|j| j["interface_stats"]["interfaces"].as_array()) else { return };
        s.settings.stats = list.iter().filter_map(stat).collect();
    });
}

/// One stats entry keyed by interface name, with status/txb/rxb filled from the TCP runtime.
pub fn stat(e: &Json) -> Option<(String, Json)> {
    let key = [&e["short_name"], &e["interface_name"], &e["name"]].into_iter().find_map(|k| k.as_str())?.to_owned();
    let tcp = &e["settings"]["_runtime"]["tcp"];
    // A TCP server has no stream_status, only its latest client's stream: use that rather than "unavailable".
    let stream = if tcp["stream_status"].is_object() { &tcp["stream_status"] } else { &tcp["listener_status"]["latest_stream_status"] };
    let mut v = e.clone();
    if v["status"].is_null() && stream.is_object() {
        v["status"] = json!(stream["stream_state"] == "connected");
    }
    for (k, sk) in [("txb", "bytes_tx"), ("rxb", "bytes_rx")] {
        if v[k].is_null() {
            v[k] = stream[sk].clone();
        }
    }
    Some((key, v))
}

fn toggle(s: &mut Ui, name: &str, enable: bool) {
    s.settings.menu = None;
    let (path, fail) = if enable { ("enable", "failed to enable interface") } else { ("disable", "failed to disable interface") };
    s.fetch(Req::post(format!("/api/v1/reticulum/interfaces/{path}"), json!({ "name": name })), move |s, r| {
        if !matches!(r, Reply::Ok(_)) {
            s.alert(fail);
        }
        load(s);
    });
}

fn delete(s: &mut Ui, name: String) {
    s.settings.menu = None;
    s.confirm("Are you sure you want to delete this interface? This can not be undone!", move |s| {
        s.fetch(Req::post("/api/v1/reticulum/interfaces/delete", json!({ "name": name })), |s, r| {
            if !matches!(r, Reply::Ok(_)) {
                s.alert("failed to delete interface");
            }
            load(s);
        });
    });
}

/// Export all (`one` None) or one interface: ask where to save, then fetch the text and write it.
fn export(s: &mut Ui, one: Option<String>) {
    s.settings.menu = None;
    let file = one.as_ref().map_or("yara_interfaces.txt".to_owned(), |n| format!("{n}.txt"));
    s.ask_save("Export interfaces", &file, move |s, path| {
        let fail = if one.is_some() { "Failed to export interface" } else { "Failed to export interfaces" };
        let body = one.map_or(json!({}), |n| json!({ "selected_interface_names": [n] }));
        s.fetch(Req::post("/api/v1/reticulum/interfaces/export", body), move |s, r| match r {
            // The export is text/plain: the adapter must hand it over as a JSON string.
            Reply::Ok(Json::String(t)) => match std::fs::write(&path, t) {
                Ok(()) => s.alert(format!("Saved to {}", path.display())),
                Err(e) => s.alert(format!("{fail}: {e}")),
            },
            _ => s.alert(fail),
        });
    });
}

fn set_transport(s: &mut Ui, on: bool) {
    let path = if on { "enable-transport" } else { "disable-transport" };
    s.fetch(Req::post(format!("/api/v1/reticulum/{path}"), json!({})), move |s, r| match r {
        Reply::Ok(j) => {
            s.settings.transport = on;
            s.settings.message = Some((restart_yara(j["message"].as_str().unwrap_or("Saved.")), false));
        }
        r => s.settings.message = Some((err_text(&r, "Failed to change transport mode."), true)),
    });
}

/// "Restart YARA to apply…", with Restart Now when this window runs its own daemon (`local`).
fn restart_banner(s: &Ui) -> El {
    let b = rem::banner("Restart YARA to apply saved interface and transport changes.");
    if s.managed { b.child(col().grow(1.0)).child(rem::btn("Restart Now", Btn::Plain, true, choose(&SHELL, "restart", None))) } else { b }
}

/// The daemon still says "MeshChat"/"the daemon"; this app's users restart YARA.
pub fn restart_yara(m: &str) -> String {
    m.replace("Please restart MeshChat", "Restart YARA").replace("MeshChat must be restarted", "YARA must be restarted").replace("Restart the daemon", "Restart YARA")
}

pub fn load_discovery(s: &mut Ui) {
    s.settings.disc_gen += 1;
    let g = s.settings.disc_gen;
    s.fetch(Req::get("/api/v1/reticulum/discovered-interfaces"), move |s, r| {
        if s.settings.disc_gen == g {
            s.settings.discovery = Some(match r {
                Reply::Ok(j) => Ok(j),
                r => Err(err_text(&r, "This daemon cannot list discovered interfaces.")),
            });
        }
    });
}

fn enable_discovery(s: &mut Ui) {
    s.fetch(Req::post("/api/v1/reticulum/enable-discovery", json!({})), |s, r| {
        s.settings.message = Some(match r {
            Reply::Ok(j) => (restart_yara(j["message"].as_str().unwrap_or("Saved.")), false),
            r => (err_text(&r, "Failed to enable discovery."), true),
        });
        load_discovery(s);
    });
}

/// TCP-reachable discovered nodes, newest first, and how many others were hidden.
pub fn valid_nodes(d: &Json) -> (Vec<Json>, usize) {
    let all = d["interfaces"].as_array().cloned().unwrap_or_default();
    let mut v: Vec<Json> = all
        .iter()
        .filter(|n| matches!(n["type"].as_str(), Some("TCPServerInterface" | "BackboneInterface")) && !txt(&n["reachable_on"]).is_empty() && num(&n["port"]).is_some_and(|p| p != 0.0))
        .cloned()
        .collect();
    v.sort_by(|a, b| num(&b["last_heard"]).unwrap_or(0.0).total_cmp(&num(&a["last_heard"]).unwrap_or(0.0)));
    let hidden = all.len() - v.len();
    (v, hidden)
}

pub fn unique_name(s: &Ui, base: &str) -> String {
    let taken = |n: &str| s.settings.interfaces.as_ref().is_some_and(|m| m.contains_key(n));
    (1..).map(|i| if i == 1 { base.to_owned() } else { format!("{base} {i}") }).find(|n| !taken(n)).expect("unbounded")
}

fn added(s: &Ui, n: &Json) -> bool {
    s.settings.interfaces.as_ref().is_some_and(|m| m.values().any(|v| txt(&v["target_host"]) == txt(&n["reachable_on"]) && num(&v["target_port"]) == num(&n["port"])))
}

/// A discovered node's identity for `connect_node`: the address it is reachable on.
fn node_key(n: &Json) -> String {
    format!("{}:{}", txt(&n["reachable_on"]), txt(&n["port"]))
}

fn connect(s: &mut Ui, n: &Json) {
    let mut body = json!({
        "name": unique_name(s, &txt(&n["name"])),
        "type": "TCPClientInterface",
        "target_host": txt(&n["reachable_on"]),
        "target_port": txt(&n["port"]),
    });
    for (k, from) in [("network_name", "ifac_netname"), ("passphrase", "ifac_netkey")] {
        if !txt(&n[from]).is_empty() {
            body[k] = n[from].clone();
        }
    }
    s.fetch(Req::post("/api/v1/reticulum/interfaces/add", body), |s, r| {
        s.settings.message = Some(match r {
            Reply::Ok(j) => (restart_yara(j["message"].as_str().unwrap_or("Interface has been added.")), false),
            r => (err_text(&r, "Failed to add interface"), true),
        });
        load(s);
    });
}

// ---- import ----

fn open_import(s: &mut Ui) {
    s.settings.import = Some(Import::default());
}

fn close_import(s: &mut Ui) {
    s.settings.import = None;
    load(s);
}

fn choose_file(s: &mut Ui) {
    s.ask_open("Import Interfaces", &[], false, |s, picked| {
        let Some(p) = picked.into_iter().next() else { return };
        match std::fs::read_to_string(&p) {
            Ok(t) => preview(s, p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()), t),
            Err(e) => s.alert(format!("Cannot read {}: {e}", p.display())),
        }
    });
}

/// A chosen file: ask the daemon which interfaces it holds, and select them all.
pub fn preview(s: &mut Ui, file: String, config: String) {
    let Some(im) = s.settings.import.as_mut() else { return };
    im.epoch += 1;
    let g = im.epoch;
    *im = Import { file: Some(file), config: config.clone(), epoch: g, ..Default::default() };
    s.fetch(Req::post("/api/v1/reticulum/interfaces/import-preview", json!({ "config": config })), move |s, r| {
        let Some(im) = s.settings.import.as_mut().filter(|im| im.epoch == g) else { return };
        let found = r.json().and_then(|j| j["interfaces"].as_array()).cloned();
        match found {
            Some(f) if !f.is_empty() => {
                im.picked = f.iter().map(|i| txt(&i["name"])).collect();
                im.found = f;
            }
            Some(_) => {
                *im = Import { epoch: g, ..Default::default() };
                s.alert("No interfaces were found in the selected configuration file");
            }
            None => {
                *im = Import { epoch: g, ..Default::default() };
                s.alert(match r {
                    Reply::Refused(m) => format!("Failed to parse configuration file: {m}"),
                    r => err_text(&r, "Failed to parse configuration file"),
                });
            }
        }
    });
}

pub fn import_selected(s: &mut Ui) {
    let Some(im) = &s.settings.import else { return };
    if im.file.is_none() {
        return s.alert("Please select a configuration file");
    }
    if im.picked.is_empty() {
        return s.alert("Please select at least one interface to import");
    }
    let body = json!({ "config": im.config, "selected_interface_names": im.found.iter().map(|i| txt(&i["name"])).filter(|n| im.picked.contains(n)).collect::<Vec<_>>() });
    s.fetch(Req::post("/api/v1/reticulum/interfaces/import", body), |s, r| match r {
        Reply::Ok(_) => {
            close_import(s);
            s.alert("Interfaces imported successfully. Restart YARA for these changes to take effect.");
        }
        r => s.alert(err_text(&r, "Failed to import interfaces")),
    });
}

fn pick_import(s: &mut Ui, name: &str) {
    if let Some(im) = &mut s.settings.import
        && !im.picked.remove(name)
    {
        im.picked.insert(name.to_owned());
    }
}

// ---- views ----

/// A scrolling screen body with popups (selects, menus, dialogs) layered over it.
pub fn screen(content: El, layer: Vec<El>) -> El {
    let page = col().w_full().grow(1.0).shrink().min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).child(content);
    col().w_full().h_full().min_h(0.0).child(page).children(layer)
}

/// `ExpandingSection`: a card whose title row opens and closes its body.
pub fn section(key: &str, title: &str, open: bool, flip: impl Fn(&mut Ui) + 'static, body: impl FnOnce() -> El) -> El {
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .role("button")
        .label(title)
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .on_press(flip)
        .child(text(title).font(rem::ui(16.0, 700.0)).color(tone::strong()).grow(1.0))
        .child(icon(&CHEVRON, 18.0).color(tone::button()).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }));
    let c = rem::card(key, false).w_full().gap(12.0).child(head);
    if open { c.child(body()) } else { c }
}

pub fn view(s: &Ui, k: &Kit, tab: &Screen) -> El {
    let seg = |name: &str, to: Screen| rem::tab("settings", name, *tab == to, pick(&INTERFACES, "show_tab", "tab", to.slug()));
    let tabs = rem::bar("settings-tabs")
        .w_full()
        .max_w(760.0)
        .self_center()
        .padding(4.0)
        .gap(4.0)
        .role("tablist")
        .label("Settings")
        .child(seg("Interfaces", Screen::Interfaces))
        .child(seg("Propagation", Screen::Propagation))
        .child(seg("Topics", Screen::TopicHub))
        .child(seg("Identity", Screen::Identity))
        .child(seg("Appearance", Screen::Appearance));
    let tabs = if cfg!(target_os = "linux") {
        tabs.child(seg("goTenna Mesh", Screen::GoTenna))
    } else {
        tabs
    };
    let body = match tab {
        Screen::Propagation => crate::screens::propagation::view(s, k),
        Screen::TopicHub => crate::screens::topics::hub_view(s, k),
        Screen::Identity => crate::screens::messages::identity_settings(s, k),
        Screen::Appearance => appearance_view(s),
        Screen::GoTenna => super::gotenna::view(s, k),
        _ => interfaces_view(s, k),
    };
    col().w_full().h_full().gap(12.0).child(tabs).child(col().w_full().grow(1.0).shrink().min_h(0.0).child(body))
}

/// Settings › Appearance: Night ops, Outdoor, or following the system (light → Outdoor, dark → Night ops).
fn appearance_view(s: &Ui) -> El {
    use rem::Style;
    let seg = |name: &str, st: Style| rem::tab("style", name, s.style == st, pick(&SHELL, "style", "to", st.slug()));
    let picker = rem::bar("style").w_full().padding(4.0).gap(4.0).role("tablist").label("Style")
        .child(seg("Follow system", Style::System))
        .child(seg("Night ops", Style::Night))
        .child(seg("Outdoor", Style::Outdoor));
    let note = match s.style {
        Style::System => "Outdoor while your system is light, Night ops while it is dark.",
        Style::Night => "The REM night-ops look: navy glass and cyan.",
        Style::Outdoor => "The R3AKT UAS field look: black-green with phosphor green, amber and red.",
    };
    let g = |name: &str, to: rem::Glass| rem::tab("glass", name, s.glass == to, pick(&SHELL, "glass", "to", to.slug()));
    let glass = rem::bar("glass").w_full().padding(4.0).gap(4.0).role("tablist").label("Glass effect")
        .child(g("Auto", rem::Glass::Auto))
        .child(g("On", rem::Glass::On))
        .child(g("Off", rem::Glass::Off));
    let weak = rem::weak_platform();
    let glass_note = match s.glass {
        rem::Glass::Auto if weak => "Auto: off here, because this computer draws on the CPU or is a Raspberry Pi.",
        rem::Glass::Auto => "Auto: on here. It turns off on a Raspberry Pi and when the window draws on the CPU.",
        rem::Glass::On if weak => "On. Blurring is slow on this computer; Auto would turn it off.",
        rem::Glass::On => "Frosted panels over REM's grid.",
        rem::Glass::Off => "Solid panels, the lightest to draw.",
    };
    let glass_note = if s.style == Style::Outdoor { "Night ops only: Outdoor draws solid plates." } else { glass_note };
    col().w_full().max_w(640.0).self_center().gap(16.0)
        .child(rem::panel("appearance").w_full().gap(12.0).child(rem::label("Style")).child(picker).child(rem::muted(note)))
        .child(rem::panel("glass-effect").w_full().gap(12.0).child(rem::label("Glass effect")).child(glass).child(rem::muted(glass_note)))
}

fn interfaces_view(s: &Ui, k: &Kit) -> El {
    let st = &s.settings;
    let mut layer = Vec::new();
    let mut c = col().w_full().max_w(1200.0).self_center().gap(16.0).padding(2.0).child(restart_banner(s));
    if let Some(e) = &st.error {
        c = c.child(text(e.clone()).font(rem::body(14.0)).color(tone::alert()).wrap().role("alert").live_region(LiveRegion::Assertive));
    }
    c = c.child(
        row()
            .gap(8.0)
            .flex_wrap()
            .child(rem::btn("Add Interface", Btn::Cta, true, choose(&INTERFACES, "add_interface", None)))
            .child(rem::btn("Import", Btn::Plain, true, choose(&INTERFACES, "open_import", None)))
            .child(rem::btn("Export", Btn::Plain, true, choose(&INTERFACES, "export_all", None))),
    );
    match &st.interfaces {
        None if st.error.is_none() => c = c.child(rem::muted("Loading interfaces…")),
        None => {}
        Some(m) if m.is_empty() => c = c.child(rem::card("no-interfaces", false).w_full().items_center().child(rem::muted("No interfaces saved yet. Add one, import a Reticulum config, or connect to a discovered node below."))),
        Some(m) => {
            let (on, off): (Vec<_>, Vec<_>) = m.iter().partition(|(_, v)| is_enabled(v));
            for (n, v) in &on {
                c = c.child(iface_card(s, k, n, v, &mut layer));
            }
            if !off.is_empty() {
                c = c.child(rem::eyebrow("Disabled interfaces"));
                for (n, v) in &off {
                    c = c.child(iface_card(s, k, n, v, &mut layer));
                }
            }
        }
    }
    c = c.child(transport_panel(s));
    if let Some(im) = &st.import {
        import_dialog(k, im, &mut layer);
    }
    screen(c, layer)
}

fn type_icon(ty: &str) -> Option<&'static Icon> {
    Some(match ty {
        "TCPClientInterface" | "BackboneClientInterface" | "TCPServerInterface" | "UDPInterface" => &icons::GLOBE,
        "AutoInterface" => crate::mdi::get("home-automation"),
        "RNodeInterface" => crate::mdi::get("radio-tower"),
        "RNodeMultiInterface" => crate::mdi::get("access-point-network"),
        "SerialInterface" => crate::mdi::get("usb-port"),
        "KISSInterface" | "AX25KISSInterface" => crate::mdi::get("radio-handheld"),
        "I2PInterface" => crate::mdi::get("incognito"),
        _ => return None,
    })
}

fn iface_card(s: &Ui, k: &Kit, name: &str, v: &Json, layer: &mut Vec<El>) -> El {
    let enabled = is_enabled(v);
    let ty = txt(&v["type"]);
    let st = s.settings.stats.get(name).cloned().unwrap_or(Json::Null);
    let (sub, details) = describe(v);
    let mut card = rem::panel(&format!("iface-{name}")).w_full().gap(10.0).role("group").label(name);
    if let Some(sig) = st["ifac_signature"].as_str() {
        let mut ifac = row().gap(6.0).center_y().child(icon(&SHIELD, 16.0).color(tone::ok())).child(text(format!("{}-bit IFAC", num(&st["ifac_size"]).unwrap_or(0.0) * 8.0)).font(rem::body(13.0)).color(tone::ok()));
        if !st["ifac_netname"].is_null() {
            ifac = ifac.child(rem::muted(" • Network Name: ")).child(text(txt(&st["ifac_netname"])).font(rem::body(13.0)).color(rem::tone::network()));
        }
        let short = if sig.len() > 12 { format!("<{}...{}>", &sig[..6], &sig[sig.len() - 6..]) } else { format!("<{sig}>") };
        ifac = ifac.child(rem::muted(" • Signature ")).child(
            text(short).font(rem::mono(12.5)).color(tone::accent()).role("button").label("Show IFAC signature").focusable(true).press_on_return().on_press(pick(&INTERFACES, "show_signature", "signature", sig)),
        );
        card = card.child(ifac);
    }
    let pill = if enabled { rem::pill("Enabled", Some(tone::granted()), tone::ok()) } else { rem::pill("Disabled", Some(tone::muted()), tone::muted()) };
    let toggle_name = if enabled { "disable_interface" } else { "enable_interface" };
    let menu_open = s.settings.menu.as_deref() == Some(name);
    let menu = Menu::new(format!("menu-{name}"))
        .label(format!("{name} actions"))
        .trigger(rem::icon_btn(&icons::MORE, &format!("{name} actions"), on(&INTERFACES, "toggle_interface_menu", name)))
        .open(menu_open)
        .placement(rune_kit::Placement::BottomEnd)
        .on_close(choose(&INTERFACES, "close_menu", None))
        .item(MenuItem::new(if enabled { "Disable Interface" } else { "Enable Interface" }).on_select(on(&INTERFACES, toggle_name, name)))
        .item(MenuItem::new("Edit Interface").on_select(on(&INTERFACES, "edit_interface", name)))
        .item(MenuItem::new("Export Interface").on_select(on(&INTERFACES, "export_interface", name)))
        .separator()
        .item(MenuItem::new("Delete Interface").danger(true).on_select(on(&INTERFACES, "delete_interface", name)))
        .build(k, layer);
    let mut lead = row().grow(1.0).shrink().gap(10.0).center_y();
    if let Some(i) = type_icon(&ty) {
        lead = lead.child(icon(i, 22.0).color(tone::accent()));
    }
    card = card.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(lead.child(col().shrink().gap(2.0).child(text(name).font(rem::ui(18.0, 700.0)).color(tone::strong()).role("heading")).child(rem::muted(sub))))
            .child(pill)
            .child(rem::icon_btn(&icons::POWER, if enabled { "Disable interface" } else { "Enable interface" }, on(&INTERFACES, toggle_name, name)))
            .child(menu),
    );
    if !details.is_empty() {
        card = card.child(row().gap(16.0).flex_wrap().children(details.into_iter().map(|d| text(d).font(rem::body(13.0)).color(tone::text()))));
    }
    let (status, color) = match st["status"].as_bool() {
        Some(true) => ("Connected", tone::ok()),
        Some(false) => ("Disconnected", tone::alert()),
        None => ("Status unavailable", tone::muted()),
    };
    let mut parts = vec![
        format!("Bitrate: {}", fmt_bps(num(&st["bitrate"]).unwrap_or(0.0))),
        format!("TX: {}", fmt_bytes(num(&st["txb"]).unwrap_or(0.0))),
        format!("RX: {}", fmt_bytes(num(&st["rxb"]).unwrap_or(0.0))),
    ];
    if ty == "RNodeInterface" {
        parts.push(format!("Noise Floor: {} dBm", txt(&st["noise_floor"])));
    }
    if !st["clients"].is_null() {
        parts.push(format!("Clients: {}", txt(&st["clients"])));
    }
    card.child(
        row()
            .w_full()
            .gap(6.0)
            .flex_wrap()
            .px(10.0)
            .py(6.0)
            .radius(10.0)
            .fill(rem::raised())
            .child(text(status).font(rem::body(13.0)).color(color))
            .children(parts.into_iter().map(|p| text(format!("• {p}")).font(rem::body(13.0)).color(tone::muted()))),
    )
}

fn transport_panel(s: &Ui) -> El {
    let st = &s.settings;
    let on = st.transport;
    let device = rem::card("this-device", false).w_full().child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .gap(6.0)
                    .child(rem::label("This device"))
                    .child(row().child(if on { rem::pill("Forwarding", Some(tone::granted()), tone::ok()) } else { rem::pill("Not forwarding", Some(tone::muted()), tone::muted()) }))
                    .child(rem::muted("Turn on only when this device should route between its interfaces. Not needed for chat.")),
            )
            .child(rem::btn(if on { "Disable transport" } else { "Enable transport" }, Btn::Plain, true, choose(&INTERFACES, if on { "disable_transport" } else { "enable_transport" }, None))),
    );
    let disc_on = !matches!(&st.discovery, Some(Ok(d)) if d["discovery_enabled"] == false);
    let valid = match &st.discovery {
        Some(Ok(d)) => Some(valid_nodes(d)),
        _ => None,
    };
    let mut summary = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .role("button")
        .label("Discovered replication nodes")
        .expanded(st.discovered_open)
        .focusable(true)
        .press_on_return()
        .on_press(choose(&INTERFACES, "toggle_discovered", None))
        .child(icon(&CHEVRON, 16.0).color(tone::button()).rotate(if st.discovered_open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
        .child(rem::label("Discovered replication nodes"));
    if let (true, Some((v, _))) = (disc_on, &valid) {
        summary = summary.child(rem::pill(&v.len().to_string(), None, tone::accent()));
    }
    let mut details = col().w_full().gap(10.0).child(summary);
    if st.discovered_open {
        details = details.child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(col().grow(1.0).shrink().child(rem::muted("Nodes announced on the network. Connect to add one as an interface; this device then reaches the network through it.")))
                .child(if disc_on { rem::btn("Reload", Btn::Plain, true, choose(&INTERFACES, "reload_discovery", None)) } else { col() }),
        );
        details = details.child(match (&st.discovery, valid) {
            (None, _) => rem::muted("Loading discovered nodes…"),
            (Some(Err(e)), _) => text(e.clone()).font(rem::body(14.0)).color(tone::alert()).wrap().role("alert").live_region(LiveRegion::Assertive),
            (Some(Ok(_)), _) if !disc_on => rem::card("discovery-off", false).w_full().gap(10.0).child(rem::muted("Interface discovery is off, so no replication nodes are listed.")).child(row().child(rem::btn("Enable discovery", Btn::Plain, true, choose(&INTERFACES, "enable_discovery", None)))),
            (Some(Ok(_)), Some((nodes, hidden))) => {
                let mut b = col().w_full().gap(10.0);
                b = b.child(if nodes.is_empty() {
                    col().w_full().items_center().py(12.0).child(rem::muted("No replication nodes discovered yet. They appear here once a node announces; this can take a few minutes after a restart."))
                } else {
                    row().w_full().gap(12.0).flex_wrap().children(nodes.iter().map(|n| node_card(s, n)))
                });
                if hidden > 0 {
                    b = b.child(rem::muted(format!("{hidden} other discovered interfaces are hidden because they are not reachable over TCP.")));
                }
                b
            }
            _ => col(),
        });
    }
    let mut p = rem::panel("transport").w_full().gap(12.0).child(rem::eyebrow("Reticulum")).child(rem::heading("Transport")).child(device).child(details);
    if let Some((m, err)) = &st.message {
        p = p.child(if *err { text(m.clone()).font(rem::body(13.5)).color(tone::alert()).wrap().role("alert").live_region(LiveRegion::Assertive) } else { rem::note(m.clone(), tone::warning()) });
    }
    p
}

fn node_card(s: &Ui, n: &Json) -> El {
    let host = txt(&n["reachable_on"]);
    let a = if host.contains(':') { format!("[{host}]:{}", txt(&n["port"])) } else { format!("{host}:{}", txt(&n["port"])) };
    let status = txt(&n["status"]);
    let color = match status.as_str() {
        "available" => tone::ok(),
        "unknown" => tone::warning(),
        _ => tone::muted(),
    };
    let hops = num(&n["hops"]).unwrap_or(0.0);
    let mut meta = if hops <= 1.0 { "Direct".to_owned() } else { format!("{hops} hops") };
    meta += &format!(" · Heard {}", time_ago(&n["last_heard"]));
    if !txt(&n["ifac_netname"]).is_empty() {
        meta += &format!(" · Network {}", txt(&n["ifac_netname"]));
    }
    let cap = status.chars().next().map(|c| c.to_uppercase().collect::<String>() + &status[c.len_utf8()..]).unwrap_or_default();
    rem::card(&format!("node-{}", txt(&n["discovery_hash"])), false)
        .min_w(300.0)
        .grow(1.0)
        
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(col().grow(1.0).shrink().gap(2.0).child(rem::eyebrow(&txt(&n["type"]))).child(rem::strong(txt(&n["name"]))))
                .child(rem::pill(&cap, Some(color), color)),
        )
        .child(text(a).font(rem::mono(13.0)).color(tone::mono()))
        .child(rem::muted(meta))
        .child(row().child(if added(s, n) { rem::pill("Added", Some(tone::granted()), tone::ok()) } else { rem::btn("Connect", Btn::Plain, true, on(&INTERFACES, "connect_node", node_key(n))) }))
}

fn import_dialog(k: &Kit, im: &Import, layer: &mut Vec<El>) {
    let mut body = col().w_full().gap(12.0).padding(16.0).child(
        row()
            .gap(10.0)
            .center_y()
            .child(rem::btn("Choose file", Btn::Plain, true, choose(&INTERFACES, "choose_file", None)))
            .child(rem::muted(im.file.clone().unwrap_or_else(|| "No file chosen".into()))),
    );
    if im.file.is_none() {
        body = body.child(rem::muted("• You can import interfaces from a ~/.reticulum/config file.")).child(rem::muted("• You can import interfaces from an exported interfaces file."));
    }
    if !im.found.is_empty() {
        let rows = im.found.iter().map(|i| {
            let name = txt(&i["name"]);
            let (sub, details) = describe(i);
            let ty = txt(&i["type"]);
            let lines: Vec<String> = match ty.as_str() {
                "AutoInterface" | "TCPClientInterface" | "TCPServerInterface" => sub.split(" • ").map(str::to_owned).collect(),
                _ => std::iter::once(ty).chain(details).collect(),
            };
            row()
                .w_full()
                .gap(10.0)
                .px(10.0)
                .py(8.0)
                .center_y()
                .radius(10.0)
                .hover_fill(rem::hover())
                .on_press(pick(&INTERFACES, "pick_import", "name", name.clone()))
                .child(col().grow(1.0).shrink().gap(2.0).child(rem::strong(name.clone())).children(lines.into_iter().map(|l| text(l).font(rem::body(12.5)).color(tone::muted()))))
                .child(Checkbox::new(im.picked.contains(&name)).label(format!("Import {name}")).hide_label().on_toggle(pick(&INTERFACES, "pick_import", "name", name.clone())).build(k))
        });
        body = body
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .center_y()
                    .child(text("Select Interfaces to Import").font(rem::ui(16.0, 700.0)).color(tone::strong()).grow(1.0))
                    .child(rem::btn("Select All", Btn::Plain, true, choose(&INTERFACES, "select_all", None)))
                    .child(rem::btn("Deselect All", Btn::Plain, true, choose(&INTERFACES, "deselect_all", None))),
            )
            .child(col().w_full().max_h(320.0).shrink().scroll(rune::ScrollSpec { stick_bottom: false }).gap(4.0).children(rows));
    }
    body = body.child(row().gap(8.0).justify_end().w_full().child(rem::btn("Cancel", Btn::Plain, true, choose(&INTERFACES, "close_import", None))).child(rem::btn("Import Selected", Btn::Cta, true, choose(&INTERFACES, "import_selected", None))));
    Dialog::new("import", "Import Interfaces").open(true).fit().width(672.0).click_outside(true).on_close(choose(&INTERFACES, "close_import", None)).child(body).build(k, layer);
}

// ---- scenes ----

fn sample_interfaces() -> Json {
    json!({ "interfaces": {
        "Loopback server": { "enabled": true, "host": "127.0.0.1", "port": 47428, "type": "TCPServerInterface" },
        "R3AKT Server": { "interface_enabled": true, "target_host": "134.122.46.48", "target_port": 37428, "type": "TCPClientInterface" },
        "LoRa 915": { "interface_enabled": "no", "type": "RNodeInterface", "port": "/dev/ttyUSB0", "frequency": 915000000, "bandwidth": 250000, "spreadingfactor": 9, "codingrate": 5, "txpower": 17 },
        "Local UDP": { "enabled": false, "type": "UDPInterface", "listen_ip": "0.0.0.0", "listen_port": 4242, "forward_ip": "255.255.255.255", "forward_port": 4242 },
    }})
}

fn sample_stats() -> Json {
    json!({ "interface_stats": { "interfaces": [
        { "name": "Loopback server", "settings": { "_runtime": { "tcp": { "listener_status": { "latest_stream_status": { "stream_state": "connected", "bytes_tx": 4551, "bytes_rx": 4499 } } } } } },
        { "name": "R3AKT Server", "status": true, "bitrate": 10000000, "txb": 182044, "rxb": 2511360 },
    ]}})
}

fn answer_list(s: &mut Ui) {
    s.answer("/api/v1/reticulum/interfaces", Reply::Ok(sample_interfaces()));
    s.answer("/api/v1/interface-stats", Reply::Ok(sample_stats()));
    s.answer("/api/v1/config", Reply::Ok(json!({ "config": { "is_transport_enabled": false, "show_suggested_community_interfaces": true } })));
}

/// Interfaces list: enabled and disabled interfaces, live stats, transport panel collapsed.
pub fn scene_appearance(s: &mut Ui) {
    s.go(Screen::Appearance);
}

pub fn scene_interfaces(s: &mut Ui) {
    s.go(Screen::Interfaces);
    answer_list(s);
    s.answer("/api/v1/reticulum/discovered-interfaces", Reply::Ok(json!({ "discovery_enabled": false, "interfaces": [] })));
}

/// Transport panel with discovery on and two reachable replication nodes (one already added).
pub fn scene_transport(s: &mut Ui) {
    s.go(Screen::Interfaces);
    answer_list(s);
    let now = crate::chat::now();
    s.answer(
        "/api/v1/reticulum/discovered-interfaces",
        Reply::Ok(json!({ "discovery_enabled": true, "interfaces": [
            { "discovery_hash": "a1", "name": "R3AKT Server", "type": "TCPServerInterface", "status": "available", "reachable_on": "134.122.46.48", "port": 37428, "hops": 1, "last_heard": now - 120 },
            { "discovery_hash": "b2", "name": "Backbone Berlin", "type": "BackboneInterface", "status": "unknown", "reachable_on": "2001:db8::7", "port": 4242, "hops": 3, "last_heard": now - 7200, "ifac_netname": "mesh-de" },
            { "discovery_hash": "c3", "name": "LoRa gateway", "type": "RNodeInterface", "status": "stale", "last_heard": now - 9000 },
        ]})),
    );
    s.settings.transport = true;
    s.settings.discovered_open = true;
    s.settings.message = Some(("Transport has been enabled. YARA must be restarted for this change to take effect.".into(), false));
}

/// The Import Interfaces dialog after a file was previewed, one interface deselected.
pub fn scene_import(s: &mut Ui) {
    scene_interfaces(s);
    open_import(s);
    preview(s, "config".into(), "[[Home TCP]]\n  type = TCPClientInterface\n".into());
    s.answer(
        "/api/v1/reticulum/interfaces/import-preview",
        Reply::Ok(json!({ "interfaces": [
            { "name": "Default Interface", "type": "AutoInterface" },
            { "name": "Home TCP", "type": "TCPClientInterface", "target_host": "rns.example.net", "target_port": "4242" },
            { "name": "LoRa", "type": "RNodeInterface", "port": "/dev/ttyACM0", "frequency": "867200000", "bandwidth": "125000", "spreadingfactor": "8", "codingrate": "5", "txpower": "7" },
        ]})),
    );
    pick_import(s, "Default Interface");
}

/// InterfacesClient's actions: the hub tabs, the Interfaces list, the Transport panel and Import.
pub fn dispatch(s: &mut Ui, a: Action) {
    let name = entity(&a);
    match a.name {
        "show_tab" => s.go(match field(&a, "tab") {
            "propagation" => Screen::Propagation,
            "topic_hub" => Screen::TopicHub,
            "identity" => Screen::Identity,
            "appearance" => Screen::Appearance,
            "gotenna" if cfg!(target_os = "linux") => Screen::GoTenna,
            _ => Screen::Interfaces,
        }),
        "add_interface" => s.go(Screen::InterfaceForm(None)),
        "export_all" => export(s, None),
        "toggle_interface_menu" => s.settings.menu = if s.settings.menu.as_deref() == Some(&name) { None } else { Some(name) },
        "close_menu" => s.settings.menu = None,
        "enable_interface" => toggle(s, &name, true),
        "disable_interface" => toggle(s, &name, false),
        "edit_interface" => {
            s.settings.menu = None;
            s.go(Screen::InterfaceForm(Some(name)));
        }
        "export_interface" => export(s, Some(name)),
        "delete_interface" => delete(s, name),
        "show_signature" => s.alert(field(&a, "signature")),
        "enable_transport" => set_transport(s, true),
        "disable_transport" => set_transport(s, false),
        "toggle_discovered" => s.settings.discovered_open = !s.settings.discovered_open,
        "reload_discovery" => load_discovery(s),
        "enable_discovery" => enable_discovery(s),
        "connect_node" => {
            let node = match &s.settings.discovery {
                Some(Ok(d)) => valid_nodes(d).0.into_iter().find(|n| node_key(n) == name),
                _ => None,
            };
            if let Some(n) = node {
                connect(s, &n);
            }
        }
        "open_import" => open_import(s),
        "close_import" => close_import(s),
        "choose_file" => choose_file(s),
        "pick_import" => pick_import(s, field(&a, "name")),
        "select_all" => {
            if let Some(im) = &mut s.settings.import {
                im.picked = im.found.iter().map(|i| txt(&i["name"])).collect();
            }
        }
        "deselect_all" => {
            if let Some(im) = &mut s.settings.import {
                im.picked.clear();
            }
        }
        "import_selected" => import_selected(s),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_DAEMON;
    use crate::controllers::{INTERFACES, choose, on, pick};

    /// Runs a view handler, as a press on its control would.
    fn press(s: &mut Ui, h: impl Fn(&mut Ui)) {
        h(s);
    }

    fn names(s: Ui) -> Vec<String> {
        let mut rt = rune::Runtime::new(s, crate::view, (1280.0, 800.0), rune::Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        rt.accessibility_tree().nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned)).collect()
    }

    #[test]
    fn formatters() {
        assert_eq!(fmt_bytes(0.0), "0 Bytes");
        assert_eq!(fmt_bytes(2048.0), "2 KB");
        assert_eq!(fmt_bps(10_000_000.0), "10 Mbps");
        assert_eq!(fmt_freq(915_000_000.0), "915 MHz");
        assert_eq!(fmt_freq(7800.0), "7.8 kHz");
        assert_eq!(fmt_freq(0.0), "0 Hz");
        assert!(is_enabled(&json!({"interface_enabled": "Yes"})));
        assert!(!is_enabled(&json!({"enabled": false, "interface_enabled": true})));
        assert_eq!(describe(&json!({"type": "TCPServerInterface", "host": "127.0.0.1", "port": 47428})).0, "TCPServerInterface • 127.0.0.1:47428");
    }

    #[test]
    fn list_orders_enabled_first_and_tcp_server_stats_use_latest_stream() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_interfaces(&mut s);
        assert_eq!(s.settings.stats["Loopback server"]["status"], true);
        assert_eq!(s.settings.stats["Loopback server"]["txb"], 4551);
        let n = names(s);
        let pos = |x: &str| n.iter().position(|l| l == x).unwrap_or_else(|| panic!("{x} missing in {n:?}"));
        assert!(pos("Loopback server") < pos("LoRa 915"));
        assert!(n.iter().any(|l| l == "Add Interface"));
        assert!(n.iter().any(|l| l == "Enable interface"));
    }

    #[test]
    fn failed_load_is_not_an_empty_list() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        s.go(Screen::Interfaces);
        s.answer("/api/v1/reticulum/interfaces", Reply::Refused("Start reticulumd with --config to manage saved interfaces and transport".into()));
        assert!(s.settings.interfaces.is_none());
        assert!(s.settings.error.as_deref().unwrap().starts_with("Start reticulumd"));
        // A stale reply from an earlier load is ignored.
        load(&mut s);
        load(&mut s);
        let first = s.waiting().into_iter().find(|(_, r)| r.path == "/api/v1/reticulum/interfaces").unwrap().0;
        s.land(first, Reply::Ok(json!({"interfaces": {}})));
        assert!(s.settings.interfaces.is_none());
        s.answer("/api/v1/reticulum/interfaces", Reply::Ok(json!({"interfaces": {}})));
        assert!(s.settings.error.is_none());
        assert!(names(s).iter().any(|l| l.starts_with("No interfaces saved yet")));
    }

    #[test]
    fn toggle_delete_and_connect_send_the_documented_requests() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_transport(&mut s);
        press(&mut s, on(&INTERFACES, "enable_interface", "LoRa 915"));
        let w = s.waiting();
        let (_, r) = w.iter().find(|(_, r)| r.path.ends_with("/interfaces/enable")).unwrap();
        assert_eq!(r.body, Some(json!({"name": "LoRa 915"})));
        s.answer("/api/v1/reticulum/interfaces/enable", Reply::Failed);
        assert!(matches!(&s.modal, Some(crate::Modal::Alert(m)) if m == "failed to enable interface"));
        s.modal = None;
        press(&mut s, on(&INTERFACES, "delete_interface", "LoRa 915"));
        let Some(crate::Modal::Confirm(_, ok)) = s.modal.take() else { panic!("no confirm") };
        ok(&mut s);
        assert!(s.waiting().iter().any(|(_, r)| r.path.ends_with("/interfaces/delete")));
        // "R3AKT Server" is taken, so Connect picks "Backbone Berlin" as is and a second R3AKT gets " 2".
        assert_eq!(unique_name(&s, "R3AKT Server"), "R3AKT Server 2");
        let d = s.settings.discovery.clone().unwrap().unwrap();
        let (v, hidden) = valid_nodes(&d);
        assert_eq!((v.len(), hidden), (2, 1));
        assert!(added(&s, &v[0]) && !added(&s, &v[1]));
        press(&mut s, on(&INTERFACES, "connect_node", node_key(&v[1])));
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.path.ends_with("/interfaces/add")).unwrap();
        assert_eq!(r.body.unwrap()["network_name"], "mesh-de");
        let n = names(s);
        assert!(n.iter().any(|l| l == "Connect"), "{n:?}");
    }

    #[test]
    fn import_flow() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_import(&mut s);
        assert_eq!(s.settings.import.as_ref().unwrap().picked.len(), 2);
        let n = names(s);
        assert!(n.iter().any(|l| l == "Import Interfaces"));
        assert!(n.iter().any(|l| l == "Import Home TCP"));
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_import(&mut s);
        press(&mut s, choose(&INTERFACES, "deselect_all", None));
        press(&mut s, pick(&INTERFACES, "pick_import", "name", "Home TCP"));
        press(&mut s, pick(&INTERFACES, "pick_import", "name", "LoRa"));
        press(&mut s, choose(&INTERFACES, "import_selected", None));
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.path.ends_with("/interfaces/import")).unwrap();
        assert_eq!(r.body.unwrap()["selected_interface_names"], json!(["Home TCP", "LoRa"]));
        s.answer("/api/v1/reticulum/interfaces/import", Reply::Ok(json!({"message": "Interfaces imported successfully"})));
        assert!(s.settings.import.is_none());
        assert!(matches!(&s.modal, Some(crate::Modal::Alert(m)) if m.contains("Restart YARA")));
        // A parse error keeps the daemon's line-numbered reason.
        press(&mut s, choose(&INTERFACES, "open_import", None));
        preview(&mut s, "bad".into(), "x".into());
        s.answer("/api/v1/reticulum/interfaces/import-preview", Reply::Refused("Config line 1: Expected key = value".into()));
        assert!(matches!(&s.modal, Some(crate::Modal::Alert(m)) if m.ends_with("Config line 1: Expected key = value")));
        assert!(s.settings.import.as_ref().unwrap().file.is_none());
        // Choose file asks the frame loop for a dialog; nothing opens from the view.
        press(&mut s, choose(&INTERFACES, "choose_file", None));
        assert!(matches!(s.file_ask, Some(crate::controllers::FileAsk::Open { .. })));
    }

    #[test]
    fn menu_edit_export_transport_and_discovery_go_through_the_controller() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_transport(&mut s);
        press(&mut s, on(&INTERFACES, "toggle_interface_menu", "LoRa 915"));
        assert_eq!(s.settings.menu.as_deref(), Some("LoRa 915"));
        press(&mut s, on(&INTERFACES, "export_interface", "LoRa 915"));
        assert!(s.settings.menu.is_none());
        let Some(crate::controllers::FileAsk::Save { file_name, then, .. }) = s.file_ask.take() else { panic!("no save dialog asked") };
        assert_eq!(file_name, "LoRa 915.txt");
        then(&mut s, std::env::temp_dir().join("yara-export-test.txt"));
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.path.ends_with("/interfaces/export")).unwrap();
        assert_eq!(r.body, Some(json!({"selected_interface_names": ["LoRa 915"]})));
        press(&mut s, choose(&INTERFACES, "export_all", None));
        assert!(matches!(&s.file_ask, Some(crate::controllers::FileAsk::Save { file_name, .. }) if file_name == "yara_interfaces.txt"));
        press(&mut s, choose(&INTERFACES, "disable_transport", None));
        assert!(s.waiting().iter().any(|(_, r)| r.path.ends_with("/disable-transport")));
        press(&mut s, choose(&INTERFACES, "toggle_discovered", None));
        assert!(!s.settings.discovered_open);
        press(&mut s, on(&INTERFACES, "edit_interface", "LoRa 915"));
        assert_eq!(s.screen, Screen::InterfaceForm(Some("LoRa 915".into())));
        press(&mut s, pick(&INTERFACES, "show_tab", "tab", "propagation"));
        assert_eq!(s.screen, Screen::Propagation);
        // An entity action without its entity is refused before anything is sent.
        let before = s.waiting().len();
        press(&mut s, crate::controllers::choose(&INTERFACES, "delete_interface", None));
        assert!(matches!(&s.modal, Some(crate::Modal::Alert(m)) if m.starts_with("Nothing was sent")));
        assert_eq!(s.waiting().len(), before);
    }

    #[test]
    fn clicking_add_interface_raises_the_action() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_interfaces(&mut s);
        let mut rt = rune::Runtime::new(s, crate::view, (1280.0, 800.0), rune::Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        let e = rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Add Interface")).expect("button rendered");
        let [x, y, w, h] = e.rect;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(cx, cy);
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.last_action, Some(("InterfacesClient", "add_interface")));
        assert_eq!(rt.state.screen, Screen::InterfaceForm(None));
    }
}
