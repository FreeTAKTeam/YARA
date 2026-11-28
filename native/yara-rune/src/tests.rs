use super::*;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn runtime(scene: fn(&mut Ui)) -> Runtime<Ui> {
    let mut ui = Ui::default();
    scene(&mut ui);
    let mut rt = Runtime::new(ui, view, (1000.0, 680.0), Env { system_dark: true, scale: 1.0 });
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

/// Names in the AccessKit tree: what a screen reader is given.
fn names(rt: &Runtime<Ui>) -> Vec<String> {
    let tree = rt.accessibility_tree();
    tree.nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(|l| format!("{:?} {l}", n.role()))).collect()
}

fn shows(rt: &Runtime<Ui>, text: &str) -> bool {
    names(rt).iter().any(|n| n.contains(text))
}

#[test]
fn tab_reaches_search_message_and_send_in_order() {
    let mut rt = runtime(|s| s.draft = TextEdit::new("hi"));
    let mut stops = Vec::new();
    for _ in 0..3 {
        press(&mut rt, Key::Tab);
        stops.push(focused(&rt));
    }
    assert!(stops[0].ends_with("Search conversations"), "{stops:#?}");
    assert!(stops[1].ends_with("Message"), "{stops:#?}");
    assert!(stops[2].ends_with("Send"), "{stops:#?}");
    press(&mut rt, Key::Tab);
    assert!(focused(&rt).ends_with("Search conversations"), "Tab wraps: {}", focused(&rt));
}

#[test]
fn keyboard_only_send_keeps_the_draft_and_says_nothing_was_sent() {
    let mut rt = runtime(|_| {});
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    for ch in "hello".chars() {
        press(&mut rt, Key::Text(ch.to_string()));
    }
    press(&mut rt, Key::Tab);
    assert!(focused(&rt).ends_with("Send"), "{}", focused(&rt));
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.draft.text.as_str(), "hello", "the draft is kept");
    assert!(shows(&rt, "Not sent: YARA's daemon is not connected"), "{:#?}", names(&rt));
}

#[test]
fn send_is_disabled_for_an_empty_draft() {
    let mut rt = runtime(|s| s.draft = TextEdit::new("   "));
    let tree = rt.accessibility_tree();
    let send = tree.nodes.iter().find(|(_, n)| n.label() == Some("Send")).map(|(_, n)| n.is_disabled());
    assert_eq!(send, Some(true), "Send is exposed as disabled");
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    assert!(!focused(&rt).ends_with("Send"), "a disabled Send takes no focus: {}", focused(&rt));
    assert!(rt.state.note.is_none());
}

#[test]
fn screen_reader_gets_named_regions_and_states() {
    let rt = runtime(|_| {});
    for want in ["YARA", "Daemon: not connected", "Conversations", "Search conversations", "No conversations to show", "Messages", "Message", "Send"] {
        assert!(shows(&rt, want), "{want} missing: {:#?}", names(&rt));
    }
}

#[test]
fn the_controller_raises_send_message_with_the_draft() {
    let draft = Fields::from([("content".to_owned(), Value::text("hi"))]);
    let a = ChatClient.raise(Gesture::Submit { action: "send_message", entity: None, draft: draft.clone() }).expect("raised");
    assert_eq!((a.controller, a.name, a.input), ("ChatClient", "send_message", draft));
}
