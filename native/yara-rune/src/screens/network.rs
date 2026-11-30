//! Mesh network (MeshChat's `NetworkVisualiser`), opened from the masthead's Mesh tile: this device,
//! its interfaces, and the LXMF peers and Nomad Network nodes the daemon has a path to, each behind
//! the interface it is reached through. Drawn as a galaxy (DigitalRust GalaxyView): one cluster per
//! interface, its peers around it. The daemon owns the facts (`/api/v1/interface-stats`,
//! `/api/v1/path-table`, `/api/v1/announces`); this view only places them.

use std::collections::HashMap;

use crate::Ui;
use crate::controllers::{NETWORK, choose, entity, on};
use crate::daemon::{Reply, Req};
use crate::mdi;
use crate::rem::{self, Btn, tone};
use crate::screens::settings::{err_text, num, screen, stat, time_ago, txt};
use digitalrust_client_core::controller::Action;
use dionysus_visualization::galaxy::{Frame, Galaxy, Target, around};
use dionysus_visualization::{Edge, EdgeKind, Graph, Node, Point, Property, Viewport, pt};
use rune::{Color, Drag, El, Key, KeyEvent, LineCap, LiveRegion, Phase, Shape, Tx, WheelEvent, canvas, col, row, text};
use rune_kit::Kit;
use serde_json::{Value as Json, json};

/// This device's node id and cluster.
const ME: &str = "me";
const DEVICE: &str = "This device";
/// The peers MeshChat shows, and how they are called.
const ASPECTS: [(&str, &str); 2] = [("lxmf.delivery", "LXMF peer"), ("nomadnetwork.node", "Nomad Network node")];
/// MeshChat's auto update period.
const EVERY: f64 = 5.0;

#[derive(Default)]
pub struct State {
    stats: Option<Vec<Json>>,
    paths: Option<Vec<Json>>,
    /// Destination hash → (announce, what it is).
    peers: HashMap<String, (Json, &'static str)>,
    /// The daemon has no path table (`/api/v1/path-table` unsupported): interfaces only.
    pub unsupported: bool,
    pub error: Option<String>,
    pending: usize,
    at: f64,
    pub auto: bool,
    pub graph: Graph,
    cluster: Vec<String>,
    galaxy: Galaxy,
    pub frame: Frame,
    /// The camera; None until the canvas is laid out and the first snapshot placed.
    pub view: Option<Viewport>,
    size: (f32, f32),
    /// A node id, kept across refreshes.
    pub selected: Option<String>,
    grab: Point,
}

pub fn enter(s: &mut Ui) {
    load(s);
}

/// MeshChat's "Auto Update (5 sec)".
pub fn tick(s: &mut Ui) {
    if s.net.auto && s.net.pending == 0 && s.now - s.net.at >= EVERY {
        load(s);
    }
}

/// Reads stats, the path table and both announce lists, then rebuilds once all four answered.
pub fn load(s: &mut Ui) {
    if s.net.pending > 0 {
        return;
    }
    s.net.pending = 2 + ASPECTS.len();
    s.net.at = s.now;
    s.fetch(Req::get("/api/v1/interface-stats"), |s, r| {
        match r.json().and_then(|j| j["interface_stats"]["interfaces"].as_array()) {
            Some(list) => s.net.stats = Some(list.iter().filter_map(stat).map(|(_, v)| v).collect()),
            None => s.net.error = Some(err_text(&r, "The daemon could not list its interfaces.")),
        }
        landed(s);
    });
    s.fetch(Req::get("/api/v1/path-table"), |s, r| {
        match &r {
            Reply::Ok(j) => s.net.paths = j["path_table"].as_array().cloned(),
            Reply::Unsupported | Reply::NotFound => s.net.unsupported = true,
            _ => s.net.error = Some(err_text(&r, "The daemon could not read its path table.")),
        }
        landed(s);
    });
    for (aspect, what) in ASPECTS {
        s.fetch(Req::get(format!("/api/v1/announces?aspect={aspect}&limit=1000")), move |s, r| {
            if let Some(list) = r.json().and_then(|j| j["announces"].as_array()) {
                s.net.peers.retain(|_, (_, w)| *w != what);
                for a in list {
                    if let Some(h) = a["destination_hash"].as_str() {
                        s.net.peers.insert(h.to_owned(), (a.clone(), what));
                    }
                }
            }
            landed(s);
        });
    }
}

fn landed(s: &mut Ui) {
    s.net.pending = s.net.pending.saturating_sub(1);
    if s.net.pending == 0 {
        if s.net.stats.is_some() {
            s.net.error = None;
        }
        rebuild(s);
    }
}

fn name_of(a: &Json) -> String {
    [&a["custom_display_name"], &a["display_name"]].into_iter().map(txt).find(|n| !n.is_empty()).unwrap_or_else(|| "Anonymous Peer".into())
}

fn prop(name: &'static str, value: impl Into<String>) -> Property {
    Property { name, value: value.into() }
}

fn node(id: String, name: String, note: String, properties: Vec<Property>) -> Node {
    Node { id, name, note, size: (0.0, 0.0), properties }
}

fn bytes(v: &Json) -> String {
    match num(v) {
        Some(b) if b >= 1e6 => format!("{:.1} MB", b / 1e6),
        Some(b) if b >= 1e3 => format!("{:.1} KB", b / 1e3),
        Some(b) => format!("{b:.0} B"),
        None => "unknown".into(),
    }
}

/// The snapshot as a graph (MeshChat's nodes and edges) and each node's cluster: this device;
/// each interface, linked from its parent interface or from this device; each announced peer with
/// a known hop count, linked from the interface its path goes through. Peers on an interface the
/// stats do not list keep that interface's name as their cluster, with no hub.
pub fn snapshot(me: &str, stats: &[Json], paths: &[Json], peers: &HashMap<String, (Json, &'static str)>) -> (Graph, Vec<String>) {
    let mut g = Graph::default();
    let mut cluster = Vec::new();
    g.nodes.push(node(ME.into(), me.to_owned(), DEVICE.into(), vec![prop("Role", DEVICE)]));
    cluster.push(DEVICE.to_owned());
    let link = |g: &mut Graph, from: usize, to: usize| {
        let id = format!("{}~{}", g.nodes[from].id, g.nodes[to].id);
        g.edges.push(Edge { id, from, to, kind: EdgeKind::Link, name: "links".into(), ends: None, properties: Vec::new() });
    };
    let mut iface: HashMap<String, usize> = HashMap::new();
    for e in stats {
        let name = txt(&e["name"]);
        if name.is_empty() || iface.contains_key(&name) {
            continue;
        }
        let online = e["status"].as_bool() == Some(true);
        let props = vec![
            prop("State", if online { "Online" } else { "Offline" }),
            prop("Type", txt(&e["type"])),
            prop("Bitrate", num(&e["bitrate"]).map_or("unknown".into(), |b| format!("{b:.0} bps"))),
            prop("TX", bytes(&e["txb"])),
            prop("RX", bytes(&e["rxb"])),
        ];
        iface.insert(name.clone(), g.nodes.len());
        g.nodes.push(node(format!("if:{name}"), name.clone(), if online { "Online".into() } else { "Offline".into() }, props));
        cluster.push(name);
    }
    for e in stats {
        let (Some(&i), parent) = (iface.get(&txt(&e["name"])), txt(&e["parent_interface_name"])) else { continue };
        let from = iface.get(&parent).copied().unwrap_or(0);
        link(&mut g, from, i);
    }
    for p in paths {
        let (Some(hash), Some(hops)) = (p["hash"].as_str(), num(&p["hops"])) else { continue };
        let Some((a, what)) = peers.get(hash) else { continue };
        let via = txt(&p["interface"]);
        let hop = if hops == 1.0 { "1 hop".to_owned() } else { format!("{hops:.0} hops") };
        let props = vec![
            prop("Aspect", *what),
            prop("Destination", hash),
            prop("Path", format!("{hop} via {via}")),
            prop("Announced", time_ago(&a["updated_at"])),
        ];
        let i = g.nodes.len();
        g.nodes.push(node(hash.to_owned(), name_of(a), format!("{what}, {hop}"), props));
        cluster.push(if via.is_empty() { "Unknown interface".into() } else { via.clone() });
        if let Some(&from) = iface.get(&via) {
            link(&mut g, from, i);
        }
    }
    (g, cluster)
}

/// Star sizes: this device largest, interfaces next, peers one hop away larger than farther ones.
fn weights(g: &Graph) -> Vec<f32> {
    g.nodes.iter().map(|n| if n.id == ME { 60.0 } else if n.id.starts_with("if:") { 30.0 } else if n.note.ends_with(", 1 hop") { 8.0 } else { 2.0 }).collect()
}

fn rebuild(s: &mut Ui) {
    let me = txt(s.cfg("display_name"));
    let me = if me.is_empty() { DEVICE.to_owned() } else { me };
    let (g, cluster) = snapshot(&me, s.net.stats.as_deref().unwrap_or_default(), s.net.paths.as_deref().unwrap_or_default(), &s.net.peers);
    s.net.galaxy.update(&g, &cluster);
    (s.net.graph, s.net.cluster) = (g, cluster);
    reframe(s);
}

fn reframe(s: &mut Ui) {
    let n = &mut s.net;
    let zoom = n.view.map_or(1.0, |v| v.zoom);
    n.frame = n.galaxy.frame(&n.graph, Some(&weights(&n.graph)), zoom);
    match &mut n.view {
        Some(v) => v.clamp(&n.frame.bounds),
        None if n.size.0 > 0.0 && !n.graph.nodes.is_empty() => {
            n.view = Some(Viewport::fit(n.size, &n.frame.bounds));
            // Names depend on the zoom the fit chose.
            let zoom = n.view.map_or(1.0, |v| v.zoom);
            n.frame = n.galaxy.frame(&n.graph, Some(&weights(&n.graph)), zoom);
        }
        None => {}
    }
}

fn selected(s: &Ui) -> Option<usize> {
    s.net.selected.as_deref().and_then(|id| s.net.graph.node_index(id))
}

/// NetworkClient's actions: select a node, fold a cluster, open a chat, reload, auto update.
pub fn dispatch(s: &mut Ui, a: Action) {
    let e = entity(&a);
    match a.name {
        "select" => {
            let Some(i) = s.net.graph.node_index(&e) else { return };
            if let Some(c) = s.net.cluster.get(i).cloned() {
                s.net.galaxy.collapsed.remove(&c);
            }
            s.net.selected = Some(e);
            reframe(s);
            if let (Some(st), Some(v)) = (s.net.frame.star(i).map(around), s.net.view.as_mut()) {
                v.reveal(&st, &s.net.frame.bounds);
            }
        }
        "fold" => {
            if !s.net.galaxy.collapsed.remove(&e) {
                s.net.galaxy.collapsed.insert(e);
            }
            reframe(s);
        }
        "open_chat" => {
            let Some((ann, _)) = s.net.peers.get(&e) else { return };
            let peer = json!({"destination_hash": e, "display_name": ann["display_name"], "custom_display_name": ann["custom_display_name"], "lxmf_user_icon": ann["lxmf_user_icon"]});
            s.go(crate::shell::Screen::Messages);
            crate::screens::messages::select(s, peer);
        }
        "reload" => load(s),
        "auto" => s.net.auto ^= true,
        "fit" => {
            s.net.view = None;
            reframe(s);
        }
        _ => {}
    }
}

// ---- Camera: presentation only, kept in this view (no daemon, no controller action) ----

fn layout(s: &mut Ui, r: [f32; 4]) {
    if (s.net.size.0 - r[2]).abs() > 0.5 || (s.net.size.1 - r[3]).abs() > 0.5 {
        s.net.size = (r[2], r[3]);
        s.net.view = None;
        reframe(s);
    }
}

fn zoom(s: &mut Ui, factor: f32, at: Point) {
    let Some(v) = s.net.view.as_mut() else { return };
    v.zoom_at(factor, at, &s.net.frame.bounds);
    reframe(s);
}

fn pan(s: &mut Ui, dx: f32, dy: f32) {
    if let Some(v) = s.net.view.as_mut() {
        v.pan_by(dx, dy, &s.net.frame.bounds);
    }
}

fn key(s: &mut Ui, ev: &KeyEvent, _: &mut Tx) -> bool {
    let mid = pt(s.net.size.0 / 2.0, s.net.size.1 / 2.0);
    match &ev.key {
        Key::Left => pan(s, 40.0, 0.0),
        Key::Right => pan(s, -40.0, 0.0),
        Key::Up => pan(s, 0.0, 40.0),
        Key::Down => pan(s, 0.0, -40.0),
        Key::Text(t) if t == "+" || t == "=" => zoom(s, 1.25, mid),
        Key::Text(t) if t == "-" => zoom(s, 0.8, mid),
        Key::Text(t) if t == "0" => choose(&NETWORK, "fit", None)(s),
        Key::Escape if s.net.selected.is_some() => s.net.selected = None,
        _ => return false,
    }
    true
}

fn wheel(s: &mut Ui, e: WheelEvent, _: &mut Tx) -> bool {
    if e.precise || e.touch {
        pan(s, e.dx, e.dy);
    } else {
        zoom(s, (e.dy / 200.0).exp(), pt(e.x, e.y));
    }
    true
}

/// Dragging the background pans; a still press selects the star or unfolds the cluster it hits.
fn drag(s: &mut Ui, g: &mut Drag, _: &mut Tx) {
    let Some(v) = s.net.view else { return };
    match g.phase {
        Phase::Down => s.net.grab = v.pan,
        Phase::Move => pan(s, s.net.grab.x + g.dx - v.pan.x, s.net.grab.y + g.dy - v.pan.y),
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => match s.net.frame.hit(v.to_world(pt(g.x, g.y)), 6.0 / v.zoom) {
            Some(Target::Star(i)) => on(&NETWORK, "select", s.net.graph.nodes[i].id.clone())(s),
            Some(Target::Cluster(c)) => on(&NETWORK, "fold", s.net.frame.clusters[c].key.clone())(s),
            None => s.net.selected = None,
        },
        Phase::Up => {}
    }
}

// ---- The drawing ----

fn hues() -> [Color; 6] {
    [tone::accent(), tone::granted(), tone::network(), tone::warning(), tone::eyebrow(), tone::ok()]
}

fn disc(x: f32, y: f32, r: f32, sides: usize) -> Vec<[f32; 2]> {
    (0..=sides).map(|i| i as f32 * std::f32::consts::TAU / sides as f32).map(|a| [x + r * a.cos(), y + r * a.sin()]).collect()
}

fn online(n: &Node) -> Option<bool> {
    n.id.starts_with("if:").then(|| n.note == "Online")
}

fn shape(s: &Ui, v: Viewport) -> Shape {
    let (f, g, hue) = (&s.net.frame, &s.net.graph, hues());
    let mut sh = Shape::new();
    for c in &f.clusters {
        let p = v.to_screen(c.centre);
        let colour = hue[c.hue % hue.len()];
        let r = c.rim * v.zoom * if c.collapsed { 0.45 } else { 1.0 };
        sh = sh.fill(disc(p.x, p.y, r, 64), colour.alpha(if c.collapsed { 0.3 } else { 0.06 })).stroke(disc(p.x, p.y, c.rim * v.zoom, 64), 1.0, colour.alpha(0.45));
    }
    for l in &f.links {
        let (a, b) = (v.to_screen(l.a), v.to_screen(l.b));
        sh = sh.line([a.x, a.y], [b.x, b.y], (1.0 + (l.count as f32).ln()).min(4.0), LineCap::Round, tone::muted().alpha(if l.across { 0.35 } else { 0.22 }));
    }
    let sel = selected(s);
    for st in &f.stars {
        let p = v.to_screen(st.at);
        let r = (st.r * v.zoom).max(2.5);
        // Nomad Network nodes are diamonds, as MeshChat draws them as servers and peers as people.
        let sides = if g.nodes[st.node].note.starts_with(ASPECTS[1].1) { 4 } else { 14 };
        sh = sh.fill(disc(p.x, p.y, r * if sides == 4 { 1.3 } else { 1.0 }, sides), hue[f.clusters[st.cluster].hue % hue.len()]);
        // An interface's ring says online (green) or offline (red), as MeshChat's edge colours do.
        if let Some(on) = online(&g.nodes[st.node]) {
            sh = sh.stroke(disc(p.x, p.y, r + 3.0, 20), 2.0, if on { tone::granted() } else { tone::alert() });
        }
        if sel == Some(st.node) {
            sh = sh.stroke(disc(p.x, p.y, r + 6.0, 24), 3.0, tone::strong());
        }
    }
    sh
}

fn drawing(s: &Ui, v: Viewport) -> Vec<El> {
    let (f, g, hue) = (&s.net.frame, &s.net.graph, hues());
    let mut els = vec![canvas(shape(s, v)).absolute(0.0, 0.0).size(v.size.0, v.size.1).a11y_hidden()];
    let at: HashMap<usize, usize> = f.stars.iter().enumerate().map(|(k, st)| (st.node, k)).collect();
    let sel = selected(s);
    for c in &f.clusters {
        let p = v.to_screen(c.centre);
        let words = format!("{} · {}", c.key, c.members.len());
        let (r, w) = (c.rim * v.zoom, words.chars().count() as f32 * 7.0 + 22.0);
        let y = if c.collapsed { p.y - 11.0 } else if r > 40.0 { p.y - r + 4.0 } else { p.y - r - 24.0 };
        let state = if c.collapsed { "folded, press to unfold" } else { "press to fold" };
        els.push(
            row()
                .key(format!("cluster-{}", c.key))
                .absolute(p.x - w / 2.0, y)
                .size(w, 22.0)
                .center()
                .radius(11.0)
                .fill(rem::raised())
                .border(1.0, hue[c.hue % hue.len()])
                .child(text(words).font(rem::ui(12.0, 600.0)).color(tone::strong()))
                .role("button")
                .label(format!("{}, {} nodes, {state}", c.key, c.members.len()))
                .focusable(true)
                .press_on_return()
                .on_press(on(&NETWORK, "fold", c.key.clone())),
        );
        if c.collapsed {
            continue;
        }
        for &i in &c.members {
            let Some(st) = at.get(&i).map(|&k| &f.stars[k]) else { continue };
            let n = &g.nodes[i];
            let p = v.to_screen(st.at);
            let badge = s.net.peers.get(&n.id).and_then(|(a, _)| mdi::badge(&a["lxmf_user_icon"], 2.0 * (st.r * v.zoom).max(11.0)));
            let r = (st.r * v.zoom).max(if badge.is_some() { 11.0 } else { 7.0 });
            let on_it = sel == Some(i);
            let mut e = row().key(format!("star-{}", n.id)).absolute(p.x - r, p.y - r).size(2.0 * r, 2.0 * r).radius(r);
            if let Some(b) = badge {
                e = e.child(b);
            }
            if st.named || on_it {
                e = e.child(text(n.name.clone()).font(rem::ui(12.0, if on_it { 700.0 } else { 500.0 })).color(tone::strong()).absolute(2.0 * r + 4.0, r - 8.0).size(180.0, 16.0).a11y_hidden());
            }
            els.push(
                e.role("button")
                    .label(format!("{}, {}{}", n.name, n.note, if on_it { ", selected" } else { "" }))
                    .focusable(true)
                    .focus_selected(on_it)
                    .press_on_return()
                    .on_press(on(&NETWORK, "select", n.id.clone())),
            );
        }
    }
    els.push(text(format!("Zoom {:.0} %", v.zoom * 100.0)).font(rem::mono(12.0)).color(tone::muted()).absolute(10.0, v.size.1 - 24.0).live_region(LiveRegion::Polite));
    els
}

/// The selected node's facts, as MeshChat's tooltip has them, with Open chat for an LXMF peer.
fn details(s: &Ui) -> El {
    let mut c = rem::card("network-details", false).w(300.0).gap(8.0);
    let Some(i) = selected(s) else {
        return c.child(rem::muted("Press a node for its details. Press an interface's label to fold it."));
    };
    let n = &s.net.graph.nodes[i];
    c = c.child(rem::strong(n.name.clone())).child(rem::muted(n.note.clone()));
    for p in &n.properties {
        c = c.child(rem::field(p.name, text(p.value.clone()).font(rem::mono(12.5)).color(tone::text()).wrap()));
    }
    if s.net.peers.get(&n.id).is_some_and(|(_, w)| *w == ASPECTS[0].1) {
        c = c.child(rem::btn("Open chat", Btn::Cta, true, on(&NETWORK, "open_chat", n.id.clone())));
    }
    c
}

/// The controls (MeshChat's "Reticulum Network" box): reload, auto update and the interface count.
fn controls(s: &Ui) -> El {
    let stats = s.net.stats.as_deref().unwrap_or_default();
    let up = stats.iter().filter(|e| e["status"].as_bool() == Some(true)).count();
    let peers = s.net.graph.nodes.len().saturating_sub(1 + stats.len());
    let busy = s.net.pending > 0;
    let mut c = rem::card("network-controls", false)
        .w(300.0)
        .gap(8.0)
        .child(rem::eyebrow("Reticulum network"))
        .child(rem::muted(format!("Interfaces: {up} online, {} offline", stats.len() - up)))
        .child(rem::muted(format!("Peers with a path: {peers}")))
        .child(
            row()
                .gap(8.0)
                .child(rem::btn(if busy { "Updating…" } else { "Update" }, Btn::Plain, !busy, choose(&NETWORK, "reload", None)))
                .child(rem::btn(if s.net.auto { "Auto update: on" } else { "Auto update: off" }, Btn::Plain, true, choose(&NETWORK, "auto", None))),
        );
    if s.net.unsupported {
        c = c.child(rem::note("This daemon has no path table, so only interfaces are shown.", tone::warning()));
    }
    if let Some(e) = &s.net.error {
        c = c.child(rem::note(e.clone(), tone::alert()));
    }
    c.child(text("Tab moves between nodes; Return selects. Arrows pan, + and − zoom, 0 fits.").font(rem::ui(11.5, 500.0)).color(tone::muted()).wrap())
}

pub fn view(s: &Ui, _k: &Kit) -> El {
    let mut board = col().key("network").grow(1.0).h_full().min_h(320.0).shrink().on_layout(layout);
    if let Some(v) = s.net.view {
        let label = format!("Mesh network: {} nodes in {} clusters", s.net.frame.stars.len(), s.net.frame.clusters.len());
        board = board.role("group").label(label).focusable(true).clip_rounded(16.0).children(drawing(s, v)).on_key(key).on_wheel(wheel).on_drag(drag);
    } else if s.net.pending > 0 || s.net.size.0 == 0.0 {
        board = board.center().child(rem::muted("Reading the network…"));
    }
    let side = col().gap(12.0).child(controls(s)).child(details(s));
    screen(row().w_full().h_full().gap(12.0).child(rem::panel("network-panel").grow(1.0).h_full().padding(0.0).child(board)).child(side), Vec::new())
}

/// Headless scene: two interfaces (one with a spawned client), 36 announced peers with paths.
pub fn scene_network(s: &mut Ui) {
    crate::scenes::lists(s);
    s.go(crate::shell::Screen::Network);
    let stats = json!({"interface_stats": {"interfaces": [
        {"name": "R3AKT Server", "type": "backbone_client", "status": true, "txb": 22892, "rxb": 1787112},
        {"name": "Local UDP", "type": "udp", "status": true},
        {"name": "RNode 868", "type": "rnode", "status": false},
    ]}});
    let names = ["Crows nest", "Base", "Bridge", "Ops room", "Relay 7", "Field kit", "Medic", "Rover", "Tower", "Harbour", "Depot", "Ridge"];
    let mut paths = Vec::new();
    let mut lxmf = Vec::new();
    let mut nomad = Vec::new();
    for i in 0..36u32 {
        let h = format!("{i:02x}{}", "5a".repeat(15));
        let via = if i % 5 == 0 { "Local UDP" } else { "R3AKT Server" };
        paths.push(json!({"hash": h, "hops": 1 + i % 4, "interface": via}));
        let icon = if i % 3 == 1 { json!({"icon_name": "account-hard-hat", "foreground_colour": "#ffffff", "background_colour": "#1597ee"}) } else { Json::Null };
        let a = json!({"destination_hash": h, "display_name": format!("{} {}", names[i as usize % names.len()], i / 12 + 1), "updated_at": "1796063860", "lxmf_user_icon": icon});
        if i % 9 == 4 { nomad.push(a) } else { lxmf.push(a) }
    }
    s.answer("/api/v1/interface-stats", Reply::Ok(stats));
    s.answer("/api/v1/path-table", Reply::Ok(json!({"path_table": paths})));
    s.answer("/api/v1/announces?aspect=lxmf.delivery", Reply::Ok(json!({"announces": lxmf})));
    s.answer("/api/v1/announces?aspect=nomadnetwork.node", Reply::Ok(json!({"announces": nomad})));
    s.net.selected = Some(format!("01{}", "5a".repeat(15)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peers() -> HashMap<String, (Json, &'static str)> {
        let a = |h: &str, n: &str| (h.to_owned(), (json!({"destination_hash": h, "display_name": n, "custom_display_name": null, "updated_at": "1796063860"}), ASPECTS[0].1));
        HashMap::from([a("aa", "Crows nest"), a("bb", "Base"), a("cc", "Unrouted")])
    }

    #[test]
    fn the_snapshot_links_peers_to_the_interface_their_path_uses() {
        let stats = [json!({"name": "R3AKT Server", "type": "backbone_client", "status": true}), json!({"name": "client 1", "parent_interface_name": "R3AKT Server", "status": false})];
        let paths = [
            json!({"hash": "aa", "hops": 1, "interface": "R3AKT Server"}),
            json!({"hash": "bb", "hops": 4, "interface": "client 1"}),
            json!({"hash": "dd", "hops": 2, "interface": "R3AKT Server"}),
            json!({"hash": "cc", "hops": null, "interface": "R3AKT Server"}),
        ];
        let (g, c) = snapshot("K0rv0", &stats, &paths, &peers());
        let names: Vec<&str> = g.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["K0rv0", "R3AKT Server", "client 1", "Crows nest", "Base"], "no announce or no hops: not shown");
        assert_eq!(c, ["This device", "R3AKT Server", "client 1", "R3AKT Server", "client 1"]);
        let ends: Vec<(&str, &str)> = g.edges.iter().map(|e| (g.nodes[e.from].id.as_str(), g.nodes[e.to].id.as_str())).collect();
        assert_eq!(ends, [("me", "if:R3AKT Server"), ("if:R3AKT Server", "if:client 1"), ("if:R3AKT Server", "aa"), ("if:client 1", "bb")]);
        assert_eq!(g.nodes[3].note, "LXMF peer, 1 hop");
        assert_eq!(g.nodes[4].properties[2].value, "4 hops via client 1");
        assert_eq!(weights(&g), [60.0, 30.0, 30.0, 8.0, 2.0]);
    }

    #[test]
    fn a_peer_with_a_custom_icon_gets_a_badge() {
        assert!(mdi::badge(&json!({"icon_name": "radio-tower", "foreground_colour": "#fff", "background_colour": "#000"}), 22.0).is_some());
        assert!(mdi::badge(&Json::Null, 22.0).is_none());
        assert!(mdi::badge(&json!({"icon_name": ""}), 22.0).is_none());
    }

    #[test]
    fn without_a_path_table_only_interfaces_show() {
        let (g, c) = snapshot("me", &[json!({"name": "LAN", "status": true})], &[], &peers());
        assert_eq!((g.nodes.len(), g.edges.len(), c.len()), (2, 1, 2));
    }
}
