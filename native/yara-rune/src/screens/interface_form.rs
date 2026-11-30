//! Add / Edit Interface (`AddInterfacePage`): Community Interfaces, the per-type fields, RNode radio
//! presets and link budget, and the save request (`POST /reticulum/interfaces/add`).

use crate::daemon::{Reply, Req};
use crate::rem::{self, Btn, icons, tone};
use crate::screens::settings::{err_text, num, restart_yara, screen, section, txt};
use crate::shell::Screen;
use crate::Ui;
use crate::controllers::{self as c, INTERFACE_FORM, choose, entity, on, pick, text as field_text};
use digitalrust_client_core::controller::Action;
use digitalrust_core::concept::{Fields as Draft, Value};
use rune::{El, TextEdit, col, row, text};
use rune_kit::{Checkbox, Kit, Select, SelectAppearance, TextInput};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

/// Must stay in sync with REM `apps/mobile/src/utils/tcpCommunityServers.ts`.
pub const SERVERS: &[(&str, &str, u16)] = &[
    ("R3AKT Server", "134.122.46.48", 37428),
    ("rmap", "rmap.world", 4242),
    ("Beleth RNS Hub", "rns.beleth.net", 4242),
    ("Quad4 TCP Node 1", "rns.quad4.io", 4242),
    ("FireZen", "firezen.com", 4242),
    ("g00n.cloud Hub", "dfw.us.g00n.cloud", 6969),
    ("interloper node", "intr.cx", 4242),
    ("interloper node (Tor)", "intrcxv4fa72e5ovler5dpfwsiyuo34tkcwfy5snzstxkhec75okowqd.onion", 4242),
    ("Jon's Node", "rns.jlamothe.net", 4242),
    ("noDNS1", "202.61.243.41", 4965),
    ("noDNS2", "193.26.158.230", 4965),
    ("NomadNode SEAsia TCP", "rns.jaykayenn.net", 4242),
    ("0rbit-Net", "93.95.227.8", 49952),
    ("Quad4 TCP Node 2", "rns2.quad4.io", 4242),
    ("Quortal TCP Node", "reticulum.qortal.link", 4242),
    ("R-Net TCP", "istanbul.reserve.network", 9034),
    ("RNS bnZ-NODE01", "node01.rns.bnz.se", 4242),
    ("RNS COMSEC-RD", "80.78.23.249", 4242),
    ("RNS HAM RADIO", "135.125.238.229", 4242),
    ("RNS Testnet StoppedCold", "rns.stoppedcold.com", 4242),
    ("RNS_Transport_US-East", "45.77.109.86", 4965),
    ("SparkN0de", "aspark.uber.space", 44860),
    ("Tidudanka.com", "reticulum.tidudanka.com", 37500),
];

/// (group, label, value); AX.25 KISS is reached only through the KISS "Enable AX.25 Framing" box.
const TYPES: &[(&str, &str, &str)] = &[
    ("--", "Auto Interface", "AutoInterface"),
    ("RNodes", "RNode Interface", "RNodeInterface"),
    ("RNodes", "RNode Multi Interface", "RNodeMultiInterface"),
    ("IP Networks", "TCP Client Interface", "TCPClientInterface"),
    ("IP Networks", "Backbone Client Interface", "BackboneClientInterface"),
    ("IP Networks", "TCP Server Interface", "TCPServerInterface"),
    ("IP Networks", "UDP Interface", "UDPInterface"),
    ("IP Networks", "I2P Interface", "I2PInterface"),
    ("Hardware", "Serial Interface", "SerialInterface"),
    ("Hardware", "KISS Interface", "KISSInterface"),
    ("Other", "Pipe Interface", "PipeInterface"),
];

const BANDWIDTHS: &[u32] = &[7800, 10400, 15600, 20800, 31250, 41700, 62500, 125000, 250000, 500000, 1625000];

/// (label, frequency, bandwidth, spreading factor, coding rate)
const PRESETS: &[(&str, u64, u32, u32, u32)] = &[
    ("Rural fallback", 915_000_000, 250000, 11, 5),
    ("Urban mesh", 915_000_000, 250000, 9, 5),
    ("Extreme range", 915_000_000, 125000, 11, 8),
    ("Rural fast", 915_000_000, 500000, 10, 5),
];

/// Text inputs sent as typed ("" removes the key).
const TEXT_KEYS: &[&str] = &[
    "group_id", "devices", "ignored_devices", "discovery_port", "data_port", "target_host", "target_port", "listen_ip", "listen_port", "device", "forward_ip", "forward_port",
    "txpower", "speed", "databits", "stopbits", "preamble", "txtail", "persistence", "slottime", "callsign", "id_interval", "ssid", "command", "respawn_delay",
    "airtime_limit_long", "airtime_limit_short", "bitrate", "network_name", "passphrase", "ifac_size",
];
/// Choices sent as their value, or null when unset.
const SEL_KEYS: &[&str] = &["type", "multicast_address_type", "discovery_scope", "port", "bandwidth", "spreadingfactor", "codingrate", "parity", "mode"];
const CHECKS: &[&str] = &["kiss_framing", "i2p_tunneled", "prefer_ipv6"];
const SUB_TEXT: &[&str] = &["name", "frequency", "txpower", "vport"];
const SUB_SEL: &[&str] = &["bandwidth", "spreadingfactor", "codingrate"];
/// Expandable sections, by key.
const SECTIONS: &[&str] = &["auto", "tcp", "tcpserver", "udp", "calc", "rnode", "opt", "ifac"];

/// The `&'static` key in `keys` equal to `k`.
fn key_in(keys: &'static [&'static str], k: &str) -> Option<&'static str> {
    keys.iter().copied().find(|x| *x == k)
}

#[derive(Default)]
pub struct Fields {
    pub text: BTreeMap<&'static str, TextEdit>,
    pub sel: BTreeMap<&'static str, String>,
}

impl Fields {
    pub fn t(&self, k: &str) -> &str {
        self.text.get(k).map_or("", |e| e.text.as_str())
    }
    pub fn v(&self, k: &str) -> Option<&str> {
        self.sel.get(k).map(String::as_str).filter(|v| !v.is_empty())
    }
    fn n(&self, k: &str) -> Option<f64> {
        self.v(k).or(Some(self.t(k))).and_then(|t| t.trim().parse().ok())
    }
}

#[derive(Default)]
pub struct State {
    /// The interface being edited; None adds a new one.
    pub edit: Option<String>,
    pub f: Fields,
    pub checks: BTreeSet<&'static str>,
    pub peers: Vec<TextEdit>,
    pub subs: Vec<Fields>,
    /// Expanded sections, by key.
    pub open: BTreeSet<&'static str>,
    /// The select whose list is open.
    pub select: Option<String>,
    pub comports: Vec<Json>,
    pub busy: bool,
    epoch: u64,
    /// Edits for a row removed in the same frame land here instead of panicking.
    scratch: TextEdit,
}

pub fn enter(s: &mut Ui, edit: Option<String>) {
    let epoch = s.form.epoch + 1;
    s.form = State { edit: edit.clone(), epoch, ..Default::default() };
    for (k, v) in [("ghz", "0"), ("mhz", "0"), ("khz", "0"), ("gain", "0")] {
        s.form.f.text.insert(k, TextEdit::new(v));
    }
    s.load_config();
    load_comports(s);
    let Some(name) = edit else { return };
    s.fetch(Req::get("/api/v1/reticulum/interfaces"), move |s, r| {
        if s.form.epoch != epoch {
            return;
        }
        // A failed load leaves the form empty, as the web build does.
        let Some(j) = r.json() else { return };
        match j["interfaces"].get(&name) {
            Some(v) => fill(s, &name, &v.clone()),
            None => {
                s.alert("The selected interface for editing could not be found.");
                s.go(Screen::Interfaces);
            }
        }
    });
}

pub fn load_comports(s: &mut Ui) {
    let epoch = s.form.epoch;
    s.fetch(Req::get("/api/v1/comports"), move |s, r| {
        if let (true, Some(c)) = (s.form.epoch == epoch, r.json().and_then(|j| j["comports"].as_array())) {
            s.form.comports = c.clone();
        }
    });
}

fn truthy(v: &Json) -> bool {
    v.as_bool().unwrap_or(false) || matches!(v.as_str(), Some("true" | "yes" | "on" | "True"))
}

fn fill(s: &mut Ui, name: &str, v: &Json) {
    let f = &mut s.form.f;
    f.text.insert("name", TextEdit::new(name));
    for k in TEXT_KEYS {
        if !v[*k].is_null() {
            f.text.insert(k, TextEdit::new(txt(&v[*k])));
        }
    }
    for k in SEL_KEYS {
        if !v[*k].is_null() {
            f.sel.insert(k, txt(&v[*k]));
        }
    }
    set_freq(f, num(&v["frequency"]).unwrap_or(0.0));
    s.form.checks = CHECKS.iter().copied().filter(|k| truthy(&v[*k])).collect();
    s.form.peers = match &v["peers"] {
        Json::Array(a) => a.iter().map(|p| TextEdit::new(txt(p))).collect(),
        Json::String(p) => p.split(',').map(TextEdit::new).collect(),
        _ => vec![],
    };
    s.form.subs = v["sub_interfaces"].as_array().into_iter().flatten().map(sub_from).collect();
}

fn sub_from(j: &Json) -> Fields {
    let mut f = Fields::default();
    for k in SUB_TEXT {
        f.text.insert(k, TextEdit::new(txt(&j[*k])));
    }
    for k in SUB_SEL {
        f.sel.insert(k, txt(&j[*k]));
    }
    f
}

/// Splits Hz into the GHz / MHz / kHz inputs (anything under 1 kHz is lost, as on the web).
fn set_freq(f: &mut Fields, hz: f64) {
    let hz = hz as u64;
    for (k, v) in [("ghz", hz / 1_000_000_000), ("mhz", hz % 1_000_000_000 / 1_000_000), ("khz", hz % 1_000_000 / 1000)] {
        f.text.insert(k, TextEdit::new(v.to_string()));
    }
}

pub fn freq(f: &Fields) -> f64 {
    let p = |k| f.t(k).trim().parse::<f64>().unwrap_or(0.0);
    p("ghz") * 1e9 + p("mhz") * 1e6 + p("khz") * 1e3
}

fn fmt_freq3(hz: f64) -> String {
    match hz {
        h if h >= 1e9 => format!("{:.3} GHz", h / 1e9),
        h if h >= 1e6 => format!("{:.3} MHz", h / 1e6),
        h if h >= 1e3 => format!("{:.3} kHz", h / 1e3),
        h => format!("{h} Hz"),
    }
}

/// On-air sensitivity, data rate and link budget, or None until every input is a number.
pub fn link_budget(bw: f64, sf: u32, cr: u32, txpower: f64, gain: f64) -> Option<(String, String, String)> {
    let crn = *[1.0, 2.0, 3.0, 4.0].get(cr.checked_sub(5)? as usize)?;
    let sfn = if (5..=12).contains(&sf) { -2.5 * (sf as f64 - 4.0) } else { 0.0 };
    let rate = sf as f64 * ((4.0 / (4.0 + crn)) / (2f64.powi(sf as i32) / (bw / 1000.0))) * 1000.0;
    let floor = if bw == 203125.0 || bw == 406250.0 || bw > 500000.0 { -165.6 } else { -174.0 };
    let sens = floor + 10.0 * bw.log10() + 5.0 + sfn;
    let rate = if rate < 1000.0 { format!("{rate:.0} bps") } else { format!("{:.2} kbps", rate / 1000.0) };
    Some((format!("{sens:.1} dBm"), rate, format!("{:.1} dB", txpower - sens + gain)))
}

fn preset_of(f: &Fields, hz: f64) -> Option<&'static str> {
    PRESETS.iter().find(|p| hz == p.1 as f64 && f.n("bandwidth") == Some(p.2 as f64) && f.n("spreadingfactor") == Some(p.3 as f64) && f.n("codingrate") == Some(p.4 as f64)).map(|p| p.0)
}

/// Applies a preset to the main form (`sub` None) or sub-interface `sub`.
fn apply_preset(s: &mut Ui, sub: Option<usize>, label: &str) {
    let Some(&(_, hz, bw, sf, cr)) = PRESETS.iter().find(|p| p.0 == label) else { return };
    let f = match sub {
        Some(i) => match s.form.subs.get_mut(i) {
            Some(f) => f,
            None => return,
        },
        None => &mut s.form.f,
    };
    match sub {
        Some(_) => drop(f.text.insert("frequency", TextEdit::new(hz.to_string()))),
        None => set_freq(f, hz as f64),
    }
    for (k, v) in [("bandwidth", bw), ("spreadingfactor", sf), ("codingrate", cr)] {
        f.sel.insert(k, v.to_string());
    }
}

/// The full `/interfaces/add` body: every key whatever the type, as `AddInterfacePage` sends it.
pub fn body(s: &Ui) -> Json {
    let (f, ty) = (&s.form.f, s.form.f.v("type").unwrap_or(""));
    let mut b = json!({ "allow_overwriting_interface": s.form.edit.is_some(), "name": f.t("name") });
    for k in TEXT_KEYS {
        b[*k] = json!(f.t(k));
    }
    for k in SEL_KEYS {
        b[*k] = f.v(k).map_or(Json::Null, |v| json!(v));
    }
    for k in CHECKS {
        b[*k] = json!(s.form.checks.contains(k));
    }
    b["peers"] = json!(s.form.peers.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(","));
    // An untouched 0 Hz would be saved as is; null lets the daemon say "Frequency is required".
    let hz = freq(f);
    b["frequency"] = if hz > 0.0 { json!(hz as u64) } else { Json::Null };
    b["sub_interfaces"] = if ty == "RNodeMultiInterface" {
        s.form.subs.iter().map(|f| {
            let mut o = json!({});
            for k in SUB_TEXT {
                o[*k] = json!(f.t(k));
            }
            for k in SUB_SEL {
                o[*k] = f.v(k).map_or(Json::Null, |v| json!(v));
            }
            o
        }).collect()
    } else {
        Json::Null
    };
    b
}

pub fn submit(s: &mut Ui) {
    s.form.busy = true;
    let fail = if s.form.edit.is_some() { "failed to save interface" } else { "failed to add interface" };
    let epoch = s.form.epoch;
    s.fetch(Req::post("/api/v1/reticulum/interfaces/add", body(s)), move |s, r| {
        if s.form.epoch == epoch {
            s.form.busy = false;
        }
        match r {
            Reply::Ok(j) => {
                s.alert(restart_yara(j["message"].as_str().unwrap_or("Interface has been saved.")));
                if s.form.epoch == epoch {
                    s.go(Screen::Interfaces);
                }
            }
            r => s.alert(err_text(&r, fail)),
        }
    });
}

fn use_server(s: &mut Ui, server: &str) {
    let Some(&(name, host, port)) = SERVERS.iter().find(|x| x.0 == server) else { return };
    let f = &mut s.form.f;
    f.text.insert("name", TextEdit::new(name));
    f.sel.insert("type", "TCPClientInterface".into());
    f.text.insert("target_host", TextEdit::new(host));
    f.text.insert("target_port", TextEdit::new(port.to_string()));
}

fn hide_community(s: &mut Ui) {
    s.fetch(Req::patch("/api/v1/config", json!({ "config": { "show_suggested_community_interfaces": false } })), |s, r| match r {
        Reply::Ok(j) => s.set_config(j["config"].clone()),
        _ => s.alert("Failed to save config!"),
    });
}

/// The Save / Add gesture; the name travels as the draft the controller requires.
fn save() -> impl Fn(&mut Ui) + Clone + 'static {
    c::submit(&INTERFACE_FORM, "save_interface", |s: &Ui| (None, Draft::from([("name".to_owned(), Value::text(s.form.f.t("name").to_owned()))])))
}

/// A select's choice: `preset`, `sub{i}-preset`, `sub{i}-{key}`, or a main-form key.
fn apply_option(s: &mut Ui, select: &str, v: &str) {
    if select == "preset" {
        return apply_preset(s, None, v);
    }
    if let Some((i, k)) = select.strip_prefix("sub").and_then(|r| r.split_once('-')) {
        let Ok(i) = i.parse() else { return };
        if k == "preset" {
            return apply_preset(s, Some(i), v);
        }
        if let (Some(k), Some(f)) = (key_in(SUB_SEL, k), s.form.subs.get_mut(i)) {
            f.sel.insert(k, v.to_owned());
        }
    } else if let Some(k) = key_in(SEL_KEYS, select) {
        s.form.f.sel.insert(k, v.to_owned());
    }
}

/// InterfaceFormClient's actions: drafts, selects, sections, Community Interfaces and the save.
pub fn dispatch(s: &mut Ui, a: Action) {
    let index = || field_text(&a, "index").parse::<usize>().ok();
    match a.name {
        "set_option" => {
            s.form.select = None;
            apply_option(s, field_text(&a, "select"), field_text(&a, "value"));
        }
        "toggle_select" => {
            let k = field_text(&a, "select");
            s.form.select = if s.form.select.as_deref() == Some(k) { None } else { Some(k.to_owned()) };
        }
        "close_select" => s.form.select = None,
        "toggle_check" => {
            if let Some(k) = key_in(CHECKS, field_text(&a, "check"))
                && !s.form.checks.remove(k)
            {
                s.form.checks.insert(k);
            }
        }
        "toggle_section" => {
            if let Some(k) = key_in(SECTIONS, field_text(&a, "section"))
                && !s.form.open.remove(k)
            {
                s.form.open.insert(k);
            }
        }
        "reload_ports" => load_comports(s),
        "add_peer" => s.form.peers.push(TextEdit::default()),
        "remove_peer" => {
            if let Some(i) = index().filter(|i| *i < s.form.peers.len()) {
                s.form.peers.remove(i);
            }
        }
        "add_sub" => s.form.subs.push(sub_from(&Json::Null)),
        "remove_sub" => {
            if let Some(i) = index().filter(|i| *i < s.form.subs.len()) {
                s.form.subs.remove(i);
            }
        }
        "use_community" => use_server(s, &entity(&a)),
        "hide_community" => hide_community(s),
        "save_interface" => submit(s),
        _ => {}
    }
}

// ---- view ----

/// A labelled control with optional help under it.
fn field(label: &str, help: Option<&str>, control: El) -> El {
    let c = col().w_full().gap(6.0).child(rem::label(label)).child(control);
    match help {
        Some(h) => c.child(text(h.to_owned()).font(rem::body(12.5)).color(tone::muted()).wrap()),
        None => c,
    }
}

fn input(k: &Kit, edit: &TextEdit, name: &str, placeholder: &str, f: impl Fn(&mut Ui) -> &mut TextEdit + 'static) -> El {
    TextInput::new(edit).label(name).placeholder(placeholder).width(None).on_edit(f).build(k)
}

fn name_edit(s: &mut Ui) -> &mut TextEdit {
    s.form.f.text.entry("name").or_default()
}

/// The gesture for choosing `value` in the select keyed `select`.
fn set_option(select: &str, value: &str) -> impl Fn(&mut Ui) + Clone + 'static {
    let d = Draft::from([("select".to_owned(), Value::text(select.to_owned())), ("value".to_owned(), Value::text(value.to_owned()))]);
    c::submit(&INTERFACE_FORM, "set_option", move |_: &Ui| (None, d.clone()))
}

/// rune-kit's `Select::on_choose` hands over the option label and a frame handle the form never uses:
/// map the label to its value and emit `set_option`.
fn chosen<T>(select: String, map: Vec<(String, String)>) -> impl Fn(&mut Ui, &str, &mut T) + Clone + 'static {
    move |s, label, _| {
        if let Some((_, v)) = map.iter().find(|(l, _)| l == label) {
            set_option(&select, v)(s);
        }
    }
}

/// A text field bound to `s.form.f.text[key]`.
fn tf(s: &Ui, k: &Kit, key: &'static str, label: &str, ph: &str) -> El {
    let e = TextEdit::default();
    field(label, None, input(k, s.form.f.text.get(key).unwrap_or(&e), label, ph, move |s| s.form.f.text.entry(key).or_default()))
}

fn sub_tf(s: &Ui, k: &Kit, i: usize, key: &'static str, label: &str, ph: &str) -> El {
    let e = TextEdit::default();
    let edit = s.form.subs.get(i).and_then(|f| f.text.get(key)).unwrap_or(&e);
    let c = input(k, edit, &format!("Sub-interface {} {label}", i + 1), ph, move |s| if i < s.form.subs.len() { s.form.subs[i].text.entry(key).or_default() } else { &mut s.form.scratch });
    if label.is_empty() { c } else { field(label, None, c) }
}

/// A REM select over (label, value) options, grouped when any group is non-empty.
#[allow(clippy::too_many_arguments)]
fn select(s: &Ui, k: &Kit, layer: &mut Vec<El>, key: String, name: &str, opts: Vec<(&str, String, String)>, current: Option<&str>, placeholder: &str) -> El {
    let cur = opts.iter().find(|o| Some(o.2.as_str()) == current).map(|o| o.1.clone());
    let sel = if opts.iter().any(|o| !o.0.is_empty()) {
        Select::grouped(key.clone(), &opts.iter().map(|o| (o.0, o.1.as_str())).collect::<Vec<_>>())
    } else {
        Select::new(key.clone(), &opts.iter().map(|o| o.1.as_str()).collect::<Vec<_>>())
    };
    let open = s.form.select.as_deref() == Some(key.as_str());
    let map: Vec<(String, String)> = opts.into_iter().map(|o| (o.1, o.2)).collect();
    sel.appearance(SelectAppearance::Field)
        .fill()
        .label(name)
        .placeholder(placeholder)
        .current(cur.as_deref())
        .open(open)
        .on_toggle(pick(&INTERFACE_FORM, "toggle_select", "select", key.clone()))
        .on_close(choose(&INTERFACE_FORM, "close_select", None))
        .on_choose(chosen(key, map))
        .build(k, layer)
}

fn opts(pairs: &[(&str, &str)]) -> Vec<(&'static str, String, String)> {
    pairs.iter().map(|(l, v)| ("", (*l).to_owned(), (*v).to_owned())).collect()
}

/// A select bound to `s.form.f.sel[key]`.
fn sf(s: &Ui, k: &Kit, layer: &mut Vec<El>, key: &'static str, label: &str, o: Vec<(&str, String, String)>) -> El {
    field(label, None, select(s, k, layer, key.into(), label, o, s.form.f.v(key), "(not set)"))
}

fn bandwidths() -> Vec<(&'static str, String, String)> {
    BANDWIDTHS.iter().map(|b| ("", format!("{} KHz", *b as f64 / 1000.0), b.to_string())).collect()
}
fn sfs() -> Vec<(&'static str, String, String)> {
    (5..=12).map(|n| ("", n.to_string(), n.to_string())).collect()
}
fn crs() -> Vec<(&'static str, String, String)> {
    (5..=8).map(|n| ("", format!("4/{n}"), n.to_string())).collect()
}

fn check(s: &Ui, k: &Kit, key: &'static str, label: &str, help: &str) -> El {
    Checkbox::new(s.form.checks.contains(key))
        .label(label)
        .description(help)
        .on_toggle(pick(&INTERFACE_FORM, "toggle_check", "check", key))
        .build(k)
}

fn info(t: &str) -> El {
    rem::muted(format!("ⓘ {t}"))
}

fn link(label: &str, url: &'static str) -> El {
    text(label.to_owned()).font(rem::body(12.5)).color(tone::accent()).href(url).label(label).focusable(true).press_on_return()
}

fn sec(s: &Ui, key: &'static str, title: &str, body: impl FnOnce() -> El) -> El {
    section(&format!("sec-{key}"), title, s.form.open.contains(key), pick(&INTERFACE_FORM, "toggle_section", "section", key), body)
}

fn pair(a: El, b: El) -> El {
    row().w_full().gap(12.0).child(col().grow(1.0).shrink().child(a)).child(col().grow(1.0).shrink().child(b))
}

fn port_select(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut o: Vec<(&str, String, String)> = s.form.comports.iter().map(|c| {
        let d = txt(&c["device"]);
        let q = |k: &str| c[k].as_str().unwrap_or("?").to_owned();
        ("", format!("{d} (Product: {}, Serial: {})", q("product"), q("serial_number")), d)
    }).collect();
    // A saved port that is not plugged in now still shows as chosen.
    if let Some(p) = s.form.f.v("port").filter(|p| !o.iter().any(|x| x.2 == *p)) {
        o.push(("", p.to_owned(), p.to_owned()));
    }
    col()
        .w_full()
        .gap(6.0)
        .child(field("Port", None, select(s, k, layer, "port".into(), "Port", o, s.form.f.v("port"), "Select a port")))
        .child(row().child(text("Reload Ports").font(rem::body(12.5)).color(tone::accent()).role("link").label("Reload Ports").focusable(true).press_on_return().on_press(choose(&INTERFACE_FORM, "reload_ports", None))))
}

fn preset_select(s: &Ui, k: &Kit, layer: &mut Vec<El>, sub: Option<usize>) -> El {
    let (f, hz) = match sub {
        Some(i) => (&s.form.subs[i], s.form.subs[i].n("frequency").unwrap_or(0.0)),
        None => (&s.form.f, freq(&s.form.f)),
    };
    let o = PRESETS.iter().map(|p| ("", format!("{} — {} kHz · SF{} · 4/{}", p.0, p.2 as f64 / 1000.0, p.3, p.4), p.0.to_owned())).collect();
    let key = sub.map_or("preset".to_owned(), |i| format!("sub{i}-preset"));
    let name = sub.map_or("Radio preset".to_owned(), |i| format!("Sub-interface {} radio preset", i + 1));
    field("Radio preset", Some("All presets use 915.000 MHz. Choose a preset or edit the radio values below."), select(s, k, layer, key, &name, o, preset_of(f, hz), "Custom / manual settings"))
}

fn sub_select(s: &Ui, k: &Kit, layer: &mut Vec<El>, i: usize, key: &'static str, label: &str, o: Vec<(&str, String, String)>) -> El {
    let name = format!("Sub-interface {} {label}", i + 1);
    field(label, None, select(s, k, layer, format!("sub{i}-{key}"), &name, o, s.form.subs[i].v(key), "(not set)"))
}

fn rnode_main(s: &Ui, k: &Kit, layer: &mut Vec<El>) -> El {
    let hz = freq(&s.form.f);
    let part = |key: &'static str, unit: &str| col().grow(1.0).shrink().gap(4.0).child(input(k, s.form.f.text.get(key).unwrap_or(&TextEdit::default()), &format!("Frequency {unit}"), "0", move |s| s.form.f.text.entry(key).or_default())).child(text(unit.to_owned()).font(rem::ui(12.0, 700.0)).color(tone::label()).self_center());
    col()
        .w_full()
        .gap(12.0)
        .child(port_select(s, k, layer))
        .child(preset_select(s, k, layer, None))
        .child(field(&format!("Frequency: {}", fmt_freq3(hz)), None, row().w_full().gap(8.0).child(part("ghz", "GHz")).child(part("mhz", "MHz")).child(part("khz", "kHz"))))
        .child(sf(s, k, layer, "bandwidth", "Bandwidth", bandwidths()))
        .child(tf(s, k, "txpower", "Transmit Power (dBm)", ""))
        .child(pair(sf(s, k, layer, "spreadingfactor", "Spreading Factor", sfs()), sf(s, k, layer, "codingrate", "Coding Rate", crs())))
}

fn calc(s: &Ui, k: &Kit) -> El {
    let f = &s.form.f;
    let r = (|| link_budget(f.n("bandwidth")?, f.n("spreadingfactor")? as u32, f.n("codingrate")? as u32, f.n("txpower")?, f.n("gain")?))();
    let (a, b, c) = r.unwrap_or_else(|| ("???".into(), "???".into(), "???".into()));
    let tile = |l: &str, v: String| rem::card(&format!("calc-{l}"), false).grow(1.0).gap(4.0).child(rem::label(l)).child(text(v).font(rem::ui(18.0, 700.0)).color(tone::strong()));
    col()
        .w_full()
        .gap(12.0)
        .child(field("Antenna Gain (dBi)", Some("ⓘ A stub or PCB antenna might have around 1 dBi of gain, where a directional Yagi might have 5 dBi of gain."), input(k, f.text.get("gain").unwrap_or(&TextEdit::default()), "Antenna Gain (dBi)", "Enter gain", |s| s.form.f.text.entry("gain").or_default())))
        .child(rem::label("On-Air Calculations"))
        .child(row().w_full().gap(8.0).child(tile("Sensitivity", a)).child(tile("Data Rate", b)).child(tile("Link Budget", c)))
}

fn sub_box(s: &Ui, k: &Kit, layer: &mut Vec<El>, i: usize) -> El {
    rem::card(&format!("sub-{i}"), false)
        .w_full()
        .gap(10.0)
        .child(sub_tf(s, k, i, "name", "", "Sub-Interface Name"))
        .child(preset_select(s, k, layer, Some(i)))
        .child(pair(sub_tf(s, k, i, "frequency", "Frequency (Hz)", ""), sub_select(s, k, layer, i, "bandwidth", "Bandwidth", bandwidths())))
        .child(pair(sub_select(s, k, layer, i, "spreadingfactor", "Spreading Factor", sfs()), sub_select(s, k, layer, i, "codingrate", "Coding Rate", crs())))
        .child(pair(sub_tf(s, k, i, "txpower", "TX Power (dBm)", ""), sub_tf(s, k, i, "vport", "Virtual Port", "")))
        .child(row().child(rem::btn("Remove Sub-Interface", Btn::Danger, true, pick(&INTERFACE_FORM, "remove_sub", "index", i.to_string()))))
}

fn serial_block(s: &Ui, k: &Kit, layer: &mut Vec<El>, ty: &str) -> El {
    let mut c = col()
        .w_full()
        .gap(12.0)
        .child(port_select(s, k, layer))
        .child(tf(s, k, "speed", "Serial connection baud rate (bps)", "9600"))
        .child(pair(tf(s, k, "databits", "Databits", "8"), tf(s, k, "stopbits", "Stopbits", "1")))
        .child(sf(s, k, layer, "parity", "Parity", opts(&[("None", ""), ("Even", "even"), ("Odd", "odd")])));
    if ty != "SerialInterface" {
        let ax = ty == "AX25KISSInterface";
        c = c
            .child(Checkbox::new(ax).label("Enable AX.25 Framing").on_toggle(set_option("type", if ax { "KISSInterface" } else { "AX25KISSInterface" })).build(k))
            .child(pair(tf(s, k, "preamble", "Preamble (milliseconds)", "150"), tf(s, k, "txtail", "TX Tail (milliseconds)", "10")))
            .child(pair(tf(s, k, "persistence", "CDMA Persistence (milliseconds)", "200"), tf(s, k, "slottime", "CDMA Slot Time (milliseconds)", "20")))
            // id_interval is left out: the daemon discards it for Serial/KISS/AX.25.
            .child(pair(tf(s, k, "ssid", "SSID", "Enter SSID"), tf(s, k, "callsign", "Callsign", "Enter callsign")));
    }
    c
}

fn main_fields(s: &Ui, k: &Kit, layer: &mut Vec<El>, ty: &str) -> El {
    let c = col().w_full().gap(12.0);
    match ty {
        "TCPClientInterface" | "BackboneClientInterface" => c.child(tf(s, k, "target_host", "Target Host", "e.g: example.com")).child(tf(s, k, "target_port", "Target Port", "e.g: 1234")),
        "TCPServerInterface" => c.child(tf(s, k, "listen_ip", "Listen IP", "e.g: 0.0.0.0")).child(tf(s, k, "listen_port", "Listen Port", "e.g: 1234")),
        "UDPInterface" => c
            .child(pair(tf(s, k, "listen_ip", "Listen IP", "e.g: 0.0.0.0"), tf(s, k, "listen_port", "Listen Port", "e.g: 1234")))
            .child(pair(tf(s, k, "forward_ip", "Forward IP", "e.g: 255.255.255.255"), tf(s, k, "forward_port", "Forward Port", "e.g: 1234"))),
        "I2PInterface" => {
            let peers = s.form.peers.iter().enumerate().map(|(i, p)| {
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(col().grow(1.0).shrink().child(input(k, p, &format!("Peer {}", i + 1), "Enter peer address (e.g: 5urvjicpzi7q3ybztsef4i5ow2aq4soktfj7zedz53s47r54jnqq.b32.i2p)", move |s| if i < s.form.peers.len() { &mut s.form.peers[i] } else { &mut s.form.scratch })))
                    .child(rem::btn("Remove", Btn::Danger, true, pick(&INTERFACE_FORM, "remove_peer", "index", i.to_string())))
            });
            c.child(info("To use the I2P interface, you must have an I2P router running on your system. When the I2P Interface is added for the first time Reticulum will generate a new I2P address for the interface and begin listening for inbound traffic."))
                .child(rem::label("Peers"))
                .children(peers)
                .child(row().child(rem::btn("Add Peer", Btn::Plain, true, choose(&INTERFACE_FORM, "add_peer", None))))
        }
        "RNodeInterface" => c.child(rnode_main(s, k, layer)),
        "RNodeMultiInterface" => c
            .child(info("The RNode Multi Interface is used for custom devices with multiple LoRa transceivers such as the openCom XL."))
            .child(port_select(s, k, layer))
            .child(rem::label("Sub-Interfaces"))
            .children((0..s.form.subs.len()).map(|i| sub_box(s, k, layer, i)).collect::<Vec<_>>())
            .child(row().child(rem::btn("Add Sub-Interface", Btn::Plain, true, choose(&INTERFACE_FORM, "add_sub", None)))),
        "SerialInterface" | "KISSInterface" | "AX25KISSInterface" => c.child(serial_block(s, k, layer, ty)),
        "PipeInterface" => c
            .child(info("Using this interface, Reticulum can use any program as an interface via stdin and stdout. This can be used to easily create virtual interfaces, or to interface with custom hardware or other systems."))
            .child(tf(s, k, "command", "Command", "e.g: netcat -l 5757"))
            .child(tf(s, k, "respawn_delay", "Respawn Delay (seconds)", "5")),
        _ => c,
    }
}

fn type_sections(s: &Ui, k: &Kit, layer: &mut Vec<El>, ty: &str) -> Vec<El> {
    match ty {
        "AutoInterface" => vec![sec(s, "auto", "Optional AutoInterface Settings", || {
            col()
                .w_full()
                .gap(12.0)
                .child(tf(s, k, "group_id", "Group ID", "reticulum"))
                .child(sf(s, k, layer, "multicast_address_type", "Multicast Address Type", opts(&[("(not set)", ""), ("Permanent", "permanent"), ("Temporary", "temporary")])))
                .child(tf(s, k, "devices", "Network devices", "e.g: wlan0,eth1"))
                .child(tf(s, k, "ignored_devices", "Ignored Devices", "e.g: tun0,eth0"))
                .child(sf(s, k, layer, "discovery_scope", "Discovery Scope", opts(&[("(not set)", ""), ("Global", "global"), ("Admin", "admin"), ("Organisation", "organisation"), ("Site", "site"), ("Link", "link")])))
                .child(pair(tf(s, k, "discovery_port", "Discovery Port", "48555"), tf(s, k, "data_port", "Data Port", "49555")))
        })],
        "TCPClientInterface" => vec![sec(s, "tcp", "Optional TCPClientInterface Settings", || {
            col()
                .w_full()
                .gap(12.0)
                .child(check(s, k, "kiss_framing", "Enable KISS Framing", "Enable this when connecting to software that uses KISS framing such as packet radio sound modems. For KISS connections through serial hardware select \"KISS Interface\" as the interface type."))
                .child(check(s, k, "i2p_tunneled", "Enable I2P tunneling", "Enables tunnelling through an I2P Connection using the TCPClientInterface"))
        })],
        "TCPServerInterface" => vec![sec(s, "tcpserver", "Optional TCPServerInterface settings", || {
            col()
                .w_full()
                .gap(12.0)
                .child(field("Network device", Some("Binds the interface to a specific network interface"), input(k, s.form.f.text.get("device").unwrap_or(&TextEdit::default()), "Network device", "e.g: eth0", |s| s.form.f.text.entry("device").or_default())))
                .child(check(s, k, "prefer_ipv6", "Prefer IPv6", "Binds the TCP Server Interface to an IPv6 address"))
        })],
        "UDPInterface" => vec![sec(s, "udp", "Optional UDPInterface settings", || {
            field("Network device", Some("Binds the interface to a specific network interface"), input(k, s.form.f.text.get("device").unwrap_or(&TextEdit::default()), "Network device", "e.g: eth0", |s| s.form.f.text.entry("device").or_default()))
        })],
        "RNodeInterface" => vec![
            sec(s, "calc", "Calculated RNode Bitrate & Link Budget", || calc(s, k)),
            sec(s, "rnode", "Optional RNodeInterface Settings", || {
                col()
                    .w_full()
                    .gap(12.0)
                    .child(tf(s, k, "callsign", "Callsign", "Enter callsign"))
                    .child(tf(s, k, "id_interval", "Callsign ID Interval", "Enter interval (seconds)"))
                    .child(tf(s, k, "airtime_limit_short", "Airtime Limit (Short)", "Enter short airtime limit (% of a rolling 15 seconds window)"))
                    .child(tf(s, k, "airtime_limit_long", "Airtime Limit (Long)", "Enter long airtime limit (% of a rolling 60 minutes window)"))
            }),
        ],
        _ => vec![],
    }
}

fn community(s: &Ui) -> El {
    let rows = SERVERS.iter().map(|(name, host, port)| {
        row()
            .w_full()
            .gap(10.0)
            .py(6.0)
            .center_y()
            .child(col().grow(1.0).shrink().gap(2.0).child(text(*name).font(rem::body(14.0)).color(tone::text())).child(text(format!("{host}:{port}")).font(rem::body(11.5)).color(tone::muted()).wrap()))
            .child(rem::btn("Use Interface", Btn::Plain, true, on(&INTERFACE_FORM, "use_community", *name)).label(format!("Use Interface {name}")))
    });
    let _ = s;
    rem::card("community", false)
        .w_full()
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(col().grow(1.0).shrink().gap(4.0).child(rem::strong("Community Interfaces")).child(rem::muted("These TCP interfaces serve as a quick way to test Reticulum. We suggest running your own as these may not always be available.")))
                .child(rem::icon_btn(&icons::CLOSE, "Hide Community Interfaces", choose(&INTERFACE_FORM, "hide_community", None))),
        )
        .children(rows.flat_map(|r| [rem::divider(), r]))
}

pub fn view(s: &Ui, k: &Kit) -> El {
    let mut layer = Vec::new();
    let editing = s.form.edit.is_some();
    let ty = s.form.f.v("type").unwrap_or("").to_owned();
    let mut c = col().w_full().max_w(1100.0).self_center().gap(12.0).padding(2.0);
    if !editing && s.cfg("show_suggested_community_interfaces") == true {
        c = c.child(community(s));
    }
    let e = TextEdit::default();
    let name = TextInput::new(s.form.f.text.get("name").unwrap_or(&e)).label("Name").placeholder("New Interface Name").width(None).disabled(editing).on_edit(name_edit).build(k);
    let types: Vec<(&str, String, String)> = TYPES.iter().chain(ty.eq("AX25KISSInterface").then_some(&("Hardware", "AX.25 KISS Interface", "AX25KISSInterface"))).map(|t| (t.0, t.1.to_owned(), t.2.to_owned())).collect();
    let type_sel = select(s, k, &mut layer, "type".into(), "Type", types, Some(&ty), "--");
    let main = rem::card("interface-form", false)
        .w_full()
        .gap(14.0)
        .child(rem::heading(if editing { "Edit Interface" } else { "Add Interface" }))
        .child(field("Name", Some("Interface names must be unique."), name))
        .child(field("Type", None, type_sel).child(row().gap(4.0).child(rem::muted("Need help?")).child(link("Reticulum Docs: Configuring Interfaces", "https://reticulum.network/manual/interfaces.html"))))
        .child(main_fields(s, k, &mut layer, &ty));
    c = c.child(main).children(type_sections(s, k, &mut layer, &ty));
    let modes = opts(&[("(not set)", ""), ("Full", "full"), ("Gateway", "gateway"), ("Access Point", "access_point"), ("Roaming", "roaming"), ("Boundary", "boundary")]);
    let mode = sf(s, k, &mut layer, "mode", "Interface Mode", modes);
    c = c
        .child(sec(s, "opt", "Optional Interface Settings", || {
            col()
                .w_full()
                .gap(12.0)
                .child(mode.child(row().gap(4.0).flex_wrap().child(rem::muted("This setting requires Transport Mode to be enabled.")).child(link("Reticulum Docs: Interface Modes", "https://reticulum.network/manual/interfaces.html#interface-modes"))))
                .child(tf(s, k, "bitrate", "Inferred Interface Bitrate", "Enter inferred bitrate"))
        }))
        .child(sec(s, "ifac", "IFAC Settings", || {
            col()
                .w_full()
                .gap(12.0)
                .child(info("Interface Access Code settings are used for creating private networks and can be configured on the interface level."))
                .child(tf(s, k, "network_name", "Network Name", "Enter network name"))
                .child(tf(s, k, "passphrase", "Passphrase", "Enter passphrase"))
                .child(tf(s, k, "ifac_size", "IFAC Size", "Enter size (8-512)"))
        }))
        .child(row().w_full().justify_end().child(rem::btn(if editing { "Save Interface" } else { "Add Interface" }, Btn::Cta, !s.form.busy, save())));
    screen(c, layer)
}

// ---- scenes ----

fn answer_mount(s: &mut Ui) {
    s.answer("/api/v1/config", Reply::Ok(json!({ "config": { "show_suggested_community_interfaces": true } })));
    s.answer("/api/v1/comports", Reply::Ok(json!({ "comports": [
        { "device": "/dev/ttyUSB0", "product": "RNode LoRa", "serial_number": "58624ae0" },
        { "device": "/dev/ttyS0", "product": null, "serial_number": null },
    ]})));
}

/// Add form for a TCP client filled from a Community Interface, optional section open.
pub fn scene_add_tcp(s: &mut Ui) {
    s.go(Screen::InterfaceForm(None));
    answer_mount(s);
    use_server(s, SERVERS[0].0);
    s.form.open.insert("tcp");
}

/// Add form for an RNode with the "Urban mesh" preset and the link budget open.
pub fn scene_add_rnode(s: &mut Ui) {
    s.go(Screen::InterfaceForm(None));
    answer_mount(s);
    s.form.f.text.insert("name", TextEdit::new("LoRa 915"));
    s.form.f.sel.insert("type", "RNodeInterface".into());
    s.form.f.sel.insert("port", "/dev/ttyUSB0".into());
    apply_preset(s, None, "Urban mesh");
    s.form.f.text.insert("txpower", TextEdit::new("17"));
    s.form.f.text.insert("gain", TextEdit::new("2"));
    s.form.open.insert("calc");
}

/// Edit form for a saved UDP interface (name locked, no Community card).
pub fn scene_edit(s: &mut Ui) {
    s.go(Screen::InterfaceForm(Some("Local UDP".into())));
    answer_mount(s);
    s.answer("/api/v1/reticulum/interfaces", Reply::Ok(json!({ "interfaces": { "Local UDP": {
        "type": "UDPInterface", "interface_enabled": true, "listen_ip": "0.0.0.0", "listen_port": 4242, "forward_ip": "255.255.255.255", "forward_port": 4242, "device": "eth0", "mode": "gateway", "network_name": "home-mesh"
    }}})));
    s.form.open.extend(["udp", "opt", "ifac"]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_DAEMON;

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
    fn link_budget_matches_the_web_formula() {
        let (sens, rate, budget) = link_budget(250000.0, 9, 5, 17.0, 2.0).unwrap();
        assert_eq!(sens, "-127.5 dBm");
        assert_eq!(rate, "3.52 kbps");
        assert_eq!(budget, "146.5 dB");
        assert!(link_budget(250000.0, 9, 4, 17.0, 0.0).is_none());
        assert_eq!(fmt_freq3(915_000_000.0), "915.000 MHz");
        assert_eq!(fmt_freq3(0.0), "0 Hz");
    }

    #[test]
    fn rnode_preset_and_body() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_add_rnode(&mut s);
        assert_eq!(preset_of(&s.form.f, freq(&s.form.f)), Some("Urban mesh"));
        let b = body(&s);
        assert_eq!(b["frequency"], 915_000_000);
        assert_eq!(b["bandwidth"], "250000");
        assert_eq!(b["type"], "RNodeInterface");
        assert_eq!(b["allow_overwriting_interface"], false);
        assert_eq!(b["sub_interfaces"], Json::Null);
        assert_eq!(b["kiss_framing"], false);
        assert_eq!(b["target_host"], "");
        for k in ["name", "group_id", "peers", "ifac_size", "mode", "parity"] {
            assert!(b.get(k).is_some(), "{k} missing");
        }
        let n = names(s);
        assert!(n.iter().any(|l| l == "Radio preset"), "{n:?}");
        assert!(n.iter().any(|l| l == "Add Interface"));
    }

    #[test]
    fn edit_fills_and_saves_with_overwrite() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_edit(&mut s);
        assert_eq!(s.form.f.t("listen_port"), "4242");
        assert_eq!(s.form.f.v("mode"), Some("gateway"));
        press(&mut s, save());
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.path.ends_with("/interfaces/add")).unwrap();
        let b = r.body.unwrap();
        assert_eq!((b["allow_overwriting_interface"].clone(), b["name"].clone()), (json!(true), json!("Local UDP")));
        s.answer("/api/v1/reticulum/interfaces/add", Reply::Ok(json!({"message": "Interface has been saved. Please restart MeshChat for these changes to take effect."})));
        assert_eq!(s.screen, Screen::Interfaces);
        assert!(matches!(&s.modal, Some(crate::Modal::Alert(m)) if m == "Interface has been saved. Restart YARA for these changes to take effect."));
    }

    #[test]
    fn missing_edit_target_goes_back_and_failures_stay() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        s.go(Screen::InterfaceForm(Some("Gone".into())));
        s.answer("/api/v1/reticulum/interfaces", Reply::Ok(json!({"interfaces": {}})));
        assert_eq!(s.screen, Screen::Interfaces);
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_add_tcp(&mut s);
        press(&mut s, save());
        s.answer("/api/v1/reticulum/interfaces/add", Reply::Refused("Target Port is required".into()));
        assert!(matches!(s.screen, Screen::InterfaceForm(None)));
        assert!(matches!(&s.modal, Some(crate::Modal::Alert(m)) if m == "Target Port is required"));
        assert!(!s.form.busy);
    }

    #[test]
    fn community_card_dismiss_wraps_config_and_hides() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_add_tcp(&mut s);
        assert_eq!(s.form.f.t("target_port"), "37428");
        press(&mut s, choose(&INTERFACE_FORM, "hide_community", None));
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.method == "PATCH").unwrap();
        assert_eq!(r.body, Some(json!({"config": {"show_suggested_community_interfaces": false}})));
        let n = names(s);
        assert!(n.iter().any(|l| l == "Use Interface R3AKT Server"), "{n:?}");
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_add_tcp(&mut s);
        press(&mut s, choose(&INTERFACE_FORM, "hide_community", None));
        s.answer("/api/v1/config", Reply::Ok(json!({"config": {"show_suggested_community_interfaces": false}})));
        assert!(!names(s).iter().any(|l| l == "Hide Community Interfaces"));
    }

    #[test]
    fn rnode_multi_sub_interfaces() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_add_tcp(&mut s);
        press(&mut s, set_option("type", "RNodeMultiInterface"));
        press(&mut s, choose(&INTERFACE_FORM, "add_sub", None));
        press(&mut s, set_option("sub0-preset", "Extreme range"));
        let b = body(&s);
        assert_eq!(b["sub_interfaces"][0]["frequency"], "915000000");
        assert_eq!(b["sub_interfaces"][0]["codingrate"], "8");
        press(&mut s, choose(&INTERFACE_FORM, "add_sub", None));
        press(&mut s, set_option("sub1-codingrate", "6"));
        assert_eq!(s.form.subs[1].v("codingrate"), Some("6"));
        press(&mut s, pick(&INTERFACE_FORM, "remove_sub", "index", "0"));
        assert_eq!(s.form.subs.len(), 1);
        assert!(names(s).iter().any(|l| l == "Sub-interface 1 radio preset"));
    }

    #[test]
    fn selects_checks_sections_and_peers_go_through_the_controller() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_add_tcp(&mut s);
        press(&mut s, pick(&INTERFACE_FORM, "toggle_select", "select", "type"));
        assert_eq!(s.form.select.as_deref(), Some("type"));
        press(&mut s, set_option("type", "I2PInterface"));
        assert_eq!((s.form.select.as_deref(), s.form.f.v("type")), (None, Some("I2PInterface")));
        press(&mut s, pick(&INTERFACE_FORM, "toggle_check", "check", "i2p_tunneled"));
        assert!(s.form.checks.contains("i2p_tunneled"));
        press(&mut s, pick(&INTERFACE_FORM, "toggle_section", "section", "tcp"));
        assert!(!s.form.open.contains("tcp"));
        press(&mut s, choose(&INTERFACE_FORM, "add_peer", None));
        press(&mut s, choose(&INTERFACE_FORM, "add_peer", None));
        press(&mut s, pick(&INTERFACE_FORM, "remove_peer", "index", "1"));
        assert_eq!(s.form.peers.len(), 1);
        press(&mut s, on(&INTERFACE_FORM, "use_community", "rmap"));
        assert_eq!(s.form.f.t("target_host"), "rmap.world");
        // An empty name is refused before anything is sent.
        s.form.f.text.insert("name", TextEdit::new("  "));
        press(&mut s, save());
        assert!(!s.waiting().iter().any(|(_, r)| r.path.ends_with("/interfaces/add")));
        assert!(matches!(&s.modal, Some(crate::Modal::Alert(m)) if m == "name cannot be empty."));
    }

    #[test]
    fn clicking_use_interface_raises_the_action() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        s.go(Screen::InterfaceForm(None));
        answer_mount(&mut s);
        let mut rt = rune::Runtime::new(s, crate::view, (1280.0, 800.0), rune::Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        let e = rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Use Interface R3AKT Server")).expect("button rendered");
        let [x, y, w, h] = e.rect;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(cx, cy);
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.last_action, Some(("InterfaceFormClient", "use_community")));
        assert_eq!(rt.state.form.f.t("target_port"), "37428");
    }
}

