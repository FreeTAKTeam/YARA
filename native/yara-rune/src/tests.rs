//! App-level tests: the adapter's mapping, the frame and the Messages screen, then a live two-daemon test.
//! Each screen module keeps its own tests too.

use crate::daemon::{CONVERSATIONS, Event, HISTORY, Reply, Req, SEND, changes_messages, outcome, reply};
use crate::scenes::{self, B};
use crate::screens::messages::{self, Menu};
use crate::shell::Screen;
use crate::{Modal, Ui};
use digitalrust_client_core::transport::{Answer, Outcome, Refused};
use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};
use serde_json::json;

fn ui(scene: scenes::Scene) -> Ui {
    let mut u = Ui::new(None, crate::DEFAULT_DAEMON);
    scene(&mut u);
    u
}

fn runtime(scene: scenes::Scene) -> Runtime<Ui> {
    let mut rt = Runtime::new(ui(scene), crate::view, (1280.0, 800.0), Env { system_dark: true, scale: 1.0 });
    rt.frame(1.0 / 60.0);
    rt
}

fn press(rt: &mut Runtime<Ui>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
}

fn focused(rt: &Runtime<Ui>) -> String {
    rt.elements().iter().find(|e| e.focused).and_then(|e| e.label.clone()).unwrap_or_default()
}

fn names(rt: &Runtime<Ui>) -> Vec<String> {
    let tree = rt.accessibility_tree();
    tree.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(|l| format!("{:?} {l}", n.role()))).collect()
}

fn shows(rt: &Runtime<Ui>, t: &str) -> bool {
    names(rt).iter().any(|n| n.contains(t))
}

fn click(rt: &mut Runtime<Ui>, label: &str) -> bool {
    let Some(e) = rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label)) else { return false };
    let [x, y, w, h] = e.rect;
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(cx, cy);
    rt.pointer_down(cx, cy);
    rt.pointer_up(cx, cy);
    rt.frame(1.0 / 60.0);
    true
}

fn ok_modal(u: &mut Ui) {
    match u.modal.take() {
        Some(Modal::Confirm(_, f)) => f(u),
        m => panic!("expected a confirm, got {}", m.is_some()),
    }
}

fn alert_text(u: &Ui) -> String {
    match &u.modal {
        Some(Modal::Alert(m)) => m.clone(),
        _ => String::new(),
    }
}

// --- adapter ---

#[test]
fn a_daemon_failure_is_never_an_empty_list() {
    assert_eq!(outcome(CONVERSATIONS, 500, "oops"), Outcome::Failed);
    assert_eq!(outcome(CONVERSATIONS, 200, "not json"), Outcome::Failed);
    assert_eq!(outcome(CONVERSATIONS, 200, r#"{"conversations":[]}"#), Outcome::Found(Answer::Many(vec![])));
    assert_eq!(outcome(HISTORY, 404, ""), Outcome::NotFound);
    assert_eq!(outcome(SEND, 403, ""), Outcome::Refused(Refused::NotAllowed));
    assert_eq!(reply(500, "x"), Reply::Failed);
    assert_eq!(reply(405, ""), Reply::Unsupported);
    assert_eq!(reply(400, r#"{"message":"too large"}"#), Reply::Refused("too large".into()));
}

#[test]
fn only_message_events_trigger_a_history_reread() {
    assert!(changes_messages(r#"{"type":"lxmf.delivery","lxmf_message":{}}"#));
    assert!(changes_messages(r#"{"type":"lxmf_message_state_updated"}"#));
    assert!(!changes_messages(r#"{"type":"announce"}"#));
}

#[test]
fn an_unreachable_daemon_is_out_of_reach_not_empty() {
    let d = crate::daemon::Daemon::new("127.0.0.1:9");
    assert_eq!(d.request(&Req::get("/api/v1/config")), Reply::Unreachable);
}

// --- frame and navigation ---

#[test]
fn rail_and_masthead_reach_every_screen_by_keyboard() {
    let mut rt = runtime(scenes::lists);
    let mut stops = Vec::new();
    for _ in 0..9 {
        press(&mut rt, Key::Tab);
        stops.push(focused(&rt));
    }
    for want in ["Announce", "Sync messages", "New message", "Messages · 1", "Topics", "Settings", "About"] {
        assert!(stops.iter().any(|s| s == want), "{want} not reached: {stops:?}");
    }
    let mut u = ui(scenes::lists);
    for (to, title) in [(Screen::Interfaces, "Settings"), (Screen::Propagation, "Settings"), (Screen::TopicHub, "Settings"), (Screen::Topics, "Topics"), (Screen::About, "About"), (Screen::ProfileIcon, "Profile icon"), (Screen::InterfaceForm(None), "Add interface")] {
        u.go(to.clone());
        assert_eq!(u.screen.title(), title);
    }
}

#[test]
fn sync_without_a_node_goes_to_propagation() {
    let mut u = ui(scenes::lists);
    u.sync_messages();
    assert_eq!(u.screen, Screen::Propagation);
}

// --- Messages ---

#[test]
fn the_sidebar_shows_both_lists_with_their_states() {
    let rt = runtime(scenes::lists);
    for want in ["Peer B, new", "Bridge post, failed", "Announces", "My identity", "Field Team 1", "Change profile icon", "Announce", "No active chat"] {
        assert!(shows(&rt, want), "{want} missing: {:#?}", names(&rt));
    }
    let rt = runtime(|s| {
        scenes::lists(s);
        s.msg.tab = messages::Tab::Announces;
    });
    assert!(shows(&rt, "Relay North") && shows(&rt, "Peer B"));
    let rt = runtime(|s| {
        scenes::lists(s);
        s.msg.search = TextEdit::new("bridge");
    });
    assert!(shows(&rt, "Bridge post") && !shows(&rt, "Peer B, new"));
    let rt = runtime(|s| s.apply(Event::Link(true)));
    assert!(shows(&rt, "Loading conversations"));
}

#[test]
fn an_open_chat_shows_history_states_facts_and_attachments() {
    let rt = runtime(scenes::chat);
    for want in ["Peer B, set a custom display name", "Direct", "SNR 9.5", "Stamp Cost 8", "hello from A", "Message state: Delivered", "Message state: Sending 100%", "Message state: Failed", "Retry", "Cancel", "Save route-card.txt", "Message", "Delivery method", "Conversation menu"] {
        assert!(shows(&rt, want), "{want} missing: {:#?}", names(&rt));
    }
    let u = ui(scenes::chat);
    assert_eq!(u.msg.messages.first().unwrap()["hash"], "h1", "oldest first");
}

#[test]
fn sending_keeps_the_draft_until_the_daemon_takes_it() {
    let mut u = ui(scenes::chat);
    u.msg.method = Some("direct");
    messages::send(&mut u);
    let (_, req) = u.waiting().into_iter().find(|(_, r)| r.path == "/api/v1/lxmf-messages/send").unwrap();
    assert_eq!(req.body.unwrap(), json!({"delivery_method": "direct", "lxmf_message": {"destination_hash": B, "content": "On my way to the bridge", "fields": {}}}));
    assert!(u.msg.sending);
    u.answer("/api/v1/lxmf-messages/send", Reply::Refused("too large".into()));
    assert_eq!(u.msg.draft.text.as_str(), "On my way to the bridge");
    assert_eq!(alert_text(&u), "too large");
    u.modal = None;

    messages::send(&mut u);
    u.answer("/api/v1/lxmf-messages/send", Reply::Unreachable);
    assert!(alert_text(&u).contains("it is not sent again"));
    assert_eq!(u.msg.draft.text.as_str(), "On my way to the bridge");
    u.modal = None;

    messages::send(&mut u);
    let taken = json!({"lxmf_message": {"hash": "h7", "content": "On my way to the bridge", "state": "outbound", "is_incoming": false, "source_hash": scenes::A, "destination_hash": B}});
    u.answer("/api/v1/lxmf-messages/send", Reply::Ok(taken));
    assert_eq!(u.msg.draft.text.as_str(), "");
    assert_eq!(u.msg.messages.last().unwrap()["hash"], "h7");
    assert!(!u.msg.sending);
}

#[test]
fn attachments_go_into_fields_and_big_messages_ask_first() {
    let mut u = ui(scenes::chat);
    u.msg.files.push(("a.txt".into(), b"hi".to_vec()));
    u.msg.image = Some(("png".into(), vec![1, 2, 3]));
    messages::send(&mut u);
    let (_, req) = u.waiting().into_iter().find(|(_, r)| r.path.ends_with("/send")).unwrap();
    let f = &req.body.unwrap()["lxmf_message"]["fields"];
    assert_eq!(f["file_attachments"][0], json!({"file_name": "a.txt", "file_bytes": "aGk="}));
    assert_eq!(f["image"], json!({"image_type": "png", "image_bytes": "AQID"}));

    let mut u = ui(scenes::chat);
    u.msg.files.push(("big.bin".into(), vec![0; 950_000]));
    messages::send(&mut u);
    assert!(matches!(&u.modal, Some(Modal::Confirm(m, _)) if m.contains("exceeds 900KB")));
    assert!(!u.waiting().iter().any(|(_, r)| r.path.ends_with("/send")), "nothing sent before the confirm");
}

#[test]
fn history_pages_backwards_and_drops_stale_answers() {
    let mut u = ui(scenes::chat);
    assert!(!u.msg.has_more, "six messages: fewer than a page");
    u.msg.has_more = true;
    messages::load_page(&mut u);
    let (_, r) = u.waiting().into_iter().find(|(_, r)| r.path.contains("/conversation/")).unwrap();
    assert!(r.path.ends_with("&after_id=1"), "{}", r.path);
    // The peer changes before the answer: it is dropped.
    messages::select(&mut u, json!({"destination_hash": scenes::C, "display_name": "Field Station 7"}));
    let stale = u.waiting().into_iter().find(|(_, r)| r.path.ends_with("&after_id=1")).unwrap().0;
    u.land(stale, Reply::Ok(json!({"lxmf_messages": [{"hash": "old", "source_hash": B, "destination_hash": scenes::A}]})));
    assert!(u.msg.messages.iter().all(|m| m["hash"] != "old"));
}

#[test]
fn a_message_event_rereads_the_open_conversation() {
    let mut u = ui(scenes::chat);
    u.apply(Event::Changed);
    let waiting: Vec<String> = u.waiting().into_iter().map(|(_, r)| r.path).collect();
    assert!(waiting.iter().any(|p| p.starts_with(&format!("/api/v1/lxmf-messages/conversation/{B}?count=30"))), "{waiting:?}");
    assert!(waiting.iter().any(|p| p.ends_with("/mark-as-read")));
    assert!(u.chat.conversations.waiting.is_some(), "and the list");
}

#[test]
fn compose_checks_the_address() {
    let mut u = ui(scenes::lists);
    u.compose_new();
    match u.modal.take() {
        Some(Modal::Prompt { then, .. }) => then(&mut u, "lxmf@short".into()),
        _ => panic!("expected the address prompt"),
    }
    let (_, r) = u.waiting().into_iter().find(|(_, r)| r.path.starts_with("/api/v1/announces?destination_hash=short")).unwrap();
    assert!(r.path.ends_with("limit=1"));
    u.answer("/api/v1/announces?destination_hash=short", Reply::Ok(json!({"announces": []})));
    assert_eq!(alert_text(&u), "Invalid Address");

    let mut u = ui(scenes::lists);
    messages::compose(&mut u, Some("0123456789abcdef0123456789abcdee".into()));
    u.answer("/api/v1/announces?destination_hash=", Reply::Ok(json!({"announces": []})));
    assert_eq!(u.msg.selected.as_ref().unwrap()["display_name"], "Unknown Peer");

    // The Rust daemon ignores the filter and lists every announce: the matching one wins, never the first.
    let want = "0123456789abcdef0123456789abcdee";
    let mut u = ui(scenes::lists);
    messages::compose(&mut u, Some(want.into()));
    u.answer("/api/v1/announces?destination_hash=", Reply::Ok(json!({"announces": [
        {"destination_hash": "ffffffffffffffffffffffffffffffff", "display_name": "Someone else"},
        {"destination_hash": want, "display_name": "The one asked for"}]})));
    assert_eq!(u.msg.selected.as_ref().unwrap()["display_name"], "The one asked for");

    let mut u = ui(scenes::lists);
    messages::compose(&mut u, Some(want.into()));
    u.answer("/api/v1/announces?destination_hash=", Reply::Ok(json!({"announces": [{"destination_hash": "ffffffffffffffffffffffffffffffff", "display_name": "Someone else"}]})));
    assert_eq!(u.msg.selected.as_ref().unwrap()["destination_hash"], want);
}

#[test]
fn delete_and_custom_name_follow_the_web_flows() {
    let mut u = ui(scenes::chat);
    u.msg.menu = Some(Menu::Peer);
    messages::delete_history(&mut u);
    assert!(u.waiting().iter().all(|(_, r)| r.method != "DELETE"), "asks first");
    ok_modal(&mut u);
    assert!(u.waiting().iter().any(|(_, r)| r.method == "DELETE" && r.path == format!("/api/v1/lxmf-messages/conversation/{B}")));

    let mut u = ui(scenes::chat);
    messages::custom_name(&mut u);
    match u.modal.take() {
        Some(Modal::Prompt { then, .. }) => then(&mut u, "Bridge team".into()),
        _ => panic!("expected the name prompt"),
    }
    let (_, r) = u.waiting().into_iter().find(|(_, r)| r.path.ends_with("/custom-display-name/update")).unwrap();
    assert_eq!(r.body.unwrap(), json!({"display_name": "Bridge team"}));
    u.answer(&format!("/api/v1/destination/{B}/custom-display-name/update"), Reply::Ok(json!({})));
    u.answer(&format!("/api/v1/destination/{B}/custom-display-name"), Reply::Ok(json!({"custom_display_name": "Bridge team"})));
    assert_eq!(u.msg.selected.as_ref().unwrap()["custom_display_name"], "Bridge team");
}

/// A right click in the middle of the element that reads `t`.
fn right_click(rt: &mut Runtime<Ui>, t: &str) {
    let e = rt.elements().into_iter().find(|e| [&e.label, &e.text].iter().any(|x| x.as_deref() == Some(t))).unwrap_or_else(|| panic!("{t} not on screen"));
    let [x, y, w, h] = e.rect;
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(cx, cy);
    rt.secondary_down(cx, cy);
    rt.secondary_up(cx, cy);
    rt.frame(1.0 / 60.0);
}

/// A chat with the app's frame loop running and a clipboard in memory.
fn copying(scene: scenes::Scene) -> (Runtime<Ui>, rune::clipboard::MemoryClipboard) {
    let mut rt = runtime(scene);
    rt.poll = Some(crate::poll);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    (rt, board)
}

fn copied(board: &rune::clipboard::MemoryClipboard) -> Option<String> {
    board.text().map(|t| t.to_string())
}

#[test]
fn a_right_click_on_a_message_copies_its_text() {
    let (mut rt, board) = copying(scenes::chat);
    for text in ["Copy that. Holding at the bridge until 18:00.", "Can you confirm the river crossing is clear?"] {
        right_click(&mut rt, text);
        assert_eq!(rt.state.last_action, Some(("MessagesClient", "open_message_menu")), "{text}");
        assert!(rt.state.msg.actions.is_none(), "a right click does not open the Delete bar");
        assert!(click(&mut rt, "Copy"), "the menu offers Copy");
        rt.frame(1.0 / 60.0);
        assert_eq!(copied(&board).as_deref(), Some(text));
        assert!(rt.state.msg.message_menu.is_none() && rt.state.modal.is_none(), "the menu closes, with no dialog");
    }
}

#[test]
fn the_message_menu_works_by_keyboard_and_escape_closes_it() {
    let (mut rt, board) = copying(scenes::chat);
    let reached = (0..80).any(|_| {
        press(&mut rt, Key::Tab);
        focused(&rt) == "Message state: Failed"
    });
    assert!(reached, "a message's state is reachable by Tab");
    rt.key(KeyEvent { key: Key::Function(10), mods: Mods { shift: true, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.msg.message_menu.is_some(), "Shift+F10 opens the message's menu");
    press(&mut rt, Key::Escape);
    assert!(rt.state.msg.message_menu.is_none(), "Escape closes it");
    assert_eq!(copied(&board), None, "and copies nothing");
    press(&mut rt, Key::ContextMenu);
    assert!(rt.state.msg.message_menu.is_some(), "so does the Menu key");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    rt.frame(1.0 / 60.0);
    assert_eq!(copied(&board).as_deref(), Some("Moving to grid 4 now"));
}

#[test]
fn copy_takes_the_text_as_shown_and_only_where_there_is_text() {
    use crate::screens::message_menu::words;
    let topic = json!({"content": "corvo > Bridge is clear > go", "fields": {"sender_id": B}});
    assert_eq!(words(&topic), Some("Bridge is clear > go"), "without the hub's nick prefix");
    assert_eq!(words(&json!({"content": "a > b\nc", "fields": {}})), Some("a > b\nc"), "a peer's own text whole");
    assert_eq!(words(&json!({"content": "", "fields": {"image": {}}})), None);

    // An attachment without text has nothing to copy, so no menu opens.
    let (mut rt, _) = copying(|s| {
        scenes::chat(s);
        s.msg.messages.iter_mut().find(|m| m["hash"] == "h5").unwrap()["content"] = json!("");
    });
    right_click(&mut rt, "Save route-card.txt");
    assert!(rt.state.msg.message_menu.is_none());
}

#[test]
fn a_clipboard_that_refuses_the_copy_is_reported() {
    let (mut rt, board) = copying(scenes::chat);
    board.fail_writes(Some("clipboard busy"));
    right_click(&mut rt, "Moving to grid 4 now");
    assert!(click(&mut rt, "Copy"));
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert!(alert_text(&rt.state).contains("clipboard busy"), "{}", alert_text(&rt.state));
}

#[test]
fn contacts_are_saved_per_identity_listed_and_removed() {
    let mut rt = runtime(scenes::chat);
    assert!(click(&mut rt, "Conversation menu"));
    assert!(click(&mut rt, "Add to Contacts"), "the chat menu adds the peer");
    assert!(click(&mut rt, "Contacts"));
    assert!(rt.elements().iter().any(|e| e.label.as_deref() == Some("Contacts") && e.help.as_deref() == Some("1 contact")), "the count shows on hover");
    assert!(shows(&rt, &format!("<{}...{}>", &B[..8], &B[24..])), "the row shows the short address");
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(messages::contacts_file()).unwrap()).unwrap();
    assert_eq!(saved[scenes::A][0]["destination_hash"], B, "kept under this identity's address");

    let mut rt = runtime(scenes::chat);
    assert!(click(&mut rt, "Contacts"));
    assert!(click(&mut rt, "Peer B actions"), "each row has a menu");
    assert_eq!(rt.state.last_action, Some(("MessagesClient", "open_menu")), "the button does not open the chat");
    assert!(click(&mut rt, "Remove from Contacts"));
    assert!(rt.state.msg.contacts.is_empty() && shows(&rt, "No Contacts"), "the row menu removes it");
    rt.state.msg.selected = Some(json!({"destination_hash": B, "display_name": "Peer B"}));
    rt.state.msg.contacts.push(json!({"destination_hash": B, "name": "Peer B"}));
    messages::config_changed(&mut rt.state);
    assert!(rt.state.msg.contacts.is_empty(), "the removal was saved");
    rt.state.gesture(&crate::controllers::MESSAGES, digitalrust_client_core::controller::Gesture::Choose { action: "toggle_contact", entity: None });

    let mut u = ui(scenes::chat);
    assert_eq!(u.msg.contacts.len(), 1, "a new start reads them back");
    u.msg.menu = Some(Menu::Peer);
    u.gesture(&crate::controllers::MESSAGES, digitalrust_client_core::controller::Gesture::Choose { action: "toggle_contact", entity: None });
    assert!(u.msg.contacts.is_empty(), "the same item removes it");
    let _ = std::fs::remove_file(messages::contacts_file());
}

#[test]
fn contacts_go_out_and_come_in_as_rem_peers_or_from_columba() {
    let list = messages::contact_list(&[json!({"destination_hash": B, "name": "Peer B"})]);
    assert_eq!((&list["version"], &list["peers"]), (&json!(1), &json!([{"destination": B, "label": "Peer B"}])));
    assert_eq!(messages::read_contacts(list.to_string().as_bytes()).unwrap(), [json!({"destination_hash": B, "name": "Peer B"})]);

    // Addresses in capitals are the same peer; invalid ones are left out; no label is fine.
    let c = "c".repeat(32);
    let rem = json!({"version": 1, "peers": [{"destination": B.to_uppercase()}, {"destination": B}, {"destination": "xyz"}, {"destination": c}]}).to_string();
    let found = messages::read_contacts(rem.as_bytes()).unwrap();
    assert_eq!(found, [json!({"destination_hash": B, "name": "Unknown Peer"}), json!({"destination_hash": c, "name": "Unknown Peer"})]);
    let columba = crate::columba::unlock(include_bytes!("testdata/contacts-v3.columba"), "correct horse").unwrap();
    assert_eq!(messages::read_contacts(&columba).unwrap()[0]["name"], "Alice");
    for bad in [&b"hello"[..], b"PK nonsense", br#"{"version":2,"peers":[]}"#, br#"{"version":1}"#] {
        assert!(messages::read_contacts(bad).is_err());
    }
}

#[test]
fn keyboard_opens_a_conversation_and_reaches_the_composer() {
    let mut rt = runtime(scenes::lists);
    for _ in 0..40 {
        press(&mut rt, Key::Tab);
        if focused(&rt) == "Peer B, new" {
            break;
        }
    }
    assert_eq!(focused(&rt), "Peer B, new");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.msg.selected.as_ref().map(|p| p["destination_hash"].clone()), Some(json!(B)));
    let reached = (0..60).any(|_| {
        press(&mut rt, Key::Tab);
        focused(&rt) == "Message"
    });
    assert!(reached, "the composer is reachable by Tab");
}

#[test]
fn out_of_reach_keeps_earlier_data_in_view() {
    let rt = runtime(|s| {
        scenes::chat(s);
        s.apply(Event::Link(false));
    });
    assert!(shows(&rt, "Mesh out of reach") && shows(&rt, "hello from A"));
}

// --- live: two disposable daemons (two-peers.sh) ---

fn pump(u: &mut Ui, what: &str, ok: impl Fn(&Ui) -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !ok(u) {
        assert!(std::time::Instant::now() < until, "timed out waiting for {what}");
        let e = u.link.as_ref().unwrap().events.recv_timeout(std::time::Duration::from_millis(200));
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
    let link = |addr: &str| Some(std::rc::Rc::new(crate::daemon::Link::start(addr)));
    let mut ua = Ui::new(link(&a), &a);
    let mut ub = Ui::new(link(&b), &b);
    pump(&mut ua, "A's config", |u| u.config.is_some() && u.chat.conversations.records().is_some());
    pump(&mut ub, "B's config", |u| u.config.is_some() && u.chat.conversations.records().is_some());
    // B has A open before anything is sent, so only the WebSocket event can bring the message in.
    messages::select(&mut ub, json!({"destination_hash": peer_a, "display_name": "Peer A"}));
    pump(&mut ub, "B's history", |u| u.waiting().iter().all(|(_, r)| !r.path.contains("/conversation/")));

    messages::select(&mut ua, json!({"destination_hash": peer_b, "display_name": "Peer B"}));
    let text = format!("native screens {}", crate::chat::now());
    ua.msg.draft = TextEdit::new(text.as_str());
    messages::send(&mut ua);
    pump(&mut ua, "the daemon to take it", |u| u.msg.draft.text.is_empty() && !u.msg.sending);
    pump(&mut ua, "Delivered on A", |u| u.msg.messages.iter().any(|m| m["content"] == text.as_str() && m["state"] == "delivered"));
    pump(&mut ub, "B to show it", |u| u.msg.messages.iter().any(|m| m["content"] == text.as_str() && m["is_incoming"] == true));
    assert_eq!(ub.msg.messages.iter().filter(|m| m["content"] == text.as_str()).count(), 1, "no duplicate");
}

#[test]
#[ignore = "needs a running daemon: YARA_TEST_DAEMON_A (reads only)"]
fn every_screen_loads_from_a_live_daemon() {
    let a = std::env::var("YARA_TEST_DAEMON_A").expect("YARA_TEST_DAEMON_A is not set");
    let mut u = Ui::new(Some(std::rc::Rc::new(crate::daemon::Link::start(&a))), &a);
    pump(&mut u, "config and lists", |u| u.config.is_some() && u.app_info.is_some() && u.chat.conversations.records().is_some() && u.chat.peers.records().is_some());
    u.go(Screen::Interfaces);
    pump(&mut u, "interfaces", |u| u.settings.interfaces.is_some() && u.settings.error.is_none());
    assert!(!u.settings.interfaces.as_ref().unwrap().is_empty(), "the disposable peer has its loopback interface");
    u.go(Screen::Propagation);
    pump(&mut u, "propagation nodes", |u| u.prop.nodes.is_some() || u.prop.nodes_error.is_some());
    assert!(u.prop.nodes_error.is_none(), "{:?}", u.prop.nodes_error);
    u.go(Screen::Network);
    pump(&mut u, "the network view", |u| u.waiting().is_empty() && !u.net.graph.nodes.is_empty());
    assert!(u.net.error.is_none(), "{:?}", u.net.error);
    assert!(u.net.graph.nodes.iter().any(|n| n.id.starts_with("if:")), "interfaces are shown");
    eprintln!("network: {} nodes, {} links, path table supported: {}", u.net.graph.nodes.len(), u.net.graph.edges.len(), !u.net.unsupported);
    for to in [Screen::About, Screen::ProfileIcon, Screen::InterfaceForm(None), Screen::Messages] {
        u.go(to);
        pump(&mut u, "the screen's reads", |u| u.waiting().is_empty());
    }
    assert!(u.modal.is_none(), "no screen raised an error dialog");
}

/// An identity pasted as text starts its own daemon; a full backup of that YARA, imported into an
/// empty one, starts with the same address, display name and message. Its one interface is on loopback.
#[test]
#[ignore = "needs a daemon to start: YARA_TEST_RETICULUMD, meshchat-import beside the test binary, and RUST_POC_STATE_DIR naming a new folder"]
fn an_imported_identity_and_a_restored_backup_start_with_their_data() {
    use crate::{backup, local, profiles};
    let daemon = std::path::PathBuf::from(std::env::var("YARA_TEST_RETICULUMD").expect("YARA_TEST_RETICULUMD is not set"));
    assert!(std::env::var_os("RUST_POC_STATE_DIR").is_some(), "never on the person's own profile");
    let (root, addr) = (profiles::root(), "127.0.0.1:19437");
    std::fs::create_dir(&root).expect("RUST_POC_STATE_DIR must not exist yet");
    let start = || {
        let config = profiles::dir(&root, &profiles::read(&root).unwrap().active).join("managed-config.toml");
        if !config.exists() {
            std::fs::write(config, "[[interfaces]]\ntype = \"TCPServerInterface\"\nenabled = true\nname = \"Loopback server\"\nhost = \"127.0.0.1\"\nport = 19438\n").unwrap();
        }
        local::start(&daemon, addr, 0).unwrap();
        let mut u = Ui::new(Some(std::rc::Rc::new(crate::daemon::Link::start(addr))), addr);
        pump(&mut u, "the daemon", |u| u.config.is_some());
        u
    };
    let key: Vec<u8> = (100u8..164).collect();
    let Ok(profiles::Exported::Key(k)) = profiles::parse(data_encoding::BASE32.encode(&key).as_bytes()) else { panic!("not read") };
    profiles::import(&root, &k, None, false).unwrap();
    let mut u = start();
    let address = u.cfg("lxmf_address_hash").as_str().unwrap().to_owned();
    assert_eq!(address, profiles::address(&profiles::dir(&root, &profiles::read(&root).unwrap().active).join("identity")).unwrap());
    u.fetch(Req::patch("/api/v1/config", json!({"config": {"display_name": "Field Team 9"}})), |u, r| u.set_config(r.json().unwrap()["config"].clone()));
    pump(&mut u, "the display name", |u| u.cfg("display_name") == "Field Team 9");
    messages::select(&mut u, json!({"destination_hash": B, "display_name": "Peer B"}));
    u.msg.draft = TextEdit::new("kept in the backup");
    messages::send(&mut u);
    let has = |u: &Ui| u.msg.messages.iter().any(|m| m["content"] == "kept in the backup" && m["id"].is_number());
    pump(&mut u, "the message to be stored", has);
    local::stop();

    let zip = root.with_extension("zip");
    backup::export(&root, &zip).unwrap();
    std::fs::rename(&root, root.with_extension("old")).unwrap();
    std::fs::create_dir(&root).unwrap();
    backup::unpack(&root, &zip).unwrap();
    backup::adopt(&root).unwrap();
    let mut u = start();
    assert_eq!((u.cfg("lxmf_address_hash"), u.cfg("display_name")), (&json!(address), &json!("Field Team 9")));
    messages::select(&mut u, json!({"destination_hash": B, "display_name": "Peer B"}));
    pump(&mut u, "the restored message", has);
    local::stop();
}

// --- Dionysus: views emit gestures to their controller, nothing else ---

#[test]
fn views_only_emit_gestures_to_their_controller() {
    // Every handler a view attaches is built by `controllers::{choose, on, submit, pick}`; the only
    // hand-written closures left are draft accessors (`|s: &mut Ui| &mut s.…`). No view opens a dialog.
    let files = ["src/main.rs", "src/shell.rs", "src/screens/messages.rs", "src/screens/message_menu.rs", "src/screens/settings.rs", "src/screens/interface_form.rs", "src/screens/propagation.rs", "src/screens/about.rs", "src/screens/profile.rs", "src/screens/network.rs", "src/screens/gotenna.rs", "src/screens/welcome.rs"];
    let mut bad = Vec::new();
    for f in files {
        let src = std::fs::read_to_string(f).unwrap();
        for (n, line) in src.lines().enumerate() {
            for pat in ["|s: &mut Ui|", "|_: &mut Ui|"] {
                if let Some(i) = line.find(pat) {
                    let rest = line[i + pat.len()..].trim_start();
                    if !(rest.starts_with("&mut s.") || rest.starts_with("match &mut s.")) {
                        bad.push(format!("{f}:{}: {}", n + 1, line.trim()));
                    }
                }
            }
            if line.contains("on_press_tx") {
                bad.push(format!("{f}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(bad.is_empty(), "handlers that bypass a controller:\n{}", bad.join("\n"));
}

#[test]
fn a_click_raises_the_governing_controllers_action() {
    let mut rt = runtime(scenes::chat);
    for (label, want) in [
        ("Settings", ("ShellClient", "go")),
        ("Messages · 1", ("ShellClient", "go")),
        ("Announces", ("MessagesClient", "set_tab")),
        ("Conversations", ("MessagesClient", "set_tab")),
        ("Peer B, new", ("MessagesClient", "open")),
        ("Conversation menu", ("MessagesClient", "open_menu")),
        ("Retry", ("MessagesClient", "retry_message")),
        ("Save route-card.txt", ("MessagesClient", "save_attachment")),
        ("Add Files", ("MessagesClient", "add_files")),
        ("Send", ("MessagesClient", "send_message")),
        ("Announce", ("ShellClient", "announce")),
        ("Sync messages", ("ShellClient", "sync")),
    ] {
        if rt.state.msg.menu.is_some() {
            // Close an open menu as a person does: a click outside it.
            rt.pointer_move(700.0, 400.0);
            rt.pointer_down(700.0, 400.0);
            rt.pointer_up(700.0, 400.0);
            rt.frame(1.0 / 60.0);
        }
        assert!(click(&mut rt, label), "{label} not on screen");
        assert_eq!(rt.state.last_action, Some(want), "{label}");
        if label == "Announce" {
            assert!(rt.state.waiting().iter().any(|(_, r)| r.method == "GET" && r.path.contains("announce")), "Announce asks the daemon to announce");
        }
    }
}

#[test]
fn controllers_refuse_before_anything_is_sent() {
    use crate::controllers::MESSAGES;
    use digitalrust_client_core::controller::Gesture;
    let mut u = ui(scenes::chat);
    let before = u.waiting().len();
    u.gesture(&MESSAGES, Gesture::Submit { action: "send_message", entity: Some(digitalrust_core::id::Id::from_text(B)), draft: [("content".to_owned(), digitalrust_core::concept::Value::text("  "))].into() });
    assert_eq!(alert_text(&u), "content cannot be empty.");
    u.modal = None;
    u.gesture(&MESSAGES, Gesture::Choose { action: "open", entity: None });
    assert!(alert_text(&u).starts_with("Nothing was sent"));
    assert_eq!(u.waiting().len(), before, "no request left the client");
}

#[test]
fn file_dialogs_are_asked_by_actions_not_views() {
    use crate::controllers::{FileAsk, MESSAGES};
    use digitalrust_client_core::controller::Gesture;
    let mut u = ui(scenes::chat);
    u.gesture(&MESSAGES, Gesture::Choose { action: "add_files", entity: None });
    assert!(matches!(u.file_ask, Some(FileAsk::Open { many: true, .. })));
    u.gesture(&MESSAGES, Gesture::Submit { action: "save_attachment", entity: Some(digitalrust_core::id::Id::from_text("h5")), draft: [("which".to_owned(), digitalrust_core::concept::Value::text("0"))].into() });
    assert!(matches!(&u.file_ask, Some(FileAsk::Save { file_name, .. }) if file_name == "route-card.txt"));
}

#[test]
fn announces_show_each_peer_once() {
    let rt = runtime(|s| {
        s.apply(Event::Link(true));
        let now = crate::chat::now();
        let dup = json!({"announces": [
            {"destination_hash": B, "display_name": "Peer B", "updated_at": (now - 10).to_string()},
            {"destination_hash": B, "display_name": "Peer B (old)", "updated_at": (now - 900).to_string()}
        ]}).to_string();
        if let Some(id) = s.chat.peers.waiting {
            s.apply(Event::Answer(id, Ok(outcome(crate::daemon::PEERS, 200, &dup))));
        }
        s.msg.tab = messages::Tab::Announces;
    });
    let peers: Vec<String> = names(&rt).into_iter().filter(|n| n.contains("Peer B")).collect();
    assert!(peers.iter().any(|n| n.ends_with("Peer B")) && !peers.iter().any(|n| n.contains("(old)")), "{peers:#?}");
}

#[test]
fn the_window_icon_follows_the_chosen_style() {
    use crate::rem::Style;
    let shown = |st: Style, dark: bool| crate::window_icon(st).shown(dark).map(<[u8]>::to_vec);
    assert_eq!(shown(Style::Night, false).as_deref(), Some(crate::ICON_NIGHT));
    assert_eq!(shown(Style::Outdoor, true).as_deref(), Some(crate::ICON_OUTDOOR));
    for bytes in [crate::ICON_NIGHT, crate::ICON_OUTDOOR] {
        let img = image::load_from_memory(bytes).expect("a PNG");
        assert_eq!((img.width(), img.height()), (256, 256));
    }
}

#[test]
fn window_buttons_ask_the_frame_loop_to_minimize_maximize_and_close() {
    use crate::shell::WindowOp;
    let mut u = ui(scenes::lists);
    for (op, want) in [("minimize", WindowOp::Minimize), ("maximize", WindowOp::Maximize), ("close", WindowOp::Close)] {
        crate::controllers::pick(&crate::controllers::SHELL, "window", "do", op)(&mut u);
        assert_eq!(u.window_op, Some(want), "{op}");
    }
}

// --- pasting ---

/// The scene in a window tall enough to show every field, with the app's hooks and "PASTED" on the clipboard.
fn pasting(scene: scenes::Scene) -> Runtime<Ui> {
    let size = (1280.0, 3000.0);
    let spec = rune::AppSpec { poll: Some(crate::poll), ..rune::AppSpec::new("YARA", size, || Ui::new(None, crate::DEFAULT_DAEMON), crate::view) };
    let mut rt = rune::App::new(spec).on_field_menu(crate::field_menu::ask).headless_runtime(size, Env { system_dark: true, scale: 1.0 });
    scene(&mut rt.state);
    let board = rune::clipboard::memory();
    board.set_text("PASTED");
    rt.use_clipboard(&board);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    rt
}

/// The text fields on screen that can be edited: label and middle.
fn fields(rt: &Runtime<Ui>) -> Vec<(String, f32, f32)> {
    let locked: Vec<String> = rt.accessibility_tree().nodes.iter().filter(|(_, n)| n.is_disabled()).filter_map(|(_, n)| n.label().map(str::to_owned)).collect();
    let boxes = rt.elements().into_iter().filter(|e| e.role == "textbox" && !e.inert);
    boxes.filter_map(|e| Some((e.label?, e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0))).filter(|(l, ..)| !locked.contains(l)).collect()
}

/// What the field `label` holds.
fn value(rt: &Runtime<Ui>, label: &str) -> String {
    rt.accessibility_tree().nodes.iter().find(|(_, n)| n.label() == Some(label) && format!("{:?}", n.role()).contains("TextInput")).and_then(|(_, n)| n.value().map(str::to_owned)).unwrap_or_default()
}

/// Pastes with `paste` into every field of every screen, each from a fresh start.
fn paste_everywhere(paste: impl Fn(&mut Runtime<Ui>, f32, f32)) {
    let mut seen = std::collections::BTreeSet::new();
    for (name, scene) in scenes::SCENES {
        // A menu over the page covers its fields; the same scene without it is tested too.
        if name.ends_with("-menu") {
            continue;
        }
        let first = pasting(*scene);
        for (label, ..) in fields(&first) {
            if !seen.insert((first.state.screen.title(), label.clone())) {
                continue;
            }
            let mut rt = pasting(*scene);
            let (_, x, y) = fields(&rt).into_iter().find(|f| f.0 == label).unwrap();
            paste(&mut rt, x, y);
            assert!(value(&rt, &label).contains("PASTED"), "{name}: {label} holds {:?}", value(&rt, &label));
        }
    }
    let labels: std::collections::BTreeSet<&str> = seen.iter().map(|(_, l)| l.as_str()).collect();
    for want in ["Message", "Search", "Enter LXMF Address", "Display name", "Name", "Target Host", "Target Port", "Frequency MHz", "Network Name", "Background colour hex", "Search icons", "Or enter a node address", "Or enter a hub address", "Public Shout"] {
        assert!(labels.contains(want), "{want} was not tested: {labels:?}");
    }
}

#[test]
fn every_text_field_takes_a_paste_from_the_keyboard() {
    paste_everywhere(|rt, x, y| {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        rt.key(KeyEvent { key: Key::Command('v'), mods: Mods { cmd: true, ..Mods::default() } });
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
    });
}

/// Windows and macOS open their own menu over a field; YARA draws one elsewhere.
#[test]
fn a_right_click_in_every_text_field_offers_paste() {
    if rune::popup_menu_supported() {
        return;
    }
    paste_everywhere(|rt, x, y| {
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        rt.frame(1.0 / 60.0);
        for item in ["Cut", "Copy", "Paste", "Select All"] {
            assert!(shows(rt, &format!("MenuItem {item}")), "{item} missing: {:#?}", names(rt));
        }
        assert!(click(rt, "Paste"));
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.field_menu.is_none(), "the menu closes");
    });
}
