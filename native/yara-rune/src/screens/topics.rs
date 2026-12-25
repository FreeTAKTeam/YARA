//! Topics: the topics of the chosen Reticulum Community Hub (RCH), to browse and subscribe, and
//! Settings › Topics, which chooses that hub. A subscribed topic chats in Messages, as a conversation
//! row beside the peers. The daemon asks the hub (topic list, subscribe, unsubscribe) and keeps which
//! topics this node subscribed to; YARA keeps only the topic names it has seen, to label those rows.

use crate::controllers::{SHELL, TOPICS, choose, entity, on, pick, submit, text as field};
use crate::daemon::{Reply, Req};
use crate::rem::{self, Btn, tone};
use crate::screens::settings::{err_text, screen, time_ago};
use crate::shell::Screen;
use crate::{Ui, mdi};
use digitalrust_client_core::controller::Action;
use digitalrust_core::concept::{Fields, Value};
use rune::{El, LiveRegion, ScrollSpec, TextEdit, col, icon, row, text};
use rune_kit::{Kit, TextInput};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

pub const HUB_KEY: &str = "rch_hub_destination_hash";
/// The daemon's record of this node's subscriptions: `{hub: [topic ids]}`.
const SUBSCRIBED_KEY: &str = "rch_subscribed_topics";

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Tab {
    #[default]
    All,
    Subscribed,
}

#[derive(Default)]
pub struct State {
    pub tab: Tab,
    pub search: TextEdit,
    /// The hub's topics, as the daemon answered; None until asked, Err with the hub's or daemon's reason.
    pub topics: Option<Result<Vec<Json>, String>>,
    /// Which hub `topics` belongs to, and the request in flight for it.
    topics_hub: String,
    pub asking: bool,
    gen_: u64,
    /// The topic whose details show (an unsubscribed one).
    pub selected: Option<String>,
    /// Topics being subscribed to or left, so their buttons wait.
    pub busy: Vec<String>,
    /// Announced hubs (`topic_broker`); None until loaded.
    pub hubs: Option<Vec<Json>>,
    pub hubs_error: Option<String>,
    pub address: TextEdit,
    pub address_invalid: bool,
    pub save_error: Option<String>,
    /// Topic names seen in a hub's list, by `hub/topic id`, saved so the Messages rows keep them.
    pub names: BTreeMap<String, String>,
}

pub fn is_hub_request(r: &Req) -> bool {
    r.path.starts_with("/api/v1/rch/") && r.path != "/api/v1/rch/hubs"
}

pub fn hub(s: &Ui) -> Option<String> {
    s.cfg(HUB_KEY).as_str().filter(|h| !h.is_empty()).map(str::to_owned)
}

/// The topic ids this node subscribed to on the chosen hub, as the daemon keeps them.
pub fn subscribed(s: &Ui) -> Vec<String> {
    let Some(h) = hub(s) else { return Vec::new() };
    s.cfg(SUBSCRIBED_KEY)[h.as_str()].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_owned)).collect()
}

pub fn topic_name(s: &Ui, hub: &str, id: &str) -> String {
    s.topics.names.get(&format!("{hub}/{id}")).cloned().unwrap_or_else(|| id.to_owned())
}

pub fn hub_name(s: &Ui, h: &str) -> String {
    s.topics.hubs.iter().flatten().find(|x| x["destination_hash"] == h).and_then(|x| x["display_name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("Topic hub").to_owned()
}

/// The pound sign on REM blue: how a topic looks in lists, beside the peers' own icons.
pub fn topic_icon() -> Json {
    json!({"icon_name": "pound", "foreground_colour": "#64beff", "background_colour": "#1d3560"})
}

/// A topic as the peer object the Messages pane opens: the hub, with the topic it filters to.
pub fn as_peer(s: &Ui, hub: &str, id: &str) -> Json {
    json!({"destination_hash": hub, "topic_id": id, "display_name": format!("# {}", topic_name(s, hub, id)), "custom_display_name": null, "lxmf_user_icon": topic_icon()})
}

fn names_file() -> std::path::PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("yara-topics-{}.json", std::process::id()));
    }
    crate::profiles::root().join("yara-2-topics.json")
}

pub fn config_changed(s: &mut Ui) {
    // The hub's name labels its topics in Messages too.
    if hub(s).is_some() && s.topics.hubs.is_none() && s.topics.hubs_error.is_none() {
        load_hubs(s);
    }
    if s.topics.names.is_empty() {
        let saved = std::fs::read_to_string(names_file()).ok().and_then(|t| serde_json::from_str::<BTreeMap<String, String>>(&t).ok());
        s.topics.names = saved.unwrap_or_default();
    }
    // A different hub (or the first one chosen): its topics are asked for again.
    if hub(s).is_some() && hub(s).as_deref() != Some(s.topics.topics_hub.as_str()) {
        s.topics.topics = None;
        s.topics.selected = None;
        if s.screen == Screen::Topics {
            load_topics(s);
        }
    }
}

pub fn enter(s: &mut Ui) {
    load_hubs(s);
    if s.topics.topics.is_none() || hub(s).as_deref() != Some(s.topics.topics_hub.as_str()) {
        load_topics(s);
    }
}

pub fn enter_hub(s: &mut Ui) {
    s.load_config();
    load_hubs(s);
}

pub fn load_hubs(s: &mut Ui) {
    s.fetch(Req::get("/api/v1/rch/hubs"), |s, r| match r.json().and_then(|j| j["hubs"].as_array()) {
        Some(h) => {
            s.topics.hubs = Some(h.clone());
            s.topics.hubs_error = None;
        }
        None => s.topics.hubs_error = Some(err_text(&r, "Could not list the hubs.")),
    });
}

/// Asks the hub, through the daemon, for all its topics. Over a radio link this can take a minute.
pub fn load_topics(s: &mut Ui) {
    let Some(h) = hub(s) else { return };
    s.topics.gen_ += 1;
    let g = s.topics.gen_;
    s.topics.asking = true;
    s.topics.topics_hub = h.clone();
    s.fetch(Req::get(format!("/api/v1/rch/{h}/topics")), move |s, r| {
        if s.topics.gen_ != g {
            return;
        }
        s.topics.asking = false;
        s.topics.topics = Some(match r.json().and_then(|j| j["topics"].as_array()) {
            Some(list) => {
                for t in list {
                    if let (Some(id), Some(name)) = (t["topic_id"].as_str(), t["name"].as_str()) {
                        s.topics.names.insert(format!("{h}/{id}"), name.to_owned());
                    }
                }
                save_names(s);
                Ok(list.clone())
            }
            None => Err(hub_error(&r, "The hub did not send its topics.")),
        });
    });
}

fn save_names(s: &mut Ui) {
    if let Ok(t) = serde_json::to_string(&s.topics.names)
        && let Err(e) = std::fs::write(names_file(), t)
    {
        eprintln!("YARA 2: could not save topic names: {e}");
    }
}

/// The hub's refusal keeps its words ("registered members only"); a timeout says the hub is silent.
fn hub_error(r: &Reply, fallback: &str) -> String {
    match r {
        Reply::NotAllowed => "The hub refused: it may be for registered members only.".into(),
        Reply::Failed => "The hub did not answer in time. It may be out of reach.".into(),
        Reply::Unreachable => "No answer from the daemon or the hub.".into(),
        r => err_text(r, fallback),
    }
}

/// Subscribes to topic `id` on the chosen hub; then opens it in Messages.
fn subscribe(s: &mut Ui, id: String) {
    let Some(h) = hub(s) else { return };
    if s.topics.busy.contains(&id) {
        return;
    }
    s.topics.busy.push(id.clone());
    s.fetch(Req::post(format!("/api/v1/rch/{h}/topics/{id}/subscribe"), json!({})), move |s, r| {
        s.topics.busy.retain(|t| *t != id);
        match r {
            Reply::Ok(_) => {
                mark(s, &id, true);
                s.load_config();
                open_in_messages(s, &h, &id);
            }
            r => s.alert(hub_error(&r, "Could not subscribe to the topic.")),
        }
    });
}

/// Leaves topic `id` (the Messages ⋮ menu); the conversation closes.
fn leave(s: &mut Ui, id: String) {
    let Some(h) = hub(s) else { return };
    let name = topic_name(s, &h, &id);
    s.confirm(format!("Leave # {name}? Its new messages will no longer reach you."), move |s| {
        let (h, id) = (h.clone(), id.clone());
        s.fetch(Req::post(format!("/api/v1/rch/{h}/topics/{id}/unsubscribe"), json!({})), move |s, r| match r {
            Reply::Ok(_) => {
                mark(s, &id, false);
                s.load_config();
                if s.msg.selected.as_ref().is_some_and(|p| p["topic_id"] == id.as_str()) {
                    crate::screens::messages::close(s);
                }
            }
            r => s.alert(hub_error(&r, "Could not leave the topic.")),
        });
    });
}

/// Shows the new subscription state at once, until the daemon's config confirms it.
fn mark(s: &mut Ui, id: &str, on_: bool) {
    if let Some(Ok(list)) = &mut s.topics.topics
        && let Some(t) = list.iter_mut().find(|t| t["topic_id"] == id)
    {
        t["subscribed"] = json!(on_);
    }
}

pub fn open_in_messages(s: &mut Ui, h: &str, id: &str) {
    let peer = as_peer(s, h, id);
    s.go(Screen::Messages);
    crate::screens::messages::select(s, peer);
}

fn choose_hub(s: &mut Ui, h: Option<String>) {
    s.topics.save_error = None;
    s.fetch(Req::patch("/api/v1/config", json!({"config": {HUB_KEY: h}})), |s, r| match r {
        Reply::Ok(j) => s.set_config(j["config"].clone()),
        r => s.topics.save_error = Some(err_text(&r, "Failed to save the topic hub.")),
    });
}

fn use_address(s: &mut Ui) {
    let a = s.topics.address.text.trim().to_lowercase();
    s.topics.address_invalid = !(a.len() == 32 && a.bytes().all(|b| b.is_ascii_hexdigit()));
    if !s.topics.address_invalid {
        s.topics.address = TextEdit::default();
        choose_hub(s, Some(a));
    }
}

fn is_subscribed(s: &Ui, t: &Json) -> bool {
    t["subscribed"].as_bool().unwrap_or(false) || t["topic_id"].as_str().is_some_and(|id| subscribed(s).iter().any(|x| x == id))
}

/// TopicsClient's actions: browse, subscribe, open and leave topics, and choose the hub.
pub fn dispatch(s: &mut Ui, a: Action) {
    let e = entity(&a);
    match a.name {
        "set_tab" => s.topics.tab = if field(&a, "tab") == "subscribed" { Tab::Subscribed } else { Tab::All },
        "select_topic" => {
            let subscribed_already = s.topics.topics.as_ref().and_then(|r| r.as_ref().ok()).and_then(|l| l.iter().find(|t| t["topic_id"] == e.as_str())).is_some_and(|t| is_subscribed(s, t)) || subscribed(s).contains(&e);
            match hub(s) {
                Some(h) if subscribed_already => open_in_messages(s, &h, &e),
                _ => s.topics.selected = Some(e),
            }
        }
        "open_topic" => {
            if let Some(h) = hub(s) {
                open_in_messages(s, &h, &e);
            }
        }
        "subscribe" => subscribe(s, e),
        "leave_topic" => leave(s, e),
        "show_topic" => {
            s.topics.selected = s.msg.selected.as_ref().and_then(|p| p["topic_id"].as_str()).map(str::to_owned);
            s.go(Screen::Topics);
        }
        "reload" => {
            load_hubs(s);
            load_topics(s);
        }
        "use_hub" => choose_hub(s, Some(e)),
        "stop_hub" => choose_hub(s, None),
        "use_hub_address" => use_address(s),
        "show_topics" => s.go(Screen::Topics),
        _ => {}
    }
}

// ---------- views ----------

fn alert_line(m: &str) -> El {
    text(m.to_owned()).font(rem::body(13.5)).color(tone::alert()).wrap().role("alert").live_region(LiveRegion::Assertive)
}

fn topic_row(s: &Ui, t: &Json) -> El {
    let id = t["topic_id"].as_str().unwrap_or("").to_owned();
    let name = t["name"].as_str().unwrap_or(&id).to_owned();
    let joined = is_subscribed(s, t);
    let active = s.topics.selected.as_deref() == Some(id.as_str());
    let mut sub = Vec::new();
    if let Some(d) = t["description"].as_str().filter(|d| !d.is_empty()) {
        sub.push(d.to_owned());
    }
    if let Some(n) = t["subscriber_count"].as_i64() {
        sub.push(if n == 1 { "1 subscriber".into() } else { format!("{n} subscribers") });
    }
    let end = if joined {
        rem::pill("Joined", Some(tone::granted()), tone::ok())
    } else {
        rem::btn(if s.topics.busy.contains(&id) { "Subscribing…" } else { "Subscribe" }, Btn::Plain, !s.topics.busy.contains(&id), on(&TOPICS, "subscribe", id.clone()))
    };
    rem::card(&format!("t-{id}"), active)
        .w_full()
        .role("button")
        .label(format!("# {name}{}", if joined { ", joined" } else { "" }))
        .focusable(true)
        .press_on_return()
        .on_press(on(&TOPICS, "select_topic", id.clone()))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(mdi::from_json(&topic_icon()))
                .child(col().grow(1.0).shrink().gap(2.0).child(text(format!("# {name}")).font(rem::ui(16.0, 700.0)).color(tone::strong())).child(text(sub.join(" • ")).font(rem::body(12.5)).color(tone::muted()).truncate()))
                .child(end),
        )
}

fn empty_state(title: &str, detail: &str) -> El {
    col().w_full().py(32.0).gap(6.0).items_center().child(icon(&rem::icons::TOPICS, 28.0).color(tone::muted())).child(rem::strong(title)).child(rem::muted(detail))
}

fn sidebar(s: &Ui, k: &Kit) -> El {
    let tab = s.topics.tab;
    let tabs = rem::card("topic-tabs", false).w_full().padding(4.0).child(
        row()
            .w_full()
            .gap(4.0)
            .role("tablist")
            .child(rem::tab("topics-sidebar", "All", tab == Tab::All, pick(&TOPICS, "set_tab", "tab", "all")))
            .child(rem::tab("topics-sidebar", "Subscribed", tab == Tab::Subscribed, pick(&TOPICS, "set_tab", "tab", "subscribed"))),
    );
    let mut pane = rem::panel("topics-sidebar").w(320.0).h_full().gap(12.0).child(tabs);
    let Some(h) = hub(s) else {
        return pane.child(empty_state("No hub chosen", "Choose a Reticulum Community Hub to see its topics.")).child(row().w_full().justify_center().child(rem::btn("Choose a hub", Btn::Cta, true, pick(&SHELL, "go", "to", "topic_hub"))));
    };
    let hub_line = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(col().grow(1.0).shrink().gap(2.0).child(rem::eyebrow("Topic hub")).child(text(hub_name(s, &h)).font(rem::ui(15.0, 700.0)).color(tone::strong()).truncate().help(h.clone())))
        .child(rem::btn("Change hub", Btn::Plain, true, pick(&SHELL, "go", "to", "topic_hub")));
    pane = pane.child(hub_line);
    let all: Vec<&Json> = match &s.topics.topics {
        Some(Ok(list)) => list.iter().collect(),
        _ => Vec::new(),
    };
    if !all.is_empty() {
        pane = pane.child(rem::input(k, &s.topics.search, "Search", &format!("Search {} topics...", all.len()), |s: &mut Ui| &mut s.topics.search));
    }
    let q = s.topics.search.text.trim().to_lowercase();
    let shown: Vec<&Json> = all
        .into_iter()
        .filter(|t| tab == Tab::All || is_subscribed(s, t))
        .filter(|t| q.is_empty() || ["name", "description", "topic_id"].iter().any(|k| t[*k].as_str().is_some_and(|v| v.to_lowercase().contains(&q))))
        .collect();
    let list = col().w_full().gap(8.0);
    let list = match &s.topics.topics {
        _ if s.topics.asking && !matches!(s.topics.topics, Some(Ok(_))) => list.child(rem::muted(format!("Asking {} for its topics… Over a radio link this can take a minute.", hub_name(s, &h))).live_region(LiveRegion::Polite)),
        Some(Err(e)) => list.child(alert_line(e)).child(row().child(rem::btn("Try again", Btn::Plain, true, choose(&TOPICS, "reload", None)))),
        None => list.child(rem::muted("Loading topics…")),
        Some(Ok(l)) if l.is_empty() => list.child(empty_state("No topics yet", "This hub has no topics. Its operator creates them.")),
        Some(Ok(_)) if shown.is_empty() && tab == Tab::Subscribed && q.is_empty() => list.child(empty_state("No subscriptions", "Subscribe to a topic on the All tab.")),
        Some(Ok(_)) if shown.is_empty() => list.child(empty_state("No Search Results", "Your search didn't match any topics!")),
        Some(Ok(_)) => shown.into_iter().fold(list, |l, t| l.child(topic_row(s, t))),
    };
    pane.child(col().key("topic-list").w_full().grow(1.0).shrink().min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(list))
        .child(row().w_full().child(rem::btn(if s.topics.asking { "Asking the hub…" } else { "Reload topics" }, Btn::Plain, !s.topics.asking, choose(&TOPICS, "reload", None))))
}

fn detail(s: &Ui) -> El {
    let topic = s.topics.selected.as_ref().and_then(|id| s.topics.topics.as_ref()?.as_ref().ok()?.iter().find(|t| t["topic_id"] == id.as_str()));
    let Some(t) = topic else {
        return rem::panel("topic-detail")
            .grow(1.0)
            .h_full()
            .child(
                col()
                    .grow(1.0)
                    .h_full()
                    .gap(8.0)
                    .items_center()
                    .justify_center()
                    .child(icon(&rem::icons::TOPICS, 24.0).color(tone::text()))
                    .child(text("No topic selected").font(rem::ui(18.0, 700.0)).color(tone::strong()).role("heading"))
                    .child(rem::muted("Pick a topic to see what it is about. Subscribed topics chat in Messages.")),
            );
    };
    let id = t["topic_id"].as_str().unwrap_or("").to_owned();
    let name = t["name"].as_str().unwrap_or(&id).to_owned();
    let joined = is_subscribed(s, t);
    let mut facts = vec![format!("ID {id}")];
    if let Some(p) = t["path"].as_str().filter(|p| !p.is_empty()) {
        facts.push(format!("Path {p}"));
    }
    if let Some(n) = t["subscriber_count"].as_i64() {
        facts.push(if n == 1 { "1 subscriber".into() } else { format!("{n} subscribers") });
    }
    let action = if joined {
        rem::btn("Open in Messages", Btn::Cta, true, on(&TOPICS, "open_topic", id.clone()))
    } else {
        rem::btn(if s.topics.busy.contains(&id) { "Subscribing…" } else { "Subscribe" }, Btn::Cta, !s.topics.busy.contains(&id), on(&TOPICS, "subscribe", id.clone()))
    };
    rem::panel("topic-detail").grow(1.0).h_full().gap(14.0).child(
        col()
            .w_full()
            .max_w(640.0)
            .gap(12.0)
            .child(row().gap(12.0).center_y().child(mdi::from_json(&topic_icon())).child(col().gap(2.0).child(rem::eyebrow("Topic")).child(text(format!("# {name}")).font(rem::ui(22.0, 700.0)).color(tone::strong()).role("heading"))))
            .child(rem::muted(t["description"].as_str().filter(|d| !d.is_empty()).unwrap_or("No description.").to_owned()))
            .child(text(facts.join(" • ")).font(rem::mono(12.5)).color(tone::muted()))
            .child(rem::muted(if joined { "You are subscribed. Its messages show in Messages." } else { "Subscribe to receive its messages in Messages and post to everyone in it." }))
            .child(row().gap(8.0).child(action)),
    )
}

pub fn view(s: &Ui, k: &Kit) -> El {
    row().w_full().h_full().gap(12.0).child(sidebar(s, k)).child(detail(s))
}

/// rune-kit's `TextInput::on_submit` also hands over a frame handle this form never uses.
fn on_return<T>(f: impl Fn(&mut Ui) + 'static) -> impl Fn(&mut Ui, &mut T) + 'static {
    move |s, _| f(s)
}

fn use_address_gesture() -> impl Fn(&mut Ui) + Clone + 'static {
    submit(&TOPICS, "use_hub_address", |s: &Ui| (None, Fields::from([("address".to_owned(), Value::text(s.topics.address.text.to_string()))])))
}

/// Settings › Topics: the hub in use, an address field, and the hubs heard on the network.
pub fn hub_view(s: &Ui, k: &Kit) -> El {
    let selected = hub(s);
    let mut current = rem::card("selected-hub", selected.is_some()).w_full().gap(6.0);
    current = match &selected {
        Some(h) => {
            let heard = s.topics.hubs.iter().flatten().find(|x| x["destination_hash"] == h.as_str());
            let meta = match heard {
                Some(x) => rem::muted(format!("Heard {}", time_ago(&x["updated_at"]))),
                None => text("Not heard recently").font(rem::body(13.5)).color(tone::warning()),
            };
            let n = subscribed(s).len();
            current.child(
                row()
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .child(col().grow(1.0).shrink().gap(4.0).child(rem::strong(hub_name(s, h))).child(text(format!("<{h}>")).font(rem::mono(13.0)).color(tone::mono())).child(row().flex_wrap().child(meta).child(rem::muted(format!(" · {n} subscribed topic{}", if n == 1 { "" } else { "s" })))))
                    .child(rem::btn("Show topics", Btn::Cta, true, choose(&TOPICS, "show_topics", None)))
                    .child(rem::btn("Stop using", Btn::Plain, true, choose(&TOPICS, "stop_hub", None))),
            )
        }
        None => current.child(rem::muted("No hub chosen. Pick one from the list below.")),
    };
    let addr = TextInput::new(&s.topics.address)
        .label("Or enter a hub address")
        .placeholder("32-character destination hash")
        .text_style(rem::mono(14.0))
        .width(None)
        .invalid(s.topics.address_invalid)
        .on_edit(|s: &mut Ui| &mut s.topics.address)
        .on_submit(on_return(use_address_gesture()))
        .build(k);
    let mut hub_panel = rem::panel("topic-hub")
        .w_full()
        .gap(10.0)
        .child(rem::eyebrow("RCH"))
        .child(rem::heading("Topic hub"))
        .child(rem::muted("A Reticulum Community Hub keeps topics, like channels. Subscribe on the Topics tab; their messages show in Messages."))
        .child(current)
        .child(rem::label("Or enter a hub address"))
        .child(row().w_full().gap(8.0).center_y().child(col().grow(1.0).shrink().child(addr)).child(rem::btn("Use address", Btn::Plain, true, use_address_gesture())));
    if s.topics.address_invalid {
        hub_panel = hub_panel.child(alert_line("Enter the hub's 32-character hexadecimal destination hash."));
    }
    if let Some(e) = &s.topics.save_error {
        hub_panel = hub_panel.child(alert_line(e));
    }
    let total = s.topics.hubs.as_ref().map_or(0, Vec::len);
    let mut list = rem::panel("available-hubs").w_full().gap(10.0).child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(col().grow(1.0).gap(2.0).child(rem::eyebrow("Announced on the network")).child(row().gap(8.0).child(rem::heading("Available hubs")).child(text(total.to_string()).font(rem::ui(20.8, 700.0)).color(tone::accent()))))
            .child(rem::btn("Reload", Btn::Plain, true, choose(&TOPICS, "reload", None))),
    );
    let empty = |m: &str| col().w_full().items_center().py(16.0).child(rem::muted(m.to_owned()));
    list = list.child(match (&s.topics.hubs, &s.topics.hubs_error) {
        (None, Some(e)) => alert_line(e),
        (None, None) => empty("Loading hubs…"),
        (Some(h), _) if h.is_empty() => empty("No hubs heard yet. A Reticulum Community Hub appears here once it announces."),
        (Some(h), _) => row().w_full().gap(12.0).flex_wrap().children(h.iter().map(|x| hub_card(x, selected.as_deref()))),
    });
    screen(col().w_full().max_w(1100.0).self_center().gap(16.0).padding(2.0).child(hub_panel).child(list), Vec::new())
}

fn hub_card(x: &Json, selected: Option<&str>) -> El {
    let h = x["destination_hash"].as_str().unwrap_or("").to_owned();
    let here = selected == Some(h.as_str());
    let name = x["display_name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Unnamed hub").to_owned();
    rem::card(&format!("hub-{h}"), here)
        .min_w(300.0)
        .grow(1.0)
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(col().grow(1.0).shrink().gap(2.0).child(rem::strong(name)).child(text(format!("<{h}>")).font(rem::mono(12.5)).color(tone::mono()).truncate()))
                .child(if here { rem::pill("In use", Some(tone::granted()), tone::ok()) } else { rem::btn("Use", Btn::Plain, true, on(&TOPICS, "use_hub", h.clone())) }),
        )
        .child(rem::muted(format!("Heard {}", time_ago(&x["updated_at"]))))
}

// ---------- scenes ----------

pub const HUB: &str = "4a1f5e0c9b7d2e3f8a6b1c0d2e3f4a5b";

pub fn topic_list() -> Json {
    json!({"hub": HUB, "topics": [
        {"topic_id": "general", "name": "General", "description": "Everyone on the hub", "subscriber_count": 12, "subscribed": true},
        {"topic_id": "weather", "name": "Weather", "description": "Forecasts and storm warnings", "subscriber_count": 5, "subscribed": false},
        {"topic_id": "ops", "name": "Field ops", "path": "field/ops", "description": "Team coordination", "subscriber_count": 3, "subscribed": false}
    ]})
}

fn hubs() -> Json {
    json!({"hubs": [{"destination_hash": HUB, "display_name": "Halifax RCH", "updated_at": (crate::chat::now() - 90).to_string()}]})
}

/// Connected, a hub chosen, one topic subscribed: what the daemon answers for Topics.
pub fn answer_hub(s: &mut Ui) {
    let mut c = crate::scenes::config();
    c[HUB_KEY] = json!(HUB);
    c[SUBSCRIBED_KEY] = json!({HUB: ["general"]});
    s.set_config(c);
    s.answer("/api/v1/rch/hubs", Reply::Ok(hubs()));
    s.answer(&format!("/api/v1/rch/{HUB}/topics"), Reply::Ok(topic_list()));
}

pub fn scene_topics(s: &mut Ui) {
    crate::scenes::lists(s);
    s.go(Screen::Topics);
    answer_hub(s);
    s.topics.selected = Some("weather".into());
}

/// `# General` open in Messages: two posts relayed by the hub (one from a known peer), one of ours,
/// and a plain hub reply that the topic hides.
pub fn scene_topic_chat(s: &mut Ui) {
    use crate::scenes::{A, B, T};
    crate::scenes::lists(s);
    answer_hub(s);
    s.topics.names.insert(format!("{HUB}/general"), "General".into());
    open_in_messages(s, HUB, "general");
    let m = |id: i64, c: &str, inc: bool, t: i64, fields: Json| {
        let (src, dst) = if inc { (HUB, A) } else { (A, HUB) };
        json!({"id": id, "hash": format!("t{id}"), "content": c, "is_incoming": inc, "state": "delivered", "timestamp": t, "created_at": t.to_string(),
            "source_hash": src, "destination_hash": dst, "method": "direct", "fields": fields, "delivery_attempts": 0, "progress": 100.0})
    };
    let history = json!({"lxmf_messages": [
        m(4, "Copy, heading to the bridge.", false, T + 300, json!({"topic_id": "general"})),
        m(3, "mission-sync", true, T + 250, json!({"command_result": {"status": "result"}})),
        m(2, "Peer B > Storm front reaches the valley at 18:00.", true, T + 200, json!({"topic_id": "general", "sender_id": B})),
        m(1, "Relay North > Net check, all stations.", true, T + 100, json!({"topic_id": "general", "sender_id": "0123456789abcdef0123456789abcdef"})),
    ]});
    s.answer(&format!("/api/v1/lxmf-messages/conversation/{HUB}"), Reply::Ok(history));
}

pub fn scene_topic_hub(s: &mut Ui) {
    crate::scenes::lists(s);
    s.go(Screen::TopicHub);
    answer_hub(s);
    s.answer("/api/v1/rch/hubs", Reply::Ok(hubs()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_DAEMON;

    fn names(s: Ui) -> Vec<String> {
        let mut rt = rune::Runtime::new(s, crate::view, (1280.0, 800.0), rune::Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        rt.accessibility_tree().nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned)).collect()
    }

    #[test]
    fn topics_list_every_topic_of_the_chosen_hub() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_topics(&mut s);
        let n = names(s);
        for l in ["Topics", "# General, joined", "# Weather", "# Field ops", "Halifax RCH", "Subscribe"] {
            assert!(n.iter().any(|x| x == l), "{l} missing: {n:?}");
        }
    }

    #[test]
    fn hub_requests_run_apart_from_the_ordered_ones() {
        assert!(is_hub_request(&Req::get(format!("/api/v1/rch/{HUB}/topics"))));
        assert!(!is_hub_request(&Req::get("/api/v1/rch/hubs")));
        assert!(!is_hub_request(&Req::get("/api/v1/config")));
    }

    #[test]
    fn no_hub_asks_to_choose_one() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        crate::scenes::lists(&mut s);
        s.go(Screen::Topics);
        assert!(!s.waiting().iter().any(|(_, r)| r.path.ends_with("/topics")));
        assert!(names(s).iter().any(|l| l == "Choose a hub"));
    }

    #[test]
    fn subscribing_opens_the_topic_in_messages() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_topics(&mut s);
        on(&TOPICS, "subscribe", "weather")(&mut s);
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.path.ends_with("/subscribe")).unwrap();
        assert_eq!(r.path, format!("/api/v1/rch/{HUB}/topics/weather/subscribe"));
        s.answer(&r.path, Reply::Ok(json!({"subscribed": true})));
        assert_eq!(s.screen, Screen::Messages);
        let p = s.msg.selected.clone().unwrap();
        assert_eq!((p["destination_hash"].as_str(), p["topic_id"].as_str(), p["display_name"].as_str()), (Some(HUB), Some("weather"), Some("# Weather")));
    }

    #[test]
    fn a_subscribed_topic_opens_in_messages_and_others_show_details() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_topics(&mut s);
        on(&TOPICS, "select_topic", "ops")(&mut s);
        assert_eq!((s.screen.clone(), s.topics.selected.as_deref()), (Screen::Topics, Some("ops")));
        on(&TOPICS, "select_topic", "general")(&mut s);
        assert_eq!(s.screen, Screen::Messages);
    }

    #[test]
    fn a_refusing_hub_keeps_its_reason() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        crate::scenes::lists(&mut s);
        s.go(Screen::Topics);
        let mut c = crate::scenes::config();
        c[HUB_KEY] = json!(HUB);
        // Choosing a hub while Topics shows asks it for its topics.
        s.set_config(c);
        s.answer(&format!("/api/v1/rch/{HUB}/topics"), Reply::Refused("Only registered members may use this hub".into()));
        assert!(names(s).iter().any(|l| l == "Only registered members may use this hub"));
    }

    #[test]
    fn a_topic_chat_shows_only_its_posts_and_sends_into_the_topic() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_topic_chat(&mut s);
        let n = names(s);
        assert!(n.iter().any(|l| l == "# General"), "{n:?}");
        assert!(n.iter().any(|l| l == "Storm front reaches the valley at 18:00."), "{n:?}");
        assert!(n.iter().any(|l| l == "Topic on Halifax RCH"), "the hub's name labels the topic: {n:?}");
        assert!(!n.iter().any(|l| l == "mission-sync"), "hub replies stay out of the topic");
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_topic_chat(&mut s);
        s.msg.draft = TextEdit::new("On my way");
        crate::screens::messages::send(&mut s);
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.path == "/api/v1/lxmf-messages/send").unwrap();
        let body = r.body.unwrap();
        assert_eq!(body["lxmf_message"]["destination_hash"], HUB);
        assert_eq!(body["lxmf_message"]["fields"]["topic_id"], "general");
    }

    #[test]
    fn leaving_asks_then_unsubscribes_and_closes() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_topic_chat(&mut s);
        on(&TOPICS, "leave_topic", "general")(&mut s);
        let Some(crate::Modal::Confirm(_, ok)) = s.modal.take() else { panic!("no confirm") };
        ok(&mut s);
        let path = format!("/api/v1/rch/{HUB}/topics/general/unsubscribe");
        assert!(s.waiting().iter().any(|(_, r)| r.path == path && r.method == "POST"));
        s.answer(&path, Reply::Ok(json!({"subscribed": false})));
        assert!(s.msg.selected.is_none());
    }

    #[test]
    fn hub_address_is_validated_then_saved() {
        let mut s = Ui::new(None, DEFAULT_DAEMON);
        scene_topic_hub(&mut s);
        s.topics.address = TextEdit::new("nope");
        use_address_gesture()(&mut s);
        assert!(s.topics.address_invalid);
        s.topics.address = TextEdit::new(" ABCDEF0123456789ABCDEF0123456789 ");
        use_address_gesture()(&mut s);
        let (_, r) = s.waiting().into_iter().find(|(_, r)| r.method == "PATCH").unwrap();
        assert_eq!(r.body, Some(json!({"config": {HUB_KEY: "abcdef0123456789abcdef0123456789"}})));
        let n = names(s);
        assert!(n.iter().any(|l| l == "Show topics") && n.iter().any(|l| l == "Available hubs"), "{n:?}");
    }
}
