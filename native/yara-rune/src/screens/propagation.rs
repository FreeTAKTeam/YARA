//! Propagation tab (`PropagationNodesPage`): the chosen LXMF propagation node, a manual address
//! form, sync status, and the announced nodes to pick from.

use crate::daemon::{Reply, Req};
use crate::rem::{self, Btn, tone};
use crate::screens::settings::{err_text, num, screen, time_ago, txt};
use crate::Ui;
use crate::controllers::{PROPAGATION, choose as gesture, entity, on, submit};
use digitalrust_client_core::controller::Action;
use digitalrust_core::concept::{Fields, Value};
use rune::{El, LiveRegion, TextEdit, col, row, text};
use rune_kit::{Kit, TextInput};
use serde_json::{Value as Json, json};

const HASH_KEY: &str = "lxmf_preferred_propagation_node_destination_hash";

#[derive(Default)]
pub struct State {
    /// Announced nodes; None until the first load lands.
    pub nodes: Option<Vec<Json>>,
    pub nodes_error: Option<String>,
    nodes_gen: u64,
    /// `propagation_node_status`: state, progress, messages_received.
    pub status: Json,
    status_busy: bool,
    status_at: f64,
    pub address: TextEdit,
    pub address_invalid: bool,
    pub save_error: Option<String>,
    pub search: TextEdit,
}

pub fn enter(s: &mut Ui) {
    s.load_config();
    load_nodes(s);
    refresh_status(s);
}

/// The 3 s sync-status poll while the Propagation tab shows.
pub fn tick(s: &mut Ui) {
    if !s.prop.status_busy && s.now - s.prop.status_at >= 3.0 {
        refresh_status(s);
    }
}

pub fn refresh_status(s: &mut Ui) {
    s.prop.status_busy = true;
    s.prop.status_at = s.now;
    s.fetch(Req::get("/api/v1/lxmf/propagation-node/status"), |s, r| {
        s.prop.status_busy = false;
        if let Some(j) = r.json() {
            s.prop.status = j["propagation_node_status"].clone();
        }
    });
}

pub fn load_nodes(s: &mut Ui) {
    s.prop.nodes_gen += 1;
    let g = s.prop.nodes_gen;
    s.fetch(Req::get("/api/v1/lxmf/propagation-nodes?limit=500"), move |s, r| {
        if s.prop.nodes_gen != g {
            return;
        }
        match r.json().and_then(|j| j["lxmf_propagation_nodes"].as_array()) {
            Some(n) => {
                let mut n = n.clone();
                n.sort_by(|a, b| num(&b["updated_at"]).unwrap_or(0.0).total_cmp(&num(&a["updated_at"]).unwrap_or(0.0)));
                s.prop.nodes = Some(n);
                s.prop.nodes_error = None;
            }
            None => s.prop.nodes_error = Some(err_text(&r, "Could not load propagation nodes.")),
        }
    });
}

/// Use `hash` as the preferred node (None stops using one).
pub fn choose(s: &mut Ui, hash: Option<String>) {
    s.prop.save_error = None;
    s.fetch(Req::patch("/api/v1/config", json!({ "config": { HASH_KEY: hash } })), |s, r| match r {
        Reply::Ok(j) => s.set_config(j["config"].clone()),
        r => s.prop.save_error = Some(err_text(&r, "Failed to save the propagation node.")),
    });
}

pub fn use_address(s: &mut Ui) {
    let a = s.prop.address.text.trim().to_owned();
    s.prop.address_invalid = !(a.len() == 32 && a.bytes().all(|b| b.is_ascii_hexdigit()));
    if !s.prop.address_invalid {
        s.prop.address = TextEdit::default();
        choose(s, Some(a.to_lowercase()));
    }
}

/// The manual address, sent as the draft the controller requires.
fn use_address_gesture() -> impl Fn(&mut Ui) + Clone + 'static {
    submit(&PROPAGATION, "use_address", |s: &Ui| (None, Fields::from([("address".to_owned(), Value::text(s.prop.address.text.to_string()))])))
}

/// rune-kit's `TextInput::on_submit` also hands over a frame handle this form never uses.
fn on_return<T>(f: impl Fn(&mut Ui) + 'static) -> impl Fn(&mut Ui, &mut T) + 'static {
    move |s, _| f(s)
}

/// PropagationClient's actions: choose or stop the preferred node, the manual address, sync, reload.
pub fn dispatch(s: &mut Ui, a: Action) {
    match a.name {
        "use_node" => choose(s, Some(entity(&a))),
        "stop_node" => choose(s, None),
        "use_address" => use_address(s),
        "sync_now" => s.sync_messages(),
        "reload_nodes" => load_nodes(s),
        _ => {}
    }
}

fn node<'a>(s: &'a Ui, hash: &str) -> Option<&'a Json> {
    s.prop.nodes.as_ref()?.iter().find(|n| n["destination_hash"].as_str() == Some(hash))
}

fn name_of(n: Option<&Json>) -> String {
    n.and_then(|n| n["operator_display_name"].as_str()).filter(|t| !t.is_empty()).unwrap_or("Unnamed node").to_owned()
}

pub fn view(s: &Ui, k: &Kit) -> El {
    let selected = s.cfg(HASH_KEY).as_str().filter(|h| !h.is_empty());
    let mut current = rem::card("selected-node", selected.is_some()).w_full().gap(6.0);
    current = match selected {
        Some(h) => {
            let n = node(s, h);
            let mut meta = row().gap(0.0).flex_wrap().child(match n {
                None => text("Not heard recently").font(rem::body(13.5)).color(tone::warning()),
                Some(n) => text(format!("Heard {}", time_ago(&n["updated_at"]))).font(rem::body(13.5)).color(tone::muted()),
            });
            let synced = s.cfg("lxmf_preferred_propagation_node_last_synced_at");
            if !synced.is_null() {
                meta = meta.child(rem::muted(format!(" · Last synced {}", time_ago(synced))));
            }
            let state = s.prop.status["state"].as_str().unwrap_or("idle");
            if state != "idle" {
                meta = meta.child(rem::muted(format!(" · Sync {}", state.replace('_', " "))).live_region(LiveRegion::Polite));
            }
            current.child(
                row()
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .child(col().grow(1.0).shrink().gap(4.0).child(rem::strong(name_of(n))).child(text(format!("<{h}>")).font(rem::mono(13.0)).color(tone::mono())).child(meta))
                    .child(rem::btn(if s.sync_busy { "Syncing…" } else { "Sync now" }, Btn::Cta, !s.sync_busy, gesture(&PROPAGATION, "sync_now", None)))
                    .child(rem::btn("Stop using", Btn::Plain, true, gesture(&PROPAGATION, "stop_node", None))),
            )
        }
        None => current.child(rem::muted("No node selected. Pick one from the list below.")),
    };
    let addr = TextInput::new(&s.prop.address)
        .label("Or enter a node address")
        .placeholder("32-character destination hash")
        .text_style(rem::mono(14.0))
        .width(None)
        .invalid(s.prop.address_invalid)
        .on_edit(|s: &mut Ui| &mut s.prop.address)
        .on_submit(on_return(use_address_gesture()))
        .build(k);
    let mut node_panel = rem::panel("propagation-node")
        .w_full()
        .gap(10.0)
        .child(rem::eyebrow("LXMF"))
        .child(rem::heading("Propagation node"))
        .child(rem::muted("Messages for you are stored on this node while you are offline. Sync to collect them."))
        .child(current)
        .child(rem::label("Or enter a node address"))
        .child(row().w_full().gap(8.0).center_y().child(col().grow(1.0).shrink().child(addr)).child(rem::btn("Use address", Btn::Plain, true, use_address_gesture())));
    if s.prop.address_invalid {
        node_panel = node_panel.child(alert_line("Enter the node's 32-character hexadecimal destination hash."));
    }
    if let Some(e) = &s.prop.save_error {
        node_panel = node_panel.child(alert_line(e));
    }

    let total = s.prop.nodes.as_ref().map_or(0, Vec::len);
    let mut list = rem::panel("available-nodes").w_full().gap(10.0).child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(col().grow(1.0).gap(2.0).child(rem::eyebrow("Announced on the network")).child(row().gap(8.0).child(rem::heading("Available nodes")).child(text(total.to_string()).font(rem::ui(20.8, 700.0)).color(tone::accent()))))
            .child(rem::btn("Reload", Btn::Plain, true, gesture(&PROPAGATION, "reload_nodes", None))),
    );
    if total > 0 {
        let ph = format!("Search {total} nodes by name or address");
        list = list.child(TextInput::new(&s.prop.search).label(ph.clone()).placeholder(ph).width(None).on_edit(|s: &mut Ui| &mut s.prop.search).build(k));
    }
    let q = s.prop.search.text.trim().to_lowercase();
    let shown: Vec<&Json> = s.prop.nodes.iter().flatten().filter(|n| q.is_empty() || txt(&n["operator_display_name"]).to_lowercase().contains(&q) || txt(&n["destination_hash"]).to_lowercase().contains(&q)).collect();
    let empty = |m: &str| col().w_full().items_center().py(16.0).child(rem::muted(m.to_owned()));
    list = list.child(match (&s.prop.nodes, &s.prop.nodes_error) {
        (None, Some(e)) => alert_line(e),
        (None, None) => empty("Loading nodes…"),
        (Some(_), _) if total == 0 => empty("No propagation nodes heard yet. They appear here once they announce."),
        (Some(_), _) if shown.is_empty() => empty("No node matches your search."),
        (Some(_), _) => row().w_full().gap(12.0).flex_wrap().children(shown.into_iter().map(|n| node_card(n, selected))),
    });
    if let (Some(_), Some(e)) = (&s.prop.nodes, &s.prop.nodes_error) {
        list = list.child(alert_line(e));
    }
    screen(col().w_full().max_w(1100.0).self_center().gap(16.0).padding(2.0).child(node_panel).child(list), Vec::new())
}

fn alert_line(m: &str) -> El {
    text(m.to_owned()).font(rem::body(13.5)).color(tone::alert()).wrap().role("alert").live_region(LiveRegion::Assertive)
}

fn node_card(n: &Json, selected: Option<&str>) -> El {
    let hash = txt(&n["destination_hash"]);
    let here = selected == Some(hash.as_str());
    let disabled = n["is_propagation_enabled"] == false;
    let mut meta = row().flex_wrap().child(rem::muted(format!("Heard {}", time_ago(&n["updated_at"]))));
    if disabled {
        meta = meta.child(text(" · Disabled by operator").font(rem::body(14.0)).color(tone::alert()));
    }
    rem::card(&format!("pn-{hash}"), here)
        .min_w(300.0)
        
        .grow(1.0)
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(col().grow(1.0).shrink().gap(2.0).child(rem::strong(name_of(Some(n)))).child(text(format!("<{hash}>")).font(rem::mono(12.5)).color(tone::mono()).truncate()))
                .child(if here { rem::pill("In use", Some(tone::granted()), tone::ok()) } else { rem::btn("Use", Btn::Plain, !disabled, on(&PROPAGATION, "use_node", hash.clone())) }),
        )
        .child(meta)
}

// ---- scenes ----

fn answer_all(s: &mut Ui, config: Json, nodes: Json) {
    s.answer("/api/v1/config", Reply::Ok(json!({ "config": config })));
    s.answer("/api/v1/config", Reply::Ok(json!({ "config": config })));
    s.answer("/api/v1/lxmf/propagation-nodes", Reply::Ok(json!({ "lxmf_propagation_nodes": nodes })));
    s.answer("/api/v1/lxmf/propagation-node/status", Reply::Ok(json!({ "propagation_node_status": { "state": "link_establishing", "progress": 10, "messages_received": 0 } })));
}

/// A selected node mid-sync, three announced nodes (one disabled by its operator).
pub fn scene_propagation(s: &mut Ui) {
    s.go(crate::shell::Screen::Propagation);
    let now = crate::chat::now();
    answer_all(
        s,
        json!({ HASH_KEY: "c0ffee00c0ffee00c0ffee00c0ffee00", "lxmf_preferred_propagation_node_last_synced_at": now - 3600 }),
        json!([
            { "destination_hash": "c0ffee00c0ffee00c0ffee00c0ffee00", "operator_display_name": "Quad4 Prop Node", "is_propagation_enabled": true, "updated_at": now - 300 },
            { "destination_hash": "0123456789abcdef0123456789abcdef", "operator_display_name": "", "is_propagation_enabled": true, "updated_at": now - 60 },
            { "destination_hash": "fedcba9876543210fedcba9876543210", "operator_display_name": "R3AKT relay", "is_propagation_enabled": false, "updated_at": now - 90000 },
        ]),
    );
}

/// No node selected and none announced yet.
pub fn scene_propagation_empty(s: &mut Ui) {
    s.go(crate::shell::Screen::Propagation);
    answer_all(s, json!({ HASH_KEY: null }), json!([]));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_DAEMON;

    /// Runs a view handler, as a press on its control would.
    fn press(s: &mut Ui, h: impl Fn(&mut Ui)) {
        h(s);
    }

    fn click(rt: &mut rune::Runtime<Ui>, label: &str) {
        rt.frame(1.0 / 60.0);
        let e = rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label)).unwrap_or_else(|| panic!("{label} not rendered"));
        let [x, y, w, h] = e.rect;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(cx, cy);
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
    }

    fn names(s: Ui) -> Vec<String> {
        let mut rt = rune::Runtime::new(s, crate::view, (1280.0, 800.0), rune::Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        rt.accessibility_tree().nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned)).collect()
    }

    #[test]
    fn address_is_validated_then_saved_wrapped_in_config() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation_empty(&mut s);
        s.prop.address = TextEdit::new("xyz");
        press(&mut s, use_address_gesture());
        assert!(s.prop.address_invalid);
        assert!(names(s).iter().any(|l| l == "Enter the node's 32-character hexadecimal destination hash."));
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation_empty(&mut s);
        s.prop.address = TextEdit::new(" ABCDEF0123456789ABCDEF0123456789 ");
        press(&mut s, use_address_gesture());
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.method == "PATCH").unwrap();
        assert_eq!(r.body, Some(json!({ "config": { HASH_KEY: "abcdef0123456789abcdef0123456789" } })));
        assert!(s.prop.address.text.is_empty());
        s.answer("/api/v1/config", Reply::Refused("Propagation node destination hash must be 32 hex characters".into()));
        assert!(s.prop.save_error.is_some());
    }

    #[test]
    fn list_states_and_selected_node() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation(&mut s);
        let n = names(s);
        assert!(n.iter().any(|l| l == "Stop using"), "{n:?}");
        assert!(n.iter().any(|l| l == "Search 3 nodes by name or address"));
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation(&mut s);
        s.prop.search = TextEdit::new("zzz");
        assert!(names(s).iter().any(|l| l == "No node matches your search."));
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation_empty(&mut s);
        assert!(names(s).iter().any(|l| l.starts_with("No propagation nodes heard yet")));
        // A failed load is an error, not an empty list.
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        s.go(crate::shell::Screen::Propagation);
        s.answer("/api/v1/lxmf/propagation-nodes", Reply::Unreachable);
        assert!(s.prop.nodes.is_none() && s.prop.nodes_error.is_some());
    }

    #[test]
    fn status_polls_every_three_seconds() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation_empty(&mut s);
        let count = |s: &Ui| s.waiting().iter().filter(|(_, r)| r.path.ends_with("/status")).count();
        s.tick(1.0);
        assert_eq!(count(&s), 0);
        s.tick(3.5);
        assert_eq!(count(&s), 1);
        s.tick(7.0);
        assert_eq!(count(&s), 1, "no second poll while one is in flight");
    }

    #[test]
    fn use_stop_and_sync_go_through_the_controller() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation(&mut s);
        press(&mut s, on(&PROPAGATION, "use_node", "0123456789abcdef0123456789abcdef"));
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.method == "PATCH").unwrap();
        assert_eq!(r.body, Some(json!({ "config": { HASH_KEY: "0123456789abcdef0123456789abcdef" } })));
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation(&mut s);
        press(&mut s, gesture(&PROPAGATION, "stop_node", None));
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.method == "PATCH").unwrap();
        assert_eq!(r.body, Some(json!({ "config": { HASH_KEY: null } })));
        press(&mut s, gesture(&PROPAGATION, "sync_now", None));
        assert!(s.sync_busy && s.waiting().iter().any(|(_, r)| r.path.ends_with("/propagation-node/sync")));
        // An empty address is refused before anything is sent.
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation_empty(&mut s);
        press(&mut s, use_address_gesture());
        assert!(!s.waiting().iter().any(|(_, r)| r.method == "PATCH"));
        assert!(matches!(&s.modal, Some(crate::Modal::Alert(m)) if m == "address cannot be empty."));
    }

    #[test]
    fn clicking_use_and_reload_raise_the_actions() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_propagation(&mut s);
        let mut rt = rune::Runtime::new(s, crate::view, (1280.0, 800.0), rune::Env { system_dark: true, scale: 1.0 });
        click(&mut rt, "Reload");
        assert_eq!(rt.state.last_action, Some(("PropagationClient", "reload_nodes")));
        click(&mut rt, "Stop using");
        assert_eq!(rt.state.last_action, Some(("PropagationClient", "stop_node")));
    }
}

