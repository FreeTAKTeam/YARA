//! Mesh network (MeshChat's `NetworkVisualiser`), opened from the masthead's Mesh tile: this device,
//! its interfaces, and the LXMF peers and Nomad Network nodes the daemon has a path to, each behind
//! the interface it is reached through. Drawn as a galaxy (DigitalRust GalaxyView): one cluster per
//! interface, its peers around it. The daemon owns the facts (`/api/v1/interface-stats`,
//! `/api/v1/path-table`, `/api/v1/announces`); this view only places them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::Ui;
use crate::controllers::{NETWORK, choose, entity, on};
use crate::daemon::{Reply, Req};
use crate::rem::{self, Btn, tone};
use crate::screens::settings::{err_text, num, screen, stat, time_ago, txt};
use digitalrust_client_core::controller::Action;
use dionysus_visualization::galaxy::{Frame, Galaxy, Target, around};
use dionysus_visualization::{Edge, EdgeKind, Graph, MAX_ZOOM, Node, Point, Property, Viewport, pt};
use rune::{Color, Drag, El, Key, KeyEvent, LineCap, LiveRegion, Phase, Shape, Tx, WheelEvent, canvas, col, row, text};
use rune_kit::Kit;
use serde_json::{Value as Json, json};

/// This device's node id and cluster.
const ME: &str = "me";
const DEVICE: &str = "This device";
/// The aspects the view tells apart: the aspect, what it is called, and its star's sides (shape as
/// well as colour, so the two never rest on colour alone). LXMF peers are round, as MeshChat draws
/// people; Nomad Network nodes diamonds, as it draws servers.
const KINDS: [(&str, &str, usize); 4] =
    [("lxmf.delivery", "LXMF peer", 14), ("nomadnetwork.node", "Nomad Network node", 4), ("lxmf.propagation", "Propagation node", 6), ("lxst.telephony", "Telephony", 3)];
/// Any other aspect, or none given (a daemon whose announces omit `aspect`): a plain peer.
const PEER: usize = KINDS.len();

/// The kind (index into [`KINDS`], or [`PEER`]) of an announce, by its own `aspect`.
pub fn kind(a: &Json) -> usize {
    let aspect = a["aspect"].as_str().unwrap_or_default();
    KINDS.iter().position(|(k, _, _)| *k == aspect).unwrap_or(PEER)
}

fn kind_name(k: usize) -> &'static str {
    KINDS.get(k).map_or("Peer", |(_, n, _)| n)
}

fn kind_sides(k: usize) -> usize {
    KINDS.get(k).map_or(8, |(_, _, s)| *s)
}

/// A kind's colour, before an announce's age lightens or darkens it.
fn kind_colour(k: usize) -> Color {
    [tone::accent(), tone::warning(), tone::granted(), tone::network()].get(k).copied().unwrap_or_else(tone::muted)
}
/// MeshChat's auto update period.
const EVERY: f64 = 5.0;
/// How fast (radians per second) a star next to its cluster's centre turns; farther ones turn slower.
const SPIN: f32 = 0.12;
/// Depth layers: this device and its interfaces, then peers by hop count, the last layer holding
/// everything at least this many hops away.
const LAYERS: u32 = 6;
/// Zoom, as a share of the fitted zoom, from one level to the next: zooming in by this much brings
/// the next hop to the front.
const STEP: f32 = 0.35;
/// Below this level the whole network is the galaxy: each cluster a translucent bubble with only its
/// first hop showing through. The fitted view starts here.
const GALAXY: f32 = 0.5;
/// The opacity of the layer just behind the one in front: there, but plainly not in scope.
const FAINT: f32 = 0.12;
/// From this opacity a star is in scope: named, focusable and pressable.
const IN_SCOPE: f32 = 0.5;
/// A peer that last announced this long ago (seconds) or longer is almost black.
const STALE: f64 = 12.0 * 3600.0;

/// How bright a peer is `age` seconds after its last announce, 1 to 0: full just after, then
/// dimming fast at first and slower later, to 0 at [`STALE`].
pub fn brightness(age: f64) -> f32 {
    1.0 - (age / STALE).clamp(0.0, 1.0).sqrt() as f32
}

/// A star's colour at `brightness`: its cluster colour at the middle, almost white when bright,
/// almost black when dark.
pub fn shade(colour: Color, brightness: f32) -> Color {
    if brightness >= 0.5 { colour.mix(Color::WHITE, (brightness - 0.5) * 2.0 * 0.85) } else { colour.mix(Color::BLACK, (0.5 - brightness) * 2.0 * 0.92) }
}

/// Peer `id`'s brightness now, by its last announce; None for this device and its interfaces.
fn lit(s: &Ui, id: &str) -> Option<f32> {
    let at = s.net.peers.get(id).and_then(|a| num(&a["updated_at"]))?;
    Some(brightness(crate::chat::now() as f64 - at))
}

static STILL: AtomicBool = AtomicBool::new(false);

/// The system's Reduce Motion, read where the window is known: the galaxy then stands still.
pub fn set_still(on: bool) {
    STILL.store(on, Ordering::Relaxed);
}

/// Whether the galaxy turns now (the window redraws each frame while it does): on screen, with
/// stars, and motion allowed. Headless scenes (no daemon link) stand still, so their screenshots
/// settle and repeat.
pub fn moving(s: &Ui) -> bool {
    s.link.is_some() && s.screen == crate::shell::Screen::Network && !STILL.load(Ordering::Relaxed) && !s.net.frame.stars.is_empty()
}

/// How far in the zoom is: 0 at the fitted view, one more for each [`STEP`] closer. Below
/// [`GALAXY`] it is the galaxy; from there the hop at the front is this level, at least 1.
pub fn level(s: &Ui) -> f32 {
    s.net.view.map_or(0.0, |v| (v.zoom / s.net.fit.max(0.01) - 1.0) / STEP)
}

/// The hop at the front at `level`, None at the galaxy level.
fn front(level: f32) -> Option<f32> {
    (level >= GALAXY).then(|| level.clamp(1.0, LAYERS as f32))
}

/// A node's depth: 0 for this device and its interfaces, else its hop count, at most [`LAYERS`].
pub fn depth(n: &Node) -> u32 {
    if n.id == ME || n.id.starts_with("if:") {
        return 0;
    }
    // The note ends in "N hop" or "N hops" (see `snapshot`).
    let hops = n.note.rsplit(", ").next().and_then(|h| h.split(' ').next()).and_then(|h| h.parse().ok()).unwrap_or(LAYERS);
    hops.clamp(1, LAYERS)
}

/// How much of a star at `depth` shows at `level`. This device and its interfaces always. At the
/// galaxy level the first hop, through the bubbles. Then the hop at the front fully, the next one
/// faded in the distance, nothing farther; hops you zoomed past fade out behind you.
pub fn fade(depth: u32, level: f32) -> f32 {
    if depth == 0 {
        return 1.0;
    }
    let Some(front) = front(level) else { return if depth == 1 { 0.8 } else { 0.0 } };
    let ahead = depth as f32 - front;
    if ahead < 0.0 {
        (1.0 + ahead).max(0.0)
    } else if ahead <= 1.0 {
        1.0 - (1.0 - FAINT) * ahead
    } else {
        (FAINT * (2.0 - ahead)).max(0.0)
    }
}

/// `f` at time `t`: each star turned about its cluster's centre, inner and nearer ones faster, as a
/// galaxy turns. A star keeps its distance from the centre, so it never leaves its rim; links follow.
pub fn spun(f: &Frame, g: &Graph, t: f64) -> Frame {
    let mut out = f.clone();
    let mut moved: HashMap<(u32, u32), Point> = HashMap::new();
    for st in &mut out.stars {
        let c = f.clusters[st.cluster].centre;
        let (dx, dy) = (st.at.x - c.x, st.at.y - c.y);
        let far = depth(&g.nodes[st.node]).max(1) as f32;
        let speed = SPIN * 40.0 / (40.0 + dx.hypot(dy)) / (0.5 + 0.5 * far);
        let (sin, cos) = ((t * f64::from(speed)).rem_euclid(std::f64::consts::TAU) as f32).sin_cos();
        let to = pt(c.x + dx * cos - dy * sin, c.y + dx * sin + dy * cos);
        moved.insert((st.at.x.to_bits(), st.at.y.to_bits()), to);
        st.at = to;
    }
    let follow = |p: &mut Point| {
        if let Some(&to) = moved.get(&(p.x.to_bits(), p.y.to_bits())) {
            *p = to;
        }
    };
    for l in &mut out.links {
        follow(&mut l.a);
        follow(&mut l.b);
    }
    out
}

/// The stars in scope now (in front, or selected): the ones a press can land on.
fn in_scope(s: &Ui) -> Frame {
    let (mut f, alpha) = shown(s);
    let mut a = alpha.into_iter();
    f.stars.retain(|_| a.next().is_some_and(|a| a >= IN_SCOPE));
    f
}

/// The zoom that puts `level` in front: the fitted zoom at the galaxy level (0), one [`STEP`] more
/// for each hop.
fn zoom_for(fit: f32, level: u32) -> f32 {
    fit * (1.0 + STEP * level as f32)
}

/// `f` keeping only the stars that show at `level` (and the selected one), each with its opacity;
/// links to a star not shown go too.
pub fn layered(mut f: Frame, g: &Graph, level: f32, sel: Option<usize>) -> (Frame, Vec<f32>) {
    let key = |p: Point| (p.x.to_bits(), p.y.to_bits());
    let mut gone = std::collections::HashSet::new();
    let mut alpha = Vec::new();
    f.stars.retain(|st| {
        let a = if sel == Some(st.node) { 1.0 } else { fade(depth(&g.nodes[st.node]), level) };
        if a <= 0.0 {
            gone.insert(key(st.at));
            return false;
        }
        alpha.push(a);
        true
    });
    f.links.retain(|l| !gone.contains(&key(l.a)) && !gone.contains(&key(l.b)));
    (f, alpha)
}

/// The frame as drawn now, with each star's opacity: turning unless the galaxy stands still, and
/// only the layers the zoom is at.
fn shown(s: &Ui) -> (Frame, Vec<f32>) {
    let f = if moving(s) { spun(&s.net.frame, &s.net.graph, s.now) } else { s.net.frame.clone() };
    layered(f, &s.net.graph, level(s), selected(s))
}

#[derive(Default)]
pub struct State {
    stats: Option<Vec<Json>>,
    paths: Option<Vec<Json>>,
    /// Destination hash → its latest announce.
    peers: HashMap<String, Json>,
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
    /// The zoom that fits the whole network: farther layers show as the zoom passes it.
    fit: f32,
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

/// Reads stats, the path table and the announces, then rebuilds once all three answered.
pub fn load(s: &mut Ui) {
    if s.net.pending > 0 {
        return;
    }
    s.net.pending = 3;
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
    // One list of every aspect, each announce saying its own: a daemon may ignore `?aspect=`
    // (YARA's Rust daemon does), so asking per aspect would label everything as the last asked.
    s.fetch(Req::get("/api/v1/announces?limit=5000"), |s, r| {
        if let Some(list) = r.json().and_then(|j| j["announces"].as_array()) {
            s.net.peers = list.iter().filter_map(|a| Some((a["destination_hash"].as_str()?.to_owned(), a.clone()))).collect();
        }
        landed(s);
    });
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
pub fn snapshot(me: &str, stats: &[Json], paths: &[Json], peers: &HashMap<String, Json>) -> (Graph, Vec<String>) {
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
        let Some(a) = peers.get(hash) else { continue };
        let what = kind_name(kind(a));
        let via = txt(&p["interface"]);
        let hop = if hops == 1.0 { "1 hop".to_owned() } else { format!("{hops:.0} hops") };
        let props = vec![
            prop("Aspect", a["aspect"].as_str().map_or(what.to_owned(), |k| format!("{what} ({k})"))),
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

/// Star sizes: this device largest, interfaces next, then peers, smaller the more hops away.
fn weights(g: &Graph) -> Vec<f32> {
    g.nodes.iter().map(|n| if n.id == ME { 60.0 } else if n.id.starts_with("if:") { 30.0 } else { 10.0 / depth(n) as f32 }).collect()
}

fn rebuild(s: &mut Ui) {
    let me = txt(s.cfg("display_name"));
    let me = if me.is_empty() { DEVICE.to_owned() } else { me };
    let (g, cluster) = snapshot(&me, s.net.stats.as_deref().unwrap_or_default(), s.net.paths.as_deref().unwrap_or_default(), &s.net.peers);
    s.net.galaxy.update(&g, &cluster);
    (s.net.graph, s.net.cluster) = (g, cluster);
    reframe(s);
}

fn frame_at(n: &State, zoom: f32) -> Frame {
    n.galaxy.frame(&n.graph, Some(&weights(&n.graph)), zoom)
}

fn reframe(s: &mut Ui) {
    let n = &mut s.net;
    let zoom = n.view.map_or(1.0, |v| v.zoom);
    n.frame = frame_at(n, zoom);
    match &mut n.view {
        Some(v) => v.clamp(&n.frame.bounds),
        None if n.size.0 > 0.0 && !n.graph.nodes.is_empty() => {
            n.view = Some(Viewport::fit(n.size, &n.frame.bounds));
            // Names depend on the zoom the fit chose.
            let zoom = n.view.map_or(1.0, |v| v.zoom);
            n.fit = zoom;
            n.frame = frame_at(n, zoom);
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
            // At the galaxy level a bubble opens by zooming into it, centred, to the first hop.
            let (bounds, galaxy, fit) = (s.net.frame.bounds, front(level(s)).is_none(), s.net.fit);
            let centre = s.net.frame.clusters.iter().find(|c| c.key == e).map(|c| c.centre);
            if let (Some(v), Some(c), true) = (s.net.view.as_mut(), centre, galaxy) {
                v.zoom_at(zoom_for(fit, 1) / v.zoom, v.to_screen(c), &bounds);
                let at = v.to_screen(c);
                v.pan_by(v.size.0 / 2.0 - at.x, v.size.1 / 2.0 - at.y, &bounds);
                s.net.galaxy.collapsed.remove(&e);
                reframe(s);
                return;
            }
            if !s.net.galaxy.collapsed.remove(&e) {
                s.net.galaxy.collapsed.insert(e);
            }
            reframe(s);
        }
        "open_chat" => {
            let Some(ann) = s.net.peers.get(&e) else { return };
            let peer = json!({"destination_hash": e, "display_name": ann["display_name"], "custom_display_name": ann["custom_display_name"], "lxmf_user_icon": ann["lxmf_user_icon"]});
            s.go(crate::shell::Screen::Messages);
            crate::screens::messages::select(s, peer);
        }
        "level" => {
            let Ok(l) = e.parse::<u32>() else { return };
            match s.net.view.as_mut() {
                // The galaxy is the fitted view, centred as when it opened.
                Some(_) if l == 0 => s.net.view = None,
                Some(v) => {
                    let mid = pt(v.size.0 / 2.0, v.size.1 / 2.0);
                    v.zoom_at(zoom_for(s.net.fit, l) / v.zoom, mid, &s.net.frame.bounds);
                }
                None => return,
            }
            reframe(s);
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
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 && front(level(s)).is_none() => {
            // At the galaxy level a press anywhere in a bubble zooms into it.
            let w = v.to_world(pt(g.x, g.y));
            match s.net.frame.clusters.iter().find(|c| (w.x - c.centre.x).hypot(w.y - c.centre.y) <= c.rim) {
                Some(c) => on(&NETWORK, "fold", c.key.clone())(s),
                None => s.net.selected = None,
            }
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => match in_scope(s).hit(v.to_world(pt(g.x, g.y)), 6.0 / v.zoom) {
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

fn shape(s: &Ui, f: &Frame, alpha: &[f32], v: Viewport) -> Shape {
    let (g, hue) = (&s.net.graph, hues());
    let bubbles = front(level(s)).is_none();
    let mut sh = Shape::new();
    for c in &f.clusters {
        let p = v.to_screen(c.centre);
        let colour = hue[c.hue % hue.len()];
        let r = c.rim * v.zoom * if c.collapsed && !bubbles { 0.45 } else { 1.0 };
        sh = sh.fill(disc(p.x, p.y, r, 64), colour.alpha(if bubbles { 0.16 } else if c.collapsed { 0.3 } else { 0.06 })).stroke(disc(p.x, p.y, c.rim * v.zoom, 64), if bubbles { 1.5 } else { 1.0 }, colour.alpha(if bubbles { 0.7 } else { 0.45 }));
    }
    // A link is as faint as its fainter star.
    let seen: HashMap<(u32, u32), f32> = f.stars.iter().zip(alpha).map(|(st, &a)| ((st.at.x.to_bits(), st.at.y.to_bits()), a)).collect();
    let of = |p: Point| seen.get(&(p.x.to_bits(), p.y.to_bits())).copied().unwrap_or(1.0);
    for l in &f.links {
        let (a, b) = (v.to_screen(l.a), v.to_screen(l.b));
        let fade = of(l.a).min(of(l.b));
        sh = sh.line([a.x, a.y], [b.x, b.y], (1.0 + (l.count as f32).ln()).min(4.0), LineCap::Round, tone::muted().alpha(fade * if l.across { 0.35 } else { 0.22 }));
    }
    let sel = selected(s);
    // Farthest layer first, so nearer stars are drawn over farther ones.
    let mut order: Vec<usize> = (0..f.stars.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(depth(&g.nodes[f.stars[k].node])));
    for k in order {
        let st = &f.stars[k];
        let p = v.to_screen(st.at);
        let r = (st.r * v.zoom).max(2.5);
        let id = &g.nodes[st.node].id;
        // A peer is coloured by its aspect; this device and its interfaces by their cluster.
        let peer = s.net.peers.get(id).map(kind);
        let colour = peer.map_or(hue[f.clusters[st.cluster].hue % hue.len()], kind_colour);
        // As faint as its layer is out of scope; almost white when the peer announced just now,
        // almost black (no glow, a thin ring in its own colour) after 12 hours.
        let a = alpha[k];
        let b = lit(s, id);
        let (core, glow) = b.map_or((colour, 1.0), |b| (shade(colour, b), b));
        sh = sh.fill(disc(p.x, p.y, r * 2.4, 24), core.alpha(0.14 * a * glow)).fill(disc(p.x, p.y, r * 1.5, 24), core.alpha(0.24 * a * glow));
        let sides = peer.map_or(14, kind_sides);
        let star = disc(p.x, p.y, r * if sides < 8 { 1.3 } else { 1.0 }, sides);
        sh = sh.fill(star.clone(), core.alpha(a));
        if b.is_some_and(|b| b < 0.35) {
            sh = sh.stroke(star, 1.0, colour.alpha(0.45 * a));
        }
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
    let (f, alpha) = shown(s);
    let (f, g, hue) = (&f, &s.net.graph, hues());
    let mut els = vec![canvas(shape(s, f, &alpha, v)).absolute(0.0, 0.0).size(v.size.0, v.size.1).a11y_hidden()];
    let at: HashMap<usize, usize> = f.stars.iter().enumerate().map(|(k, st)| (st.node, k)).collect();
    let sel = selected(s);
    let lv = level(s);
    let galaxy = front(lv).is_none();
    for c in &f.clusters {
        let p = v.to_screen(c.centre);
        let colour = hue[c.hue % hue.len()];
        // The label: a translucent disc holding the node count, the cluster's name beside it.
        let (d, r) = (26.0, c.rim * v.zoom);
        let w = d + 6.0 + c.key.chars().count() as f32 * 7.2;
        let y = if c.collapsed { p.y - d / 2.0 } else if r > 40.0 { p.y - r + 4.0 } else { p.y - r - d - 2.0 };
        let state = if galaxy { "press to zoom in" } else if c.collapsed { "folded, press to unfold" } else { "press to fold" };
        let count = row().size(d, d).radius(d / 2.0).center().fill(colour.alpha(0.32)).border(1.0, colour.alpha(0.75)).child(text(c.members.len().to_string()).font(rem::ui(11.5, 700.0)).color(tone::strong()));
        els.push(
            row()
                .key(format!("cluster-{}", c.key))
                .absolute(p.x - w / 2.0, y)
                .size(w, d)
                .gap(6.0)
                .center_y()
                .child(count)
                .child(text(c.key.clone()).font(rem::ui(12.5, 600.0)).color(tone::strong()))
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
            // Out of scope (a faint layer): drawn, but neither named nor pressable.
            let Some(st) = at.get(&i).filter(|&&k| alpha[k] >= IN_SCOPE).map(|&k| &f.stars[k]) else { continue };
            let n = &g.nodes[i];
            let p = v.to_screen(st.at);
            let r = (st.r * v.zoom).max(7.0);
            let on_it = sel == Some(i);
            let mut e = row().key(format!("star-{}", n.id)).absolute(p.x - r, p.y - r).size(2.0 * r, 2.0 * r).radius(r);
            if (st.named && !galaxy) || on_it {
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
    // Jump to a level: the galaxy, or a hop in front. A hop the zoom cannot reach here is greyed.
    let now = front(lv).map(|h| h.round() as u32).unwrap_or(0);
    let deepest = g.nodes.iter().map(depth).max().unwrap_or(0);
    let pick = |l: u32| {
        let name = if l == 0 { "Galaxy".to_owned() } else { format!("Hop {l}") };
        rem::btn(&name, if l == now { Btn::Cta } else { Btn::Plain }, l == 0 || zoom_for(s.net.fit, l) <= MAX_ZOOM + 0.001, on(&NETWORK, "level", l.to_string()))
    };
    els.push((0..=deepest).fold(row().key("levels").absolute(12.0, 12.0).gap(6.0).role("group").label("Level"), |r, l| r.child(pick(l))));
    let at_level = front(lv).map_or("Galaxy".to_owned(), |h| format!("Hop {} in front", h.round()));
    els.push(text(format!("Zoom {:.0} % · {at_level}", v.zoom * 100.0)).font(rem::mono(12.0)).color(tone::muted()).absolute(10.0, v.size.1 - 24.0).live_region(LiveRegion::Polite));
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
    // An LXMF peer, or one whose aspect the daemon does not say (most announces are LXMF peers).
    if s.net.peers.get(&n.id).is_some_and(|a| matches!(kind(a), 0 | PEER)) {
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
    // The legend: each kind on the map, its colour and shape's name, and how many.
    let mut count = [0usize; PEER + 1];
    for n in &s.net.graph.nodes {
        if let Some(a) = s.net.peers.get(&n.id) {
            count[kind(a)] += 1;
        }
    }
    let shown: Vec<(usize, usize)> = count.iter().copied().enumerate().filter(|(_, n)| *n > 0).collect();
    for pair in shown.chunks(2) {
        c = c.child(pair.iter().fold(row().gap(8.0), |r, &(k, n)| {
            let dot = row().size(10.0, 10.0).radius(if kind_sides(k) < 8 { 2.0 } else { 5.0 }).fill(kind_colour(k));
            r.child(row().w(126.0).gap(6.0).center_y().child(dot).child(text(format!("{} · {n}", kind_name(k))).font(rem::ui(12.0, 500.0)).color(tone::muted())))
        }));
    }
    if count[PEER] > 0 && count[..PEER].iter().all(|&n| n == 0) {
        c = c.child(text("This daemon does not say each announce's aspect, so peers are not told apart.").font(rem::ui(11.5, 500.0)).color(tone::muted()).wrap());
    }
    if s.net.unsupported {
        c = c.child(rem::note("This daemon has no path table, so only interfaces are shown.", tone::warning()));
    }
    if let Some(e) = &s.net.error {
        c = c.child(rem::note(e.clone(), tone::alert()));
    }
    c.child(text("Tab moves between nodes; Return selects. Zoom in, or pick a level, to bring farther hops to the front. Arrows pan, + and − zoom, 0 fits.").font(rem::ui(11.5, 500.0)).color(tone::muted()).wrap())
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
    let mut announces = Vec::new();
    for i in 0..36u32 {
        let h = format!("{i:02x}{}", "5a".repeat(15));
        let via = if i % 5 == 0 { "Local UDP" } else { "R3AKT Server" };
        paths.push(json!({"hash": h, "hops": 1 + i % 4, "interface": via}));
        // Announced from just now to 17.5 hours ago, so every brightness shows.
        let when = crate::chat::now() - u64::from(i) * 1800;
        let aspect = match i % 12 {
            4 => json!("nomadnetwork.node"),
            7 => json!("lxmf.propagation"),
            10 => json!("lxst.telephony"),
            11 => Json::Null,
            _ => json!("lxmf.delivery"),
        };
        announces.push(json!({"destination_hash": h, "aspect": aspect, "display_name": format!("{} {}", names[i as usize % names.len()], i / 12 + 1), "updated_at": when.to_string()}));
    }
    s.answer("/api/v1/interface-stats", Reply::Ok(stats));
    s.answer("/api/v1/path-table", Reply::Ok(json!({"path_table": paths})));
    s.answer("/api/v1/announces", Reply::Ok(json!({"announces": announces})));
    s.net.selected = Some(format!("01{}", "5a".repeat(15)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peers() -> HashMap<String, Json> {
        let a = |h: &str, n: &str| (h.to_owned(), json!({"destination_hash": h, "aspect": "lxmf.delivery", "display_name": n, "custom_display_name": null, "updated_at": "1796063860"}));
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
        assert_eq!(weights(&g), [60.0, 30.0, 30.0, 10.0, 2.5], "4 hops: the farthest layer");
    }

    fn sample() -> State {
        let stats = [json!({"name": "LAN", "status": true}), json!({"name": "WAN", "status": true})];
        let paths = [json!({"hash": "aa", "hops": 1, "interface": "LAN"}), json!({"hash": "bb", "hops": 3, "interface": "WAN"}), json!({"hash": "cc", "hops": 2, "interface": "LAN"})];
        let mut n = State::default();
        let (g, c) = snapshot("me", &stats, &paths, &peers());
        n.galaxy.update(&g, &c);
        (n.graph, n.cluster) = (g, c);
        n
    }

    #[test]
    fn stars_turn_inside_their_cluster_and_links_follow() {
        let n = sample();
        let f = frame_at(&n, 1.0);
        assert_eq!(spun(&f, &n.graph, 0.0), f);
        let later = spun(&f, &n.graph, 7.5);
        let dist = |p: Point, q: Point| (p.x - q.x).hypot(p.y - q.y);
        for (a, b) in f.stars.iter().zip(&later.stars) {
            let c = f.clusters[a.cluster].centre;
            assert!((dist(a.at, c) - dist(b.at, c)).abs() < 0.01, "a star keeps its orbit");
            assert!(dist(a.at, c) < 1.0 || dist(a.at, b.at) > 0.1, "and moves along it");
        }
        let ends = |f: &Frame| f.links.iter().flat_map(|l| [l.a, l.b]).all(|p| f.stars.iter().any(|s| dist(s.at, p) < 0.01) || f.clusters.iter().any(|c| dist(c.centre, p) < 0.01));
        assert!(ends(&later), "every link still ends on a star");
    }

    #[test]
    fn farther_peers_show_as_the_zoom_reaches_them() {
        let n = sample();
        let f = frame_at(&n, 1.0);
        // me, LAN, WAN, aa (1 hop), cc (2 hops), bb (3 hops): each peer's opacity at a level.
        let peers = |level, sel| {
            let (f, a) = layered(f.clone(), &n.graph, level, sel);
            let mut out: Vec<(String, f32)> = f.stars.iter().zip(a).map(|(s, a)| (n.graph.nodes[s.node].id.clone(), (a * 100.0).round() / 100.0)).filter(|(id, _)| id.len() == 2 && id != "me").collect();
            out.sort_by(|x, y| x.0.cmp(&y.0));
            out
        };
        let o = |id: &str, a: f32| (id.to_owned(), a);
        assert_eq!(peers(0.0, None), [o("aa", 0.8)], "galaxy: the first hop through the bubbles");
        assert_eq!(peers(1.0, None), [o("aa", 1.0), o("cc", FAINT)], "hop 1 in front, hop 2 faint in the distance");
        assert_eq!(peers(2.0, None), [o("bb", FAINT), o("cc", 1.0)], "hop 2 in front, hop 3 faint, hop 1 passed");
        assert!(FAINT < IN_SCOPE && zoom_for(0.8, 0) == 0.8 && zoom_for(1.0, 2) == 1.0 + 2.0 * STEP);
        assert_eq!(peers(3.0, None), [o("bb", 1.0)]);
        assert!(peers(1.5, None).iter().all(|(_, a)| *a > 0.0 && *a < 1.0), "between levels every layer is mid-fade");
        assert!(peers(0.0, n.graph.node_index("bb")).contains(&o("bb", 1.0)), "the selected star always shows");
        assert_eq!(fade(0, 4.0), 1.0, "this device and its interfaces always show");
        let (_, a) = layered(f.clone(), &n.graph, 9.0, None);
        assert!(a.len() >= 3, "zoomed past the last layer, it stays in front");
    }

    #[test]
    fn a_fresh_announce_is_bright_and_a_stale_one_almost_dark() {
        assert_eq!(brightness(0.0), 1.0);
        assert!(brightness(10.0 * 60.0) > 0.8, "minutes ago: very bright");
        assert!(brightness(3600.0) > brightness(6.0 * 3600.0));
        assert_eq!((brightness(STALE), brightness(3.0 * STALE)), (0.0, 0.0), "12 hours or more: dark");
        let blue = rune::color::hex("#3b82f6").unwrap();
        assert!(shade(blue, 1.0).luminance() > 0.8, "newest: almost white");
        assert!(shade(blue, 0.0).luminance() < 0.02, "oldest: almost black");
        assert_eq!(shade(blue, 0.5), blue);
    }

    #[test]
    fn each_peer_is_told_apart_by_its_own_aspect() {
        assert_eq!(kind(&json!({"aspect": "nomadnetwork.node"})), 1);
        assert_eq!(kind(&json!({"aspect": "lxmf.delivery"})), 0);
        assert_eq!(kind(&json!({"aspect": "rnstransport.probe"})), PEER, "an aspect the view does not know");
        assert_eq!(kind(&json!({})), PEER, "a daemon that does not say");
        let mut p = peers();
        p.get_mut("bb").unwrap()["aspect"] = json!("nomadnetwork.node");
        let paths = [json!({"hash": "aa", "hops": 1, "interface": "LAN"}), json!({"hash": "bb", "hops": 2, "interface": "LAN"})];
        let (g, _) = snapshot("me", &[json!({"name": "LAN", "status": true})], &paths, &p);
        let notes: Vec<&str> = g.nodes.iter().map(|n| n.note.as_str()).collect();
        assert_eq!(notes[2..], ["LXMF peer, 1 hop", "Nomad Network node, 2 hops"]);
        assert_eq!(g.nodes[3].properties[0].value, "Nomad Network node (nomadnetwork.node)");
    }

    #[test]
    fn without_a_path_table_only_interfaces_show() {
        let (g, c) = snapshot("me", &[json!({"name": "LAN", "status": true})], &[], &peers());
        assert_eq!((g.nodes.len(), g.edges.len(), c.len()), (2, 1, 2));
    }
}
