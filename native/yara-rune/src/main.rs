//! YARA native frontend on Rune + Dionysus UI Kit (issues #2 to #4): one chat-first window against the
//! existing daemon's loopback API. Views only emit gestures; `chat` decides UI flow, `daemon` speaks HTTP.
//! `cargo run -- --daemon 127.0.0.1:9337` opens a window; `-- --scene NAME --snap out.png` renders headless.

#![forbid(unsafe_code)]

mod chat;
mod daemon;
#[cfg(test)]
mod tests;

use chat::{Chat, Reach};
use daemon::{Event, Link};
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::{Outcome, Record, Refused, Unreachable};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::id::Id;
use rune::{AppSpec, Color, Cx, El, LiveRegion, ScrollSpec, TextEdit, TextStyle, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, PaletteSeed, TextInput};

pub const DEFAULT_DAEMON: &str = "127.0.0.1:9337";

pub struct Ui {
    pub chat: Chat,
    pub search: TextEdit,
    pub draft: TextEdit,
    pub address: String,
}

impl Ui {
    pub fn new(chat: Chat, address: &str) -> Self {
        Ui { chat, search: TextEdit::default(), draft: TextEdit::default(), address: address.to_owned() }
    }

    fn send(&mut self) {
        let Some((peer, _)) = self.chat.selected.clone() else { return };
        let draft = Fields::from([("content".to_owned(), Value::text(self.draft.text.as_str()))]);
        self.chat.gesture(Gesture::Submit { action: "send_message", entity: Some(peer), draft });
    }

    /// Applies one adapter event; a send the daemon took clears the draft, anything else keeps it.
    pub fn apply(&mut self, e: Event) {
        if self.chat.apply(e) {
            self.draft = TextEdit::default();
        }
    }
}

fn init() -> Ui {
    let args = rune::extra_args();
    let address = args.iter().position(|a| a == "--daemon").and_then(|i| args.get(i + 1)).map_or(DEFAULT_DAEMON, String::as_str);
    // Headless evidence scenes feed their own answers; they never touch a daemon.
    let headless = std::env::args().any(|a| a == "--scene");
    Ui::new(Chat::new((!headless).then(|| Link::start(address))), address)
}

fn poll(s: &mut Ui, _now: f64, _tx: &mut Tx) -> bool {
    let mut events = Vec::new();
    if let Some(l) = &s.chat.link {
        events.extend(l.events.try_iter());
    }
    let changed = !events.is_empty();
    for e in events {
        s.apply(e);
    }
    changed
}

/// DUK §5 "Yara", on REM Night ops: navy surface #06142F, accent #64BEFF, solid control border #4F78B5.
pub fn yara() -> Kit {
    let c = |h| rune::color::hex(h).expect("valid hex");
    let (bg, accent) = (c("#06142F"), c("#64BEFF"));
    let mut k = Kit::from_palette(PaletteSeed { bg, fg: c("#E6F1FF"), accent });
    // rune-kit paints its primary (Contrast) button in the foreground colour; primary actions carry the accent.
    k.c.bg_contrast = accent;
    k.c.text_contrast = bg;
    k.c.icon_contrast = bg;
    // REM's translucent border fails the contrast target; DUK §5 makes it solid (4.0:1).
    k.c.border_base = c("#4F78B5");
    k
}

fn hex(h: &str) -> Color {
    rune::color::hex(h).expect("valid hex")
}

fn heading(t: &str, k: &Kit) -> El {
    text(t).font(TextStyle::new(15.0, 600.0)).color(k.c.text_strong).role("heading")
}

fn quiet(t: impl Into<String>, k: &Kit) -> El {
    text(t).color(k.c.text_weak).wrap()
}

/// UTC wall-clock time of a Unix timestamp, as HH:MM.
fn clock(secs: u64) -> String {
    format!("{:02}:{:02} UTC", secs / 3600 % 24, secs / 60 % 60)
}

fn value<'a>(r: &'a Record, k: &str) -> Option<&'a Value> {
    r.values.get(k)
}

fn text_of(r: &Record, k: &str) -> String {
    match value(r, k) {
        Some(Value::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

fn flag(r: &Record, k: &str) -> bool {
    matches!(value(r, k), Some(Value::Bool(true)))
}

fn int_of(r: &Record, k: &str) -> i64 {
    match value(r, k) {
        Some(Value::Int(n)) => *n,
        _ => 0,
    }
}

/// What a request boundary shows when there is no data: each ending in its own words (DUK §3).
fn ended(slot: &chat::Slot, what: &str) -> Option<String> {
    if slot.records().is_some() {
        return None;
    }
    Some(match (&slot.ended, slot.waiting) {
        (_, Some(_)) => format!("Loading {what}…"),
        (None, None) => String::new(),
        (Some(Err(Unreachable)), _) => format!("The daemon is out of reach: no {what} received."),
        (Some(Ok(Outcome::NotFound)), _) => format!("The daemon has no {what} for this."),
        (Some(Ok(Outcome::Refused(Refused::NotAllowed))), _) => format!("The daemon does not allow reading {what}."),
        (Some(Ok(Outcome::Refused(Refused::UnknownOperation))), _) => format!("This daemon cannot list {what}."),
        (Some(Ok(Outcome::Refused(Refused::InvalidInput(i)))), _) => format!("The daemon refused: {}", i.message),
        (Some(Ok(_)), _) => format!("The daemon failed to read {what}."),
    })
}

fn earlier(slot: &chat::Slot, reach: Reach) -> Option<String> {
    match (reach, slot.at) {
        (Reach::Down { .. }, Some(at)) if slot.records().is_some() => Some(format!("Earlier data, received at {}", clock(at))),
        _ => None,
    }
}

fn matches(r: &Record, q: &str) -> bool {
    q.is_empty() || text_of(r, "name").to_lowercase().contains(q) || r.id.as_str().contains(q)
}

fn peer_button(r: &Record, s: &Ui, k: &Kit, detail: String) -> El {
    let id = r.id.clone();
    let current = s.chat.selected.as_ref().is_some_and(|(sel, _)| *sel == id);
    let name = text_of(r, "name");
    let label = if detail.is_empty() { name } else { format!("{name}, {detail}") };
    Button::new(label)
        .variant(if current { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
        .on_press(move |s: &mut Ui| s.chat.gesture(Gesture::Choose { action: "open", entity: Some(id.clone()) }))
        .build(k)
        .press_on_return()
        .w_full()
}

fn sidebar(s: &Ui, k: &Kit) -> El {
    let q = s.search.text.as_str().trim().to_lowercase();
    let search = TextInput::new(&s.search).label("Search conversations").placeholder("Search loaded peers").width(None).on_edit(|s: &mut Ui| &mut s.search).build(k);
    let mut pane = col().key("conversations").w(300.0).h_full().padding(14.0).gap(8.0).fill(k.c.layer_01).child(heading("Conversations", k)).child(search);
    if let Some(note) = earlier(&s.chat.conversations, s.chat.reach) {
        pane = pane.child(text(note).font(k.ty.small).color(hex("#FFC864")));
    }
    let mut list = col().key("list").w_full().gap(2.0);
    let known: Vec<&Id> = s.chat.conversations.records().unwrap_or_default().iter().map(|r| &r.id).collect();
    match s.chat.conversations.records() {
        Some([]) => list = list.child(quiet("No conversations yet.", k)),
        Some(rs) => {
            for r in rs.iter().filter(|r| matches(r, &q)) {
                let mut detail = Vec::new();
                if flag(r, "unread") {
                    detail.push("unread".to_owned());
                }
                if int_of(r, "failed") > 0 {
                    detail.push(format!("{} failed", int_of(r, "failed")));
                }
                list = list.child(peer_button(r, s, k, detail.join(", ")));
            }
        }
        None => list = list.child(quiet(ended(&s.chat.conversations, "conversations").unwrap_or_default(), k)),
    }
    if let Some(rs) = s.chat.peers.records() {
        let nearby: Vec<&Record> = rs.iter().filter(|r| !known.contains(&&r.id) && matches(r, &q)).collect();
        if !nearby.is_empty() {
            list = list.child(text("Heard nearby").font(k.ty.small).color(k.c.text_weak).role("heading").py(6.0));
            for r in nearby {
                list = list.child(peer_button(r, s, k, String::new()));
            }
        }
    }
    pane.child(list.grow(1.0).shrink().scroll(ScrollSpec { stick_bottom: false }))
}

fn bubble(r: &Record, k: &Kit) -> El {
    let incoming = flag(r, "incoming");
    let state = Chat::state_label(&text_of(r, "state"), incoming);
    let mut meta = format!("{} · {state}", clock(int_of(r, "timestamp").max(0) as u64));
    let failure = text_of(r, "failure");
    if !failure.is_empty() {
        meta = format!("{meta}: {failure}");
    }
    let tone = match state {
        "Failed" | "Cancelled" => hex("#FF8A8A"),
        "Delivered" => hex("#7CE8B5"),
        _ => k.c.text_weak,
    };
    let b = col()
        .max_w(560.0)
        .padding(10.0)
        .gap(4.0)
        .radius(10.0)
        .fill(if incoming { k.c.layer_02 } else { hex("#0E2C5C") })
        .child(text(text_of(r, "content")).color(k.c.text_strong).wrap())
        .child(text(meta).font(k.ty.small).color(tone));
    let line = row().w_full();
    if incoming { line.child(b) } else { line.justify_end().child(b) }
}

fn thread(s: &Ui, k: &Kit) -> El {
    let Some((_, name)) = &s.chat.selected else {
        return col().key("thread").grow(1.0).h_full().padding(14.0).gap(12.0).child(heading("Messages", k)).child(quiet("Pick a conversation to see its messages.", k));
    };
    let mut pane = col().key("thread").grow(1.0).h_full().padding(14.0).gap(10.0).child(heading(name, k));
    if let Some(note) = earlier(&s.chat.history, s.chat.reach) {
        pane = pane.child(text(note).font(k.ty.small).color(hex("#FFC864")));
    }
    let mut msgs = col().key("messages").w_full().gap(8.0);
    match s.chat.history.records() {
        Some([]) => msgs = msgs.child(quiet("No messages yet. Say hello.", k)),
        Some(rs) => {
            for r in rs {
                msgs = msgs.child(bubble(r, k));
            }
        }
        None => msgs = msgs.child(quiet(ended(&s.chat.history, "messages").unwrap_or_default(), k)),
    }
    let sending = s.chat.send.waiting.is_some();
    let composer = TextInput::new(&s.draft).label("Message").placeholder("Write a message").width(None).on_edit(|s: &mut Ui| &mut s.draft).build(k);
    let send = Button::new(if sending { "Sending…" } else { "Send" })
        .variant(ButtonVariant::Contrast)
        .disabled(sending || s.draft.text.trim().is_empty())
        .on_press(|s: &mut Ui| s.send())
        .build(k)
        .press_on_return();
    pane = pane.child(msgs.grow(1.0).shrink().scroll(ScrollSpec { stick_bottom: true }));
    if let Some(note) = &s.chat.note {
        pane = pane.child(text(note.clone()).color(hex("#FFC864")).wrap().live_region(LiveRegion::Polite));
    }
    pane.child(row().key("composer").w_full().gap(8.0).center_y().child(composer.grow(1.0)).child(send))
}

pub fn view(s: &Ui, _: &mut Cx<Ui>) -> El {
    let k = &yara();
    let (status, tone) = match s.chat.reach {
        Reach::Unknown => (format!("Daemon at {}: connecting…", s.address), k.c.text_weak),
        Reach::Up => (format!("Daemon at {}: connected", s.address), hex("#7CE8B5")),
        Reach::Down { since } => (format!("Daemon at {}: out of reach since {}", s.address, clock(since)), hex("#FFC864")),
    };
    let header = row()
        .key("header")
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .center_y()
        .fill(k.c.layer_01)
        .child(text("YARA").font(TextStyle::new(18.0, 700.0)).color(k.c.text_strong).role("heading"))
        .child(text(status).font(k.ty.small).color(tone).live_region(LiveRegion::Polite));
    let body = col().key("shell").w_full().h_full().fill(k.c.bg_base).child(header).child(row().key("main").w_full().grow(1.0).shrink().child(sidebar(s, k)).child(thread(s, k)));
    rune_kit::root(body, Vec::new())
}

/// A named starting state for headless evidence (`--scene NAME`), fed the daemon's answers by hand.
type Scene = fn(&mut Ui);

const SCENES: &[(&str, Scene)] = &[
    ("chat", |s| scenes::chat(s)),
    ("list", |s| scenes::answer_all(s, &scenes::conversations(), &scenes::peers(), None)),
    ("empty", |s| scenes::empty(s)),
    ("loading", |s| scenes::loading(s)),
    ("out-of-reach", |s| scenes::out_of_reach(s)),
    ("failed-send", |s| scenes::failed_send(s)),
];

pub mod scenes {
    use super::*;
    use crate::daemon::{CONVERSATIONS, HISTORY, PEERS, outcome};

    pub const A: &str = "0ab3a052e2523262bd1db6eb1c6ee455";
    pub const B: &str = "e9f28147100b551d4f607531b6a9af20";
    pub const C: &str = "5f1c0e2b9a7d4c3e8f6a1b2c3d4e5f60";

    pub fn conversations() -> String {
        format!(r#"{{"conversations":[{{"destination_hash":"{B}","display_name":"Peer B","is_unread":true,"failed_messages_count":0,"updated_at":"1795905131"}}]}}"#)
    }
    pub fn peers() -> String {
        format!(r#"{{"announces":[{{"destination_hash":"{B}","display_name":"Peer B","updated_at":"1795905127"}},{{"destination_hash":"{C}","display_name":"Field Station 7","updated_at":"1795905000"}}]}}"#)
    }
    pub fn history() -> String {
        let m = |h: &str, c: &str, inc: bool, st: &str, t: u64| format!(r#"{{"hash":"{h}","content":"{c}","is_incoming":{inc},"state":"{st}","timestamp":{t},"failure_reason":null}}"#);
        format!(
            r#"{{"lxmf_messages":[{},{},{}]}}"#,
            m("c3", "Copy that. Holding at the bridge until 18:00.", true, "delivered", 1795905300),
            m("c2", "Can you confirm the river crossing is clear?", false, "delivered", 1795905200),
            m("c1", "hello from A", false, "delivered", 1795905131),
        )
    }

    /// Feeds the daemon's answers to whatever the client is waiting for, as the adapter would.
    pub fn answer_all(s: &mut Ui, conv: &str, peers: &str, hist: Option<&str>) {
        s.apply(Event::Link(true));
        let ids = [s.chat.conversations.waiting, s.chat.peers.waiting];
        if let Some(id) = ids[0] {
            s.apply(Event::Answer(id, Ok(outcome(CONVERSATIONS, 200, conv))));
        }
        if let Some(id) = ids[1] {
            s.apply(Event::Answer(id, Ok(outcome(PEERS, 200, peers))));
        }
        if let Some(h) = hist {
            s.chat.gesture(Gesture::Choose { action: "open", entity: Some(Id::from_text(B)) });
            if let Some(id) = s.chat.history.waiting {
                s.apply(Event::Answer(id, Ok(outcome(HISTORY, 200, h))));
            }
        }
    }

    pub fn chat(s: &mut Ui) {
        answer_all(s, &conversations(), &peers(), Some(&history()));
    }
    pub fn empty(s: &mut Ui) {
        answer_all(s, r#"{"conversations":[]}"#, r#"{"announces":[]}"#, None);
    }
    pub fn loading(s: &mut Ui) {
        s.apply(Event::Link(true));
    }
    pub fn out_of_reach(s: &mut Ui) {
        chat(s);
        s.apply(Event::Link(false));
        s.chat.gesture(Gesture::Choose { action: "list_conversations", entity: None });
        for id in [s.chat.conversations.waiting, s.chat.peers.waiting, s.chat.history.waiting].into_iter().flatten() {
            s.apply(Event::Answer(id, Err(Unreachable)));
        }
    }
    pub fn failed_send(s: &mut Ui) {
        chat(s);
        s.draft = TextEdit::new("Moving to grid 4 now");
        s.send();
        if let Some(id) = s.chat.send.waiting {
            s.apply(Event::Answer(id, Err(Unreachable)));
        }
    }
}

fn spec() -> AppSpec<Ui> {
    AppSpec {
        scenes: SCENES,
        poll: Some(poll),
        setup: Some(|s: &mut Ui, waker| {
            if let Some(l) = &s.chat.link {
                l.set_wake(waker);
            }
        }),
        min_size: Some((720.0, 480.0)),
        ..AppSpec::new("YARA", (1040.0, 700.0), init, view)
    }
}

fn main() {
    rune::run(spec());
}
