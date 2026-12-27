//! Named starting states for headless evidence (`--scene NAME`), fed recorded daemon answers by hand;
//! they never touch a daemon. Tests use the same states.

use crate::daemon::{CONVERSATIONS, Event, PEERS, Reply, outcome};
use crate::screens;
use crate::Ui;
use serde_json::json;

pub type Scene = fn(&mut Ui);

pub const A: &str = "39686bdd0514684e2505f3faa83cf4f7";
pub const B: &str = "cda6e1b32bb865ec4524ec4c278cee23";
pub const C: &str = "5f1c0e2b9a7d4c3e8f6a1b2c3d4e5f60";
pub const T: i64 = 1_795_905_000;

pub fn config() -> serde_json::Value {
    json!({"display_name": "Field Team 1", "identity_hash": "598529acf16baa9955e0849f16e0040e", "lxmf_address_hash": A,
        "last_announced_at": crate::chat::now() - 180, "lxmf_user_icon_name": "radio-tower", "lxmf_user_icon_foreground_colour": "#032748",
        "lxmf_user_icon_background_colour": "#64beff", "lxmf_preferred_propagation_node_destination_hash": null})
}

pub fn conversations() -> String {
    let now = crate::chat::now();
    json!({"conversations": [
        {"destination_hash": B, "display_name": "Peer B", "custom_display_name": null, "is_unread": true, "failed_messages_count": 0, "updated_at": (now - 120).to_string(),
         "lxmf_user_icon": {"icon_name": "account-hard-hat", "foreground_colour": "#ffffff", "background_colour": "#1597ee"}},
        {"destination_hash": C, "display_name": "Field Station 7", "custom_display_name": "Bridge post", "is_unread": false, "failed_messages_count": 1, "updated_at": (now - 7200).to_string(), "lxmf_user_icon": null}
    ]})
    .to_string()
}

pub fn peers() -> String {
    let now = crate::chat::now();
    json!({"announces": [
        {"destination_hash": B, "display_name": "Peer B", "custom_display_name": null, "updated_at": (now - 200).to_string(), "snr": 9.5, "lxmf_user_icon": null},
        {"destination_hash": "0123456789abcdef0123456789abcdef", "display_name": "Relay North", "custom_display_name": null, "updated_at": (now - 40).to_string(), "snr": null, "lxmf_user_icon": null}
    ]})
    .to_string()
}

pub fn history() -> serde_json::Value {
    let m = |id: i64, h: &str, c: &str, inc: bool, st: &str, t: i64| {
        let (src, dst) = if inc { (B, A) } else { (A, B) };
        json!({"id": id, "hash": h, "content": c, "is_incoming": inc, "state": st, "timestamp": t, "created_at": t.to_string(), "source_hash": src, "destination_hash": dst,
            "method": if inc { serde_json::Value::Null } else { json!("direct") }, "fields": {}, "delivery_attempts": 0, "progress": 100.0, "snr": if inc { json!(9.5) } else { json!(null) }})
    };
    let mut file = m(5, "h5", "Route card attached.", true, "delivered", T + 400);
    file["fields"] = json!({"file_attachments": [{"file_name": "route-card.txt", "file_bytes": "Um91dGUgQTogYnJpZGdlIC0+IHJpZGdl"}]});
    let mut failed = m(6, "h6", "Moving to grid 4 now", false, "failed", T + 500);
    failed["failure_reason"] = json!("No path to destination");
    json!({"lxmf_messages": [
        failed,
        m(4, "h4", "Sending the route card now.", false, "sending", T + 380),
        file,
        m(3, "h3", "Copy that. Holding at the bridge until 18:00.", true, "delivered", T + 300),
        m(2, "h2", "Can you confirm the river crossing is clear?", false, "delivered", T + 200),
        m(1, "h1", "hello from A", false, "delivered", T + 131),
    ]})
}

/// Connected, config and both lists answered.
pub fn lists(s: &mut Ui) {
    s.apply(Event::Link(true));
    s.answer("/api/v1/config", Reply::Ok(json!({"config": config()})));
    s.answer("/api/v1/app/info", Reply::Ok(json!({"app_info": {"backend": "rust-poc", "lxmf_version": "0.16.0"}})));
    if let Some(id) = s.chat.conversations.waiting {
        s.apply(Event::Answer(id, Ok(outcome(CONVERSATIONS, 200, &conversations()))));
    }
    if let Some(id) = s.chat.peers.waiting {
        s.apply(Event::Answer(id, Ok(outcome(PEERS, 200, &peers()))));
    }
}

/// Peer B open, with path, signal, stamp and six messages in every delivery state.
pub fn chat(s: &mut Ui) {
    lists(s);
    screens::messages::select(s, json!({"destination_hash": B, "display_name": "Peer B", "custom_display_name": null,
        "lxmf_user_icon": {"icon_name": "account-hard-hat", "foreground_colour": "#ffffff", "background_colour": "#1597ee"}}));
    s.answer(&format!("/api/v1/destination/{B}/path"), Reply::Ok(json!({"path": {"hops": 1, "next_hop": B, "next_hop_interface": "Loopback client"}})));
    s.answer(&format!("/api/v1/destination/{B}/signal"), Reply::Ok(json!({"signal_metrics": {"quality": 92, "rssi": -71, "snr": 9.5}})));
    s.answer(&format!("/api/v1/destination/{B}/lxmf-stamp"), Reply::Ok(json!({"lxmf_stamp_info": {"stamp_cost": 8, "outbound_ticket_expiry": null}})));
    s.answer("/api/v1/lxmf-messages/conversation/", Reply::Ok(history()));
    s.msg.draft = rune::TextEdit::new("On my way to the bridge");
}

pub const SCENES: &[(&str, Scene)] = &[
    ("messages", lists),
    ("chat", chat),
    ("announces", |s| {
        lists(s);
        s.msg.tab = screens::messages::Tab::Announces;
    }),
    ("identity", |s| {
        lists(s);
        s.go(crate::shell::Screen::Identity);
    }),
    ("contacts", |s| {
        lists(s);
        s.msg.tab = screens::messages::Tab::Contacts;
        s.msg.contacts = vec![json!({"destination_hash": B, "name": "Peer B"})];
    }),
    ("identities", |s| {
        lists(s);
        let row = |id: &str, address: &str, backup| screens::identities::Row { id: id.into(), address: address.into(), backup };
        s.ids.rows = vec![row("default", A, false), row("other", B, true)];
        (s.ids.next, s.ids.running, s.ids.open) = ("default".into(), "default".into(), true);
    }),
    ("welcome", |s| {
        use screens::welcome::{Found, Source, State};
        let f = |name: &str, source, brings, address: &str| Found { name: name.into(), source, brings, address: address.into() };
        let found = vec![
            f("MeshChat", Source::File("/home/user/.reticulum-meshchat/identity".into()), "Identity and messages", A),
            f("Nomad Network", Source::File("/home/user/.nomadnetwork/storage/identity".into()), "Identity only", B),
            f("Start new", Source::New, "A new identity", ""),
        ];
        s.welcome = Some(State { found, chosen: 0, error: None });
    }),
    ("gotenna", |s| {
        lists(s);
        s.go(crate::shell::Screen::GoTenna);
    }),
    ("peer-menu", |s| {
        chat(s);
        s.msg.menu = Some(screens::messages::Menu::Peer);
    }),
    ("send-menu", |s| {
        chat(s);
        s.msg.menu = Some(screens::messages::Menu::Method);
    }),
    ("message-actions", |s| {
        chat(s);
        s.msg.actions = Some("h3".into());
    }),
    ("message-menu", |s| {
        chat(s);
        s.msg.message_menu = Some(screens::message_menu::Open { hash: "h3".into(), at: (600.0, 276.0) });
    }),
    ("empty", |s| {
        s.apply(Event::Link(true));
        s.answer("/api/v1/config", Reply::Ok(json!({"config": config()})));
        if let Some(id) = s.chat.conversations.waiting {
            s.apply(Event::Answer(id, Ok(outcome(CONVERSATIONS, 200, r#"{"conversations":[]}"#))));
        }
        if let Some(id) = s.chat.peers.waiting {
            s.apply(Event::Answer(id, Ok(outcome(PEERS, 200, r#"{"announces":[]}"#))));
        }
    }),
    ("out-of-reach", |s| {
        chat(s);
        s.apply(Event::Link(false));
    }),
    ("compose", |s| {
        lists(s);
        screens::messages::compose(s, None);
    }),
    ("about", screens::about::scene_about),
    ("network", screens::network::scene_network),
    ("profile", screens::profile::scene_profile),
    ("profile-search", screens::profile::scene_profile_search),
    ("interfaces", screens::settings::scene_interfaces),
    ("transport", screens::settings::scene_transport),
    ("appearance", screens::settings::scene_appearance),
    ("import", screens::settings::scene_import),
    ("add-tcp", screens::interface_form::scene_add_tcp),
    ("add-rnode", screens::interface_form::scene_add_rnode),
    ("edit-interface", screens::interface_form::scene_edit),
    ("propagation", screens::propagation::scene_propagation),
    ("propagation-empty", screens::propagation::scene_propagation_empty),
    ("topics", screens::topics::scene_topics),
    ("topic-hub", screens::topics::scene_topic_hub),
    ("topic-chat", screens::topics::scene_topic_chat),
    ("topic-menu", |s| {
        screens::topics::scene_topic_chat(s);
        s.msg.menu = Some(screens::messages::Menu::Peer);
    }),
];
