use super::*;
use crate::daemon::{CONVERSATIONS, HISTORY, SEND, changes_messages, outcome};
use digitalrust_client_core::controller::Controller;
use digitalrust_client_core::transport::{Answer, Call};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn ui(scene: Scene) -> Ui {
    let mut u = Ui::new(Chat::new(None), DEFAULT_DAEMON);
    scene(&mut u);
    u
}

fn runtime(scene: Scene) -> Runtime<Ui> {
    let mut rt = Runtime::new(ui(scene), view, (1040.0, 700.0), Env { system_dark: true, scale: 1.0 });
    rt.frame(1.0 / 60.0);
    rt
}

fn press(rt: &mut Runtime<Ui>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
}

fn focused(rt: &Runtime<Ui>) -> String {
    rt.elements().iter().find(|e| e.focused).map(|e| format!("{} {}", e.role, e.label.clone().unwrap_or_default())).unwrap_or_default()
}

fn names(rt: &Runtime<Ui>) -> Vec<String> {
    let tree = rt.accessibility_tree();
    tree.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(|l| format!("{:?} {l}", n.role()))).collect()
}

fn shows(rt: &Runtime<Ui>, text: &str) -> bool {
    names(rt).iter().any(|n| n.contains(text))
}

fn contents(u: &Ui) -> Vec<String> {
    u.chat.history.records().unwrap_or_default().iter().map(|r| text_of(r, "content")).collect()
}

// --- The adapter's mapping of the daemon's answers ---

#[test]
fn a_daemon_failure_is_never_an_empty_list() {
    assert_eq!(outcome(CONVERSATIONS, 500, "oops"), Outcome::Failed);
    assert_eq!(outcome(CONVERSATIONS, 200, "not json"), Outcome::Failed);
    assert_eq!(outcome(CONVERSATIONS, 200, r#"{"conversations":[]}"#), Outcome::Found(Answer::Many(vec![])));
    assert_eq!(outcome(HISTORY, 404, ""), Outcome::NotFound);
    assert_eq!(outcome(SEND, 403, ""), Outcome::Refused(Refused::NotAllowed));
    match outcome(SEND, 400, r#"{"message":"invalid destination"}"#) {
        Outcome::Refused(Refused::InvalidInput(i)) => assert_eq!(i.message, "invalid destination"),
        o => panic!("{o:?}"),
    }
}

#[test]
fn history_comes_oldest_first_with_the_daemons_state() {
    let Outcome::Found(Answer::Many(rs)) = outcome(HISTORY, 200, &scenes::history()) else { panic!() };
    let got: Vec<_> = rs.iter().map(|r| (text_of(r, "content"), text_of(r, "state"), flag(r, "incoming"))).collect();
    assert_eq!(got[0].0, "hello from A");
    assert_eq!(got[2], ("Copy that. Holding at the bridge until 18:00.".into(), "delivered".into(), true));
}

#[test]
fn only_message_events_trigger_a_reread() {
    assert!(changes_messages(r#"{"type":"lxmf.delivery","lxmf_message":{}}"#), "an incoming message");
    assert!(changes_messages(r#"{"type":"lxmf_message_created","lxmf_message":{}}"#));
    assert!(changes_messages(r#"{"type":"lxmf_message_state_updated"}"#));
    assert!(!changes_messages(r#"{"type":"announce"}"#));
    assert!(!changes_messages("garbage"));
}

#[test]
fn delivery_wording_never_claims_more_than_the_daemon() {
    assert_eq!(Chat::state_label("outbound", false), "Queued");
    assert_eq!(Chat::state_label("sent", false), "Sent");
    assert_eq!(Chat::state_label("delivered", false), "Delivered");
    assert_eq!(Chat::state_label("failed", false), "Failed");
    assert_eq!(Chat::state_label("delivered", true), "Received");
}

#[test]
fn an_unreachable_daemon_is_out_of_reach_not_empty() {
    // Port 9 (discard) on loopback is closed on a normal machine.
    let d = crate::daemon::Daemon::new("127.0.0.1:9");
    assert!(d.call_blocking(&Call { operation: CONVERSATIONS, entity: None, input: Fields::new() }).is_err());
}

// --- Chat flow: drafts, endings, stale answers ---

#[test]
fn a_lost_send_keeps_the_draft_and_is_not_retried() {
    let u = ui(scenes::failed_send);
    assert_eq!(u.draft.text.as_str(), "Moving to grid 4 now");
    assert!(u.chat.note.as_deref().unwrap().contains("may or may not be queued, and it is not sent again"));
    assert!(u.chat.send.waiting.is_none(), "no automatic retry");
}

#[test]
fn a_refused_send_keeps_the_draft_and_a_taken_one_clears_it() {
    let mut u = ui(scenes::chat);
    u.draft = TextEdit::new("hi");
    u.send();
    let id = u.chat.send.waiting.unwrap();
    u.apply(Event::Answer(id, Ok(outcome(SEND, 400, r#"{"message":"too large"}"#))));
    assert_eq!(u.draft.text.as_str(), "hi");
    assert!(u.chat.note.as_deref().unwrap().contains("too large"));

    u.send();
    let id = u.chat.send.waiting.unwrap();
    let taken = r#"{"lxmf_message":{"hash":"c4","content":"hi","is_incoming":false,"state":"outbound","timestamp":1}}"#;
    u.apply(Event::Answer(id, Ok(outcome(SEND, 200, taken))));
    assert_eq!(u.draft.text.as_str(), "", "the daemon took it");
    assert!(u.chat.history.waiting.is_some(), "and the conversation is read again from the daemon");
}

#[test]
fn a_late_answer_never_overwrites_a_newer_one() {
    let mut u = ui(scenes::chat);
    u.chat.gesture(Gesture::Choose { action: "list_conversations", entity: None });
    let old = u.chat.history.waiting.unwrap();
    u.apply(Event::Changed);
    let new = u.chat.history.waiting.unwrap();
    u.apply(Event::Answer(new, Ok(outcome(HISTORY, 200, r#"{"lxmf_messages":[{"hash":"n","content":"newest","is_incoming":true,"state":"delivered","timestamp":2}]}"#))));
    u.apply(Event::Answer(old, Ok(outcome(HISTORY, 200, r#"{"lxmf_messages":[]}"#))));
    assert_eq!(contents(&u), ["newest"]);
}

#[test]
fn out_of_reach_keeps_earlier_data_and_reconnect_rereads() {
    let mut u = ui(scenes::out_of_reach);
    assert!(matches!(u.chat.reach, Reach::Down { .. }));
    assert_eq!(contents(&u).len(), 3, "earlier messages stay");
    u.apply(Event::Link(true));
    assert!(u.chat.conversations.waiting.is_some() && u.chat.history.waiting.is_some(), "authoritative refresh on reconnect");
}

#[test]
fn the_controller_raises_send_message_for_the_selected_peer() {
    let draft = Fields::from([("content".to_owned(), Value::text("hi"))]);
    let a = chat::ChatClient.raise(Gesture::Submit { action: "send_message", entity: Some(Id::from_text(scenes::B)), draft: draft.clone() }).unwrap();
    assert_eq!((a.controller, a.name, a.input), ("ChatClient", "send_message", draft));
}

// --- Keyboard and screen reader ---

#[test]
fn keyboard_reaches_search_peers_composer_and_send() {
    let mut rt = runtime(|s| {
        scenes::chat(s);
        s.draft = TextEdit::new("hi");
    });
    let mut stops = Vec::new();
    for _ in 0..5 {
        press(&mut rt, Key::Tab);
        stops.push(focused(&rt));
    }
    assert!(stops[0].ends_with("Search conversations"), "{stops:#?}");
    assert!(stops[1].ends_with("Peer B, unread"), "{stops:#?}");
    assert!(stops[2].ends_with("Field Station 7"), "{stops:#?}");
    assert!(stops[3].ends_with("Message"), "{stops:#?}");
    assert!(stops[4].ends_with("Send"), "{stops:#?}");
}

#[test]
fn keyboard_opens_a_nearby_peer() {
    let mut rt = runtime(scenes::chat);
    for _ in 0..3 {
        press(&mut rt, Key::Tab);
    }
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.chat.selected.as_ref().map(|(_, n)| n.as_str()), Some("Field Station 7"));
}

#[test]
fn search_filters_loaded_peers() {
    let rt = runtime(|s| {
        scenes::chat(s);
        s.search = TextEdit::new("field");
    });
    assert!(shows(&rt, "Field Station 7") && !shows(&rt, "Peer B, unread"), "{:#?}", names(&rt));
}

#[test]
fn screen_reader_gets_messages_states_and_connection() {
    let rt = runtime(scenes::chat);
    for want in ["Daemon at 127.0.0.1:9337: connected", "Conversations", "Peer B, unread", "Heard nearby", "hello from A", "Delivered", "Received", "Message", "Send"] {
        assert!(shows(&rt, want), "{want} missing: {:#?}", names(&rt));
    }
}

#[test]
fn each_empty_state_says_what_it_is() {
    assert!(shows(&runtime(scenes::empty), "No conversations yet."));
    assert!(shows(&runtime(scenes::loading), "Loading conversations"));
    let rt = runtime(scenes::out_of_reach);
    assert!(shows(&rt, "out of reach since") && shows(&rt, "Earlier data, received at"));
}

// --- Against real daemons: two disposable peers (see README). ---

fn wait_for(u: &mut Ui, what: &str, ok: impl Fn(&Ui) -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !ok(u) {
        assert!(std::time::Instant::now() < until, "timed out waiting for {what}");
        let e = u.chat.link.as_ref().unwrap().events.recv_timeout(std::time::Duration::from_millis(200));
        if let Ok(e) = e {
            u.apply(e);
        }
    }
}

#[test]
#[ignore = "needs two running daemons: YARA_TEST_DAEMON_A/B and YARA_TEST_PEER_A/B"]
fn two_daemons_exchange_text_with_live_updates() {
    let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"));
    let (a, b, peer_a, peer_b) = (env("YARA_TEST_DAEMON_A"), env("YARA_TEST_DAEMON_B"), env("YARA_TEST_PEER_A"), env("YARA_TEST_PEER_B"));
    let mut ua = Ui::new(Chat::new(Some(Link::start(&a))), &a);
    let mut ub = Ui::new(Chat::new(Some(Link::start(&b))), &b);
    wait_for(&mut ua, "A's conversations", |u| u.chat.conversations.records().is_some() && u.chat.reach == Reach::Up);
    wait_for(&mut ub, "B's conversations", |u| u.chat.conversations.records().is_some() && u.chat.reach == Reach::Up);
    // B has A's conversation open before anything is sent, so only an event can bring the new message.
    ub.chat.gesture(Gesture::Choose { action: "open", entity: Some(Id::from_text(peer_a.as_str())) });
    wait_for(&mut ub, "B's history", |u| u.chat.history.records().is_some());

    ua.chat.gesture(Gesture::Choose { action: "open", entity: Some(Id::from_text(peer_b.as_str())) });
    let text = format!("native prototype {}", chat::now());
    ua.draft = TextEdit::new(text.as_str());
    ua.send();
    wait_for(&mut ua, "the daemon to take the message", |u| u.draft.text.is_empty());
    wait_for(&mut ua, "delivered state on A", |u| u.chat.history.records().unwrap_or_default().iter().any(|r| text_of(r, "content") == text && text_of(r, "state") == "delivered"));
    wait_for(&mut ub, "B to show the received message from the WebSocket", |u| u.chat.history.records().unwrap_or_default().iter().any(|r| text_of(r, "content") == text && flag(r, "incoming")));
    let n = ub.chat.history.records().unwrap().iter().filter(|r| text_of(r, "content") == text).count();
    assert_eq!(n, 1, "no duplicate");
}

#[test]
fn unread_shows_before_any_conversation_is_open() {
    let rt = runtime(|s| scenes::answer_all(s, &scenes::conversations(), &scenes::peers(), None));
    assert!(shows(&rt, "Peer B, unread"), "{:#?}", names(&rt));
}
