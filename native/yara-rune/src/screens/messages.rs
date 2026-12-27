//! Messages: the sidebar (Conversations / Announces / Contacts tabs, search, My identity card) and the conversation
//! pane (header with path, signal and stamp facts, ⋮ menu, paged history with delivery states and
//! attachments, composer with files, image and delivery method), as `MessagesPage.vue` and its parts.
//! The daemon owns every message: WebSocket events trigger rereads, never local patches.

use crate::chat::{flag, int_of, now, text_of};
use crate::daemon::{Reply, Req};
use crate::rem::{self, Btn, icons, tone};
use crate::controllers::{self, MESSAGES, SHELL, choose, on, pick, submit};
use crate::screens::message_menu;
use crate::{Ui, mdi};
use digitalrust_client_core::controller::Action;
use digitalrust_core::id::Id;
use base64::Engine;
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::Record;
use rune::{Align, El, GrowthSpec, Icon, ScrollSpec, Side, TextEdit, col, icon, row, text};
use rune_kit::Kit;
use std::rc::Rc;
use serde_json::{Value as Json, json};

const PAGE: usize = 30;
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Tab {
    #[default]
    Conversations,
    Announces,
    Contacts,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Menu {
    Peer,
    Method,
    Image,
    Voice,
    /// A contact row's menu; the contact is `State::menu_contact`.
    Contact,
}

/// A recorded voice message: LXMF audio mode, encoded bytes, length in seconds.
pub type Voice = (u8, Vec<u8>, f64);

#[derive(Default)]
pub struct State {
    pub tab: Tab,
    pub search: TextEdit,
    /// The open peer: `{destination_hash, display_name, custom_display_name, lxmf_user_icon}`.
    pub selected: Option<Json>,
    /// Loaded history for the open peer, oldest first, exactly as the daemon answered.
    pub messages: Vec<Json>,
    pub has_more: bool,
    /// The page request in flight; replies to any other are stale.
    page_req: Option<u64>,
    pub path: Option<Json>,
    pub stamp: Option<Json>,
    pub signal: Option<Json>,
    pub draft: TextEdit,
    /// `None` sends automatically; else `direct`, `opportunistic` or `propagated`.
    pub method: Option<&'static str>,
    pub sending: bool,
    /// Attached image: (type without `image/`, bytes).
    pub image: Option<(String, Vec<u8>)>,
    pub files: Vec<(String, Vec<u8>)>,
    /// Attached voice message.
    pub audio: Option<Voice>,
    /// A finished recording being encoded on its own thread (long clips take a moment).
    pub encoding: Option<std::sync::mpsc::Receiver<Result<Voice, String>>>,
    /// The microphone, while a voice message is being recorded in `mode`.
    pub recording: Option<(u8, crate::voice::Recording)>,
    /// What is playing: a message hash, or `draft` for the attached recording.
    pub playing: Option<(String, crate::voice::Playback)>,
    /// The message whose action bar (Delete) is open.
    pub actions: Option<String>,
    pub menu: Option<Menu>,
    /// The message menu (Copy), while it is open.
    pub message_menu: Option<message_menu::Open>,
    pub name_edit: TextEdit,
    /// A full-size image being viewed.
    pub viewer: Option<(String, Vec<u8>)>,
    last_poll: f64,
    pub images: Option<rune::ImageCache>,
    /// Set by the history viewport when the person scrolls within 500 points of its top; the frame
    /// loop turns it into a `load_previous` gesture (a scroll handler cannot change state itself).
    pub near_top: std::rc::Rc<std::cell::Cell<bool>>,
    /// Saved contacts of the identity in use: `{destination_hash, name}`, as kept in `contacts_file()`.
    pub contacts: Vec<Json>,
    /// The contact whose row menu is open.
    pub menu_contact: String,
}

fn hash_of(j: &Json) -> &str {
    j["destination_hash"].as_str().unwrap_or("")
}

fn selected_hash(s: &Ui) -> Option<String> {
    s.msg.selected.as_ref().map(|p| hash_of(p).to_owned())
}

/// The RCH topic an open conversation shows, if it is one: its hub's history, filtered to the topic.
fn topic_of(p: &Json) -> Option<&str> {
    p["topic_id"].as_str()
}

fn selected_topic(s: &Ui) -> Option<String> {
    s.msg.selected.as_ref().and_then(topic_of).map(str::to_owned)
}

/// Whether message `m` belongs in the open conversation: a topic shows only its posts; a peer's own
/// chat hides topic posts and the hub's command replies (field 10/13 `mission-sync`).
fn belongs(m: &Json, topic: Option<&str>) -> bool {
    let f = &m["fields"];
    match topic {
        Some(t) => f["topic_id"].as_str() == Some(t),
        None => f["topic_id"].is_null() && f["command_result"].is_null() && f["event"].is_null(),
    }
}

/// A list record as the peer object the conversation pane works with.
fn peer_of(r: &Record) -> Json {
    let icon = if text_of(r, "icon").is_empty() {
        Json::Null
    } else {
        json!({"icon_name": text_of(r, "icon"), "foreground_colour": text_of(r, "icon_fg"), "background_colour": text_of(r, "icon_bg")})
    };
    let custom = Some(text_of(r, "custom_name")).filter(|c| !c.is_empty());
    json!({"destination_hash": r.id.as_str(), "display_name": text_of(r, "display_name"), "custom_display_name": custom, "lxmf_user_icon": icon})
}

fn peer_name(p: &Json) -> String {
    p["custom_display_name"].as_str().or(p["display_name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("Unknown Peer").to_owned()
}

// ---------- helpers copied from the web build ----------

pub fn ago(secs: i64) -> String {
    let s = (now() as i64 - secs).max(0);
    let (d, h, m) = (s / 86400, s / 3600 % 24, s / 60 % 60);
    match () {
        _ if d > 0 => if d == 1 { "1 day ago".into() } else { format!("{d} days ago") },
        _ if h > 0 => if h == 1 { "1 hour ago".into() } else { format!("{h} hours ago") },
        _ if m > 0 => if m == 1 { "1 min ago".into() } else { format!("{m} mins ago") },
        _ if s <= 1 => "a second ago".into(),
        _ => format!("{s} seconds ago"),
    }
}

/// A daemon timestamp: a number, or a string of Unix seconds.
fn secs(v: &Json) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}

pub fn bytes(n: usize) -> String {
    if n == 0 {
        return "0 Bytes".into();
    }
    let units = ["Bytes", "KB", "MB", "GB", "TB"];
    let i = ((n as f64).ln() / 1024f64.ln()).floor().min(4.0) as usize;
    format!("{} {}", (n as f64 / 1024f64.powi(i as i32)).round(), units[i])
}

/// Local date and time as `YYYY-MM-DD hh:mm AM`, in the computer's time zone (daylight saving included).
pub fn when(secs: i64) -> String {
    let secs = secs + crate::localtime::offset(secs);
    let days = secs.div_euclid(86400);
    let (y, m, d) = civil(days);
    let t = secs.rem_euclid(86400);
    let (h, min) = (t / 3600, t / 60 % 60);
    format!("{y:04}-{m:02}-{d:02} {:02}:{min:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" })
}

/// Days since 1970-01-01 to (year, month, day), Howard Hinnant's civil_from_days.
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn b64len(v: &Json) -> usize {
    v.as_str().and_then(|s| B64.decode(s).ok()).map_or(0, |b| b.len())
}

// ---------- actions ----------

pub fn enter(s: &mut Ui) {
    s.chat.gesture(Gesture::Choose { action: "list_conversations", entity: None });
}

pub fn config_changed(s: &mut Ui) {
    s.msg.name_edit = TextEdit::new(s.cfg("display_name").as_str().unwrap_or("Anonymous Peer"));
    let saved = std::fs::read_to_string(contacts_file()).ok().and_then(|t| serde_json::from_str::<Json>(&t).ok()).unwrap_or_default();
    s.msg.contacts = saved[own_address(s)].as_array().cloned().unwrap_or_default();
}

/// Saved contacts, for every identity on this machine, keyed by the identity's LXMF address. The
/// daemon keeps no contact list, so this is a local preference, as the style and glass choices are.
pub fn contacts_file() -> std::path::PathBuf {
    // Tests never touch the person's own contacts.
    if cfg!(test) {
        return std::env::temp_dir().join(format!("yara-contacts-{}.json", std::process::id()));
    }
    crate::profiles::root().join("yara-2-contacts.json")
}

fn own_address(s: &Ui) -> &str {
    s.cfg("lxmf_address_hash").as_str().unwrap_or("")
}

fn is_contact(s: &Ui, h: &str) -> bool {
    s.msg.contacts.iter().any(|c| hash_of(c) == h)
}

/// Adds the open peer to the contacts, or removes it, and saves the list.
fn toggle_contact(s: &mut Ui) {
    s.msg.menu = None;
    let Some(p) = s.msg.selected.clone() else { return };
    let h = hash_of(&p).to_owned();
    if is_contact(s, &h) {
        s.msg.contacts.retain(|c| hash_of(c) != h);
    } else {
        s.msg.contacts.push(json!({"destination_hash": h, "name": peer_name(&p)}));
    }
    save_contacts(s);
}

fn save_contacts(s: &mut Ui) {
    let file = contacts_file();
    let mut all = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Json>(&t).ok()).filter(Json::is_object).unwrap_or_else(|| json!({}));
    all[own_address(s)] = Json::Array(s.msg.contacts.clone());
    if let Err(e) = std::fs::write(&file, all.to_string()) {
        s.alert(format!("Could not save contacts: {e}"));
    }
}

/// The contacts in a file: REM's peer list (`PeerListV1`), as YARA exports them, or the ZIP of a
/// Columba backup. Only valid addresses, each once.
pub fn read_contacts(file: &[u8]) -> Result<Vec<Json>, String> {
    let found: Vec<(String, String)> = if file.starts_with(b"PK") {
        crate::columba::contacts(file)?
    } else {
        let j: Json = serde_json::from_slice(file).map_err(|_| "This is not a contacts file. Expected a REM or YARA contact list, or a Columba backup.".to_owned())?;
        let peers = j["peers"].as_array().filter(|_| j["version"] == 1).ok_or("This contact list has an unsupported format.")?;
        peers.iter().map(|p| (p["destination"].as_str().unwrap_or_default().trim().to_lowercase(), p["label"].as_str().unwrap_or_default().to_owned())).collect()
    };
    let mut seen = std::collections::HashSet::new();
    Ok(found
        .into_iter()
        .filter(|(h, _)| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()) && seen.insert(h.clone()))
        .map(|(h, name)| {
            let name: String = name.trim().chars().filter(|c| !c.is_control()).take(64).collect();
            json!({"destination_hash": h, "name": if name.is_empty() { "Unknown Peer" } else { &name }})
        })
        .collect())
}

/// Adds a file's contacts to this identity's; the ones already saved keep their names.
pub fn add_contacts(s: &mut Ui, file: &[u8]) {
    let found = match read_contacts(file) {
        Ok(f) if f.is_empty() => return s.alert("The file holds no contacts."),
        Ok(f) => f,
        Err(e) => return s.alert(e),
    };
    let total = found.len();
    let new: Vec<Json> = found.into_iter().filter(|c| !is_contact(s, hash_of(c))).collect();
    let added = new.len();
    s.msg.contacts.extend(new);
    s.alert(format!("Imported {}; {} already saved.", counted(added, "contact"), total - added));
    save_contacts(s);
}

fn import_contacts(s: &mut Ui) {
    if own_address(s).is_empty() {
        return s.alert("YARA is still starting. Try again in a moment.");
    }
    s.ask_open("Import contacts", &[("Contacts (REM, YARA, Columba)", &["json", "columba"]), ("All files", &["*"])], false, |s, picked| {
        let Some(p) = picked.into_iter().next() else { return };
        match std::fs::read(&p) {
            Ok(file) if crate::columba::is_locked(&file) => s.prompt_secret("Password of this Columba backup", move |s, password| match crate::columba::unlock(&file, &password) {
                Ok(zip) => add_contacts(s, &zip),
                Err(e) => s.alert(e),
            }),
            Ok(file) => add_contacts(s, &file),
            Err(e) => s.alert(format!("Cannot read {}: {e}", p.display())),
        }
    });
}

/// The contacts as REM's `PeerListV1` (`createPeerListV1` in its `utils/peers.ts`).
pub fn contact_list(contacts: &[Json]) -> Json {
    let peers: Vec<Json> = contacts.iter().map(|c| json!({"destination": hash_of(c), "label": c["name"]})).collect();
    json!({"version": 1, "generatedAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "capabilities": ["R3AKT", "EMergencyMessages"], "peers": peers})
}

fn export_contacts(s: &mut Ui) {
    s.ask_save("Export contacts", "yara-contacts.json", |s, p| {
        let list = format!("{:#}\n", contact_list(&s.msg.contacts));
        s.alert(match std::fs::write(&p, list) {
            Ok(()) => format!("Saved {} to {}", counted(s.msg.contacts.len(), "contact"), p.display()),
            Err(e) => format!("Could not export the contacts: {e}"),
        });
    });
}

/// Every 5 s, reread the lists (the web build polls too: announces have no reliable event).
pub fn tick(s: &mut Ui) {
    if s.msg.playing.as_ref().is_some_and(|(_, p)| p.done()) {
        s.msg.playing = None;
    }
    if let Some(rx) = &s.msg.encoding
        && let Ok(r) = rx.try_recv()
    {
        s.msg.encoding = None;
        match r {
            Ok(a) => s.msg.audio = Some(a),
            Err(e) => s.alert(e),
        }
    }
    if s.msg.recording.as_ref().is_some_and(|(_, r)| r.failed()) {
        s.msg.recording = None;
        s.alert("Recording stopped: the microphone stopped working.");
    }
    if s.now - s.msg.last_poll >= 5.0 {
        s.msg.last_poll = s.now;
        s.chat.gesture(Gesture::Choose { action: "list_conversations", entity: None });
    }
}

/// A message was created, changed state or was deleted: reread the open history from the daemon.
pub fn on_change(s: &mut Ui) {
    if let Some(h) = selected_hash(s) {
        reread(s, &h);
        mark_read(s, &h);
    }
}

pub fn on_ws(s: &mut Ui, kind: &str) {
    if kind == "announce"
        && let Some(h) = selected_hash(s)
    {
        peer_facts(s, &h);
    }
}

/// Opens a peer: route, history, path, stamp and signal facts.
pub fn select(s: &mut Ui, peer: Json) {
    let h = hash_of(&peer).to_owned();
    let same = selected_hash(s).as_deref() == Some(h.as_str()) && selected_topic(s).as_deref() == topic_of(&peer);
    s.msg.selected = Some(peer);
    if same {
        return;
    }
    s.msg.messages.clear();
    s.msg.has_more = true;
    s.msg.page_req = None;
    s.msg.actions = None;
    s.msg.playing = None;
    (s.msg.path, s.msg.stamp, s.msg.signal) = (None, None, None);
    peer_facts(s, &h);
    load_page(s);
}

fn peer_facts(s: &mut Ui, h: &str) {
    s.fetch(Req::get(format!("/api/v1/destination/{h}/path")), |s, r| s.msg.path = r.json().map(|j| j["path"].clone()).filter(|p| !p.is_null()));
    s.fetch(Req::get(format!("/api/v1/destination/{h}/lxmf-stamp-info")), |s, r| s.msg.stamp = r.json().map(|j| j["lxmf_stamp_info"].clone()));
    s.fetch(Req::get(format!("/api/v1/destination/{h}/signal-metrics")), |s, r| s.msg.signal = r.json().map(|j| j["signal_metrics"].clone()));
}

/// One older page (`after_id` = the oldest loaded id); one at a time, stale answers dropped.
pub fn load_page(s: &mut Ui) {
    let Some(h) = selected_hash(s) else { return };
    if s.msg.page_req.is_some() || !s.msg.has_more {
        return;
    }
    let after = s.msg.messages.first().and_then(|m| m["id"].as_i64()).map(|id| format!("&after_id={id}")).unwrap_or_default();
    let id = s.fetch(Req::get(format!("/api/v1/lxmf-messages/conversation/{h}?count={PAGE}&order=desc{after}")), move |s, r| {
        if selected_hash(s).as_deref() != Some(h.as_str()) {
            return;
        }
        s.msg.page_req = None;
        if let Some(list) = r.json().and_then(|j| j["lxmf_messages"].as_array()) {
            s.msg.has_more = list.len() >= PAGE;
            let mut older: Vec<Json> = list.iter().rev().filter(|m| !s.msg.messages.iter().any(|x| x["hash"] == m["hash"])).cloned().collect();
            older.append(&mut s.msg.messages);
            s.msg.messages = older;
        }
    });
    s.msg.page_req = Some(id);
}

/// Rereads the newest messages, as many as are loaded, replacing them with the daemon's answer.
fn reread(s: &mut Ui, h: &str) {
    let count = s.msg.messages.len().max(PAGE);
    let h2 = h.to_owned();
    s.fetch(Req::get(format!("/api/v1/lxmf-messages/conversation/{h}?count={count}&order=desc")), move |s, r| {
        if selected_hash(s).as_deref() != Some(h2.as_str()) {
            return;
        }
        if let Some(list) = r.json().and_then(|j| j["lxmf_messages"].as_array()) {
            s.msg.messages = list.iter().rev().cloned().collect();
        }
    });
}

pub fn mark_read(s: &mut Ui, h: &str) {
    s.fetch(Req::get(format!("/api/v1/lxmf/conversations/{h}/mark-as-read")), |s, _| {
        s.chat.gesture(Gesture::Choose { action: "list_conversations", entity: None });
    });
}

/// New message / Enter an LXMF address / a hash given: find the peer, else check the address.
pub fn compose(s: &mut Ui, hash: Option<String>) {
    match hash {
        Some(h) => compose_to(s, h),
        None => s.prompt("Enter LXMF Address", |s, h| {
            if !h.is_empty() {
                compose_to(s, h);
            }
        }),
    }
}

fn compose_to(s: &mut Ui, h: String) {
    let h = h.strip_prefix("lxmf@").map(str::to_owned).unwrap_or(h);
    let q = h.clone();
    s.fetch(Req::get(format!("/api/v1/announces?destination_hash={q}&limit=1")), move |s, r| {
        // The Rust daemon ignores `destination_hash` (and `limit`) and answers with every announce, so
        // take only the one for this address.
        let found = r.json().and_then(|j| j["announces"].as_array().and_then(|a| a.iter().find(|x| x["destination_hash"] == h.as_str())).cloned());
        let known = s.chat.conversations.records().into_iter().chain(s.chat.peers.records()).flatten().find(|p| p.id.as_str() == h).map(peer_of);
        match found.or(known) {
            Some(p) => select(s, p),
            None if h.len() != 32 => s.alert("Invalid Address"),
            None => select(s, json!({"display_name": "Unknown Peer", "destination_hash": h})),
        }
    });
}

pub fn close(s: &mut Ui) {
    s.msg.selected = None;
    s.msg.playing = None;
    s.msg.messages.clear();
    s.msg.menu = None;
}

pub fn custom_name(s: &mut Ui) {
    s.msg.menu = None;
    let Some(h) = selected_hash(s) else { return };
    s.prompt("Enter a custom display name", move |s, name| {
        let h = h.clone();
        s.fetch(Req::post(format!("/api/v1/destination/{h}/custom-display-name/update"), json!({"display_name": name})), move |s, r| {
            if !matches!(r, Reply::Ok(_)) {
                s.alert("Failed to update display name");
                return;
            }
            s.fetch(Req::get(format!("/api/v1/destination/{h}/custom-display-name")), |s, r| {
                if let (Some(j), Some(p)) = (r.json(), s.msg.selected.as_mut()) {
                    p["custom_display_name"] = j["custom_display_name"].clone();
                }
                s.chat.gesture(Gesture::Choose { action: "list_conversations", entity: None });
            });
        });
    });
}

pub fn delete_history(s: &mut Ui) {
    s.msg.menu = None;
    let Some(h) = selected_hash(s) else { return };
    s.confirm("Are you sure you want to delete all messages in this conversation? This can not be undone!", move |s| {
        let h = h.clone();
        s.fetch(Req::delete(format!("/api/v1/lxmf-messages/conversation/{h}")), |s, r| {
            if !matches!(r, Reply::Ok(_)) {
                s.alert("failed to delete conversation");
            }
            if let Some(p) = s.msg.selected.take() {
                select(s, p);
            }
            s.chat.gesture(Gesture::Choose { action: "list_conversations", entity: None });
        });
    });
}

fn reply_message(r: &Reply, fallback: &str) -> String {
    match r {
        Reply::Refused(m) => m.clone(),
        Reply::Unreachable => "No answer from the daemon: it may or may not have been done, and it is not sent again.".into(),
        _ => fallback.into(),
    }
}

/// Send: one request; the draft stays until the daemon takes it, and it is never resent on its own.
pub fn send(s: &mut Ui) {
    let Some(h) = selected_hash(s) else { return };
    if s.msg.sending || s.msg.draft.text.trim().is_empty() {
        return;
    }
    let total = s.msg.draft.text.len() + s.msg.files.iter().map(|f| f.1.len()).sum::<usize>() + s.msg.image.as_ref().map_or(0, |i| i.1.len()) + s.msg.audio.as_ref().map_or(0, |a| a.1.len());
    if total > 900_000 {
        s.confirm(
            format!("Your message exceeds 900KB (It's {}). It may be rejected by the recipient unless they have increased their delivery limit. Do you want to try sending anyway?", bytes(total)),
            move |s| post_send(s, &h),
        );
    } else {
        post_send(s, &h);
    }
}

fn post_send(s: &mut Ui, h: &str) {
    let mut fields = json!({});
    if !s.msg.files.is_empty() {
        fields["file_attachments"] = s.msg.files.iter().map(|(n, b)| json!({"file_name": n, "file_bytes": B64.encode(b)})).collect();
    }
    if let Some((t, b)) = &s.msg.image {
        fields["image"] = json!({"image_type": t, "image_bytes": B64.encode(b)});
    }
    if let Some((mode, b, _)) = &s.msg.audio {
        fields["audio"] = json!({"audio_mode": mode, "audio_bytes": B64.encode(b)});
    }
    if let Some(t) = selected_topic(s) {
        // The hub relays a message carrying its topic to everyone subscribed to it.
        fields["topic_id"] = json!(t);
    }
    let body = json!({"delivery_method": s.msg.method, "lxmf_message": {"destination_hash": h, "content": s.msg.draft.text.to_string(), "fields": fields}});
    s.msg.sending = true;
    s.fetch(Req::post("/api/v1/lxmf-messages/send", body), |s, r| {
        s.msg.sending = false;
        match r.json().map(|j| j["lxmf_message"].clone()) {
            Some(m) if m.is_object() => {
                if !s.msg.messages.iter().any(|x| x["hash"] == m["hash"]) {
                    s.msg.messages.push(m);
                }
                s.msg.draft = TextEdit::default();
                s.msg.image = None;
                s.msg.files.clear();
                s.msg.audio = None;
                if s.msg.playing.as_ref().is_some_and(|(h, _)| h == "draft") {
                    s.msg.playing = None;
                }
                s.chat.gesture(Gesture::Choose { action: "list_conversations", entity: None });
            }
            _ => s.alert(reply_message(&r, "failed to send message")),
        }
    });
}

fn cancel(s: &mut Ui, hash: String) {
    s.fetch(Req::post(format!("/api/v1/lxmf-messages/{hash}/cancel"), json!({})), move |s, r| match r.json().map(|j| j["lxmf_message"].clone()) {
        Some(m) if m.is_object() => {
            if let Some(x) = s.msg.messages.iter_mut().find(|x| x["hash"] == m["hash"]) {
                *x = m;
            }
        }
        _ => s.alert(reply_message(&r, "failed to cancel message")),
    });
}

fn retry(s: &mut Ui, m: Json) {
    let body = json!({"lxmf_message": {"destination_hash": m["destination_hash"], "content": m["content"], "fields": m["fields"]}, "delivery_method": m["method"]});
    s.fetch(Req::post("/api/v1/lxmf-messages/send", body), |s, r| match r.json().map(|j| j["lxmf_message"].clone()) {
        Some(m) if m.is_object() => {
            if !s.msg.messages.iter().any(|x| x["hash"] == m["hash"]) {
                s.msg.messages.push(m);
            }
        }
        _ => s.alert(reply_message(&r, "failed to send message")),
    });
}

fn delete_message(s: &mut Ui, hash: String) {
    s.confirm("Are you sure you want to delete this message? This can not be undone!", move |s| {
        let h = hash.clone();
        s.fetch(Req::delete(format!("/api/v1/lxmf-messages/{h}")), move |s, r| {
            if matches!(r, Reply::Ok(_)) {
                s.msg.messages.retain(|m| m["hash"].as_str() != Some(h.as_str()));
            }
        });
    });
}

pub fn announce(s: &mut Ui) {
    s.fetch(Req::get("/api/v1/announce"), |s, r| {
        if !matches!(r, Reply::Ok(_)) {
            s.alert("failed to announce");
        }
        s.load_config();
    });
}

/// Saves the display name (the web build sends WS `config.set`; the same change through PATCH).
fn save_name(s: &mut Ui) {
    let name = s.msg.name_edit.text.to_string();
    s.fetch(Req::patch("/api/v1/config", json!({"config": {"display_name": name}})), |s, r| match r {
        Reply::Ok(j) => s.set_config(j["config"].clone()),
        r => s.alert(reply_message(&r, "Failed to save config!")),
    });
}

fn add_files(s: &mut Ui) {
    s.ask_open("Add Files", &[], true, |s, paths| {
        for p in paths {
            match std::fs::read(&p) {
                Ok(b) => s.msg.files.push((p.file_name().map_or("file".into(), |n| n.to_string_lossy().into_owned()), b)),
                Err(e) => s.alert(format!("Could not read {}: {e}", p.display())),
            }
        }
    });
}

/// Starts recording a voice message from the default microphone, in LXMF audio `mode`.
fn record_voice(s: &mut Ui, mode: u8) {
    s.msg.playing = None;
    match crate::voice::record() {
        Ok(r) => s.msg.recording = Some((mode, r)),
        Err(e) => s.alert(e),
    }
}

/// Stops the microphone and attaches the recording, encoded for sending.
fn stop_recording(s: &mut Ui) {
    let Some((mode, r)) = s.msg.recording.take() else { return };
    let clip = r.finish();
    if clip.seconds() < 0.3 {
        return s.alert("The recording is too short to send.");
    }
    let (tx, rx) = std::sync::mpsc::channel();
    s.msg.encoding = Some(rx);
    std::thread::spawn(move || {
        let _ = tx.send(crate::voice::encode(mode, &clip).map(|b| (mode, b, clip.seconds())));
    });
}

/// Plays (or stops) the voice message of message `which`, or the attached recording (`draft`).
fn play_audio(s: &mut Ui, which: String) {
    if s.msg.playing.take().is_some_and(|(h, _)| h == which) {
        return;
    }
    let field = if which == "draft" {
        s.msg.audio.as_ref().map(|(m, b, _)| (*m, b.clone()))
    } else {
        s.msg.messages.iter().find(|m| m["hash"] == which.as_str()).and_then(|m| {
            let a = &m["fields"]["audio"];
            Some((a["audio_mode"].as_u64()? as u8, B64.decode(a["audio_bytes"].as_str()?).ok()?))
        })
    };
    let Some((mode, bytes)) = field else { return };
    match crate::voice::decode(mode, &bytes).and_then(|c| crate::voice::play(&c)) {
        Ok(p) => s.msg.playing = Some((which, p)),
        Err(e) => s.alert(e),
    }
}

fn clock(secs: f64) -> String {
    let t = secs.round() as u64;
    format!("{}:{:02}", t / 60, t % 60)
}

/// Add Image at a quality: Low/Medium/High fit 320/640/1280 px and re-encode; Original keeps the file.
fn add_image(s: &mut Ui, fit: Option<(u32, u8)>) {
    s.ask_open("Add Image", &[("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])], false, move |s, paths| {
        let Some(p) = paths.into_iter().next() else { return };
        let raw = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => return s.alert(format!("Could not read {}: {e}", p.display())),
        };
        let ext = p.extension().map_or("png".into(), |e| e.to_string_lossy().to_lowercase().replace("jpg", "jpeg"));
        s.msg.image = Some(match fit {
            None => (ext, raw),
            Some((side, quality)) => match shrink(&raw, side, quality) {
                Ok(b) => ("jpeg".into(), b),
                Err(e) => return s.alert(e),
            },
        });
    });
}

// shortcut: lossy re-encode as JPEG (the web build writes lossy WebP, which the `image` crate cannot encode); peers accept either.
fn shrink(raw: &[u8], side: u32, quality: u8) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(raw).map_err(|e| e.to_string())?;
    let img = if img.width() > side || img.height() > side { img.resize(side, side, image::imageops::FilterType::Triangle) } else { img };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&img.to_rgb8()).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Saves attachment `which` ("audio", or a file's index) of message `hash`, decoded from the daemon's answer.
fn save_attachment(s: &mut Ui, hash: &str, which: &str) {
    let Some(m) = s.msg.messages.iter().find(|m| m["hash"] == hash) else { return };
    let f = &m["fields"];
    let (name, data) = if which == "audio" {
        let name = if f["audio"]["audio_mode"].as_i64() == Some(0x10) { "audio.ogg" } else { "audio.bin" };
        (name.to_owned(), &f["audio"]["audio_bytes"])
    } else {
        let a = &f["file_attachments"][which.parse::<usize>().unwrap_or(usize::MAX)];
        (a["file_name"].as_str().unwrap_or("file").to_owned(), &a["file_bytes"])
    };
    let Some(data) = data.as_str().and_then(|x| B64.decode(x).ok()) else { return };
    s.ask_save("Save attachment", &name, move |s, p| {
        if let Err(e) = std::fs::write(&p, &data) {
            s.alert(format!("Could not save {}: {e}", p.display()));
        }
    });
}

fn draft(field: &str, value: &str) -> digitalrust_core::concept::Fields {
    digitalrust_core::concept::Fields::from([(field.to_owned(), digitalrust_core::concept::Value::text(value))])
}

/// A gesture on an entity that also carries one value (`open` a peer from a list, save attachment `which`).
fn pick_on(c: &'static controllers::Client, action: &'static str, entity: &str, field: &'static str, value: &str) -> impl Fn(&mut Ui) + Clone + 'static {
    let (e, v) = (entity.to_owned(), value.to_owned());
    submit(c, action, move |_| (Some(Id::from_text(e.as_str())), draft(field, &v)))
}

/// Send: the open peer and the draft, read when the person sends.
fn send_gesture() -> impl Fn(&mut Ui) + Clone + 'static {
    submit(&MESSAGES, "send_message", |s| (s.msg.selected.as_ref().map(|p| Id::from_text(hash_of(p))), draft("content", s.msg.draft.text.as_str())))
}

/// MessagesClient's actions (Dionysus 3.3): each one UI flow step or one request to the daemon.
pub fn dispatch(s: &mut Ui, a: Action) {
    let e = controllers::entity(&a);
    let t = |f: &str| controllers::text(&a, f).to_owned();
    if a.name != "open_menu" {
        s.msg.menu = None;
    }
    // Every action closes the message menu, its own Copy included.
    s.msg.message_menu = None;
    match a.name {
        "open" => {
            let rec = s.chat.conversations.records().into_iter().chain(s.chat.peers.records()).flatten().find(|r| r.id.as_str() == e).map(peer_of);
            let saved = s.msg.contacts.iter().find(|c| hash_of(c) == e).and_then(|c| c["name"].as_str()).unwrap_or("Unknown Peer");
            select(s, rec.unwrap_or_else(|| json!({"destination_hash": e, "display_name": saved})));
            if t("from") == "conversations" {
                mark_read(s, &e);
            }
        }
        "set_tab" => {
            s.msg.tab = match t("tab").as_str() {
                "announces" => Tab::Announces,
                "contacts" => Tab::Contacts,
                _ => Tab::Conversations,
            }
        }
        "toggle_contact" => toggle_contact(s),
        "import_contacts" => import_contacts(s),
        "export_contacts" => export_contacts(s),
        "remove_contact" => {
            s.msg.contacts.retain(|c| hash_of(c) != e);
            save_contacts(s);
        }
        "announce" => announce(s),
        "save_display_name" => {
            s.msg.name_edit = TextEdit::new(t("display_name"));
            save_name(s);
        }
        "compose" => compose(s, None),
        "explain" => s.alert(t("text")),
        "custom_name" => custom_name(s),
        "delete_history" => delete_history(s),
        "close" => close(s),
        "open_menu" => {
            s.msg.menu_contact = e;
            s.msg.menu = match t("menu").as_str() {
                "contact" => Some(Menu::Contact),
                "peer" => Some(Menu::Peer),
                "method" => Some(Menu::Method),
                "image" => Some(Menu::Image),
                "voice" => Some(Menu::Voice),
                _ => None,
            }
        }
        "set_method" => {
            s.msg.method = match t("method").as_str() {
                "direct" => Some("direct"),
                "opportunistic" => Some("opportunistic"),
                "propagated" => Some("propagated"),
                _ => None,
            }
        }
        "send_message" => {
            s.msg.draft = TextEdit::new(t("content"));
            send(s);
        }
        "cancel_message" => cancel(s, e),
        "retry_message" => {
            if let Some(m) = s.msg.messages.iter().find(|m| m["hash"] == e.as_str()).cloned() {
                retry(s, m);
            }
        }
        "delete_message" => delete_message(s, e),
        "open_message_menu" => s.msg.message_menu = Some(message_menu::Open { hash: e, at: controllers::point(&a) }),
        "copy_message" => message_menu::copy(s, &e),
        "toggle_actions" => s.msg.actions = if s.msg.actions.as_deref() == Some(e.as_str()) { None } else { Some(e) },
        "view_image" => {
            let img = s.msg.messages.iter().find(|m| m["hash"] == e.as_str()).and_then(|m| {
                let i = &m["fields"]["image"];
                Some((i["image_type"].as_str().unwrap_or("png").to_owned(), B64.decode(i["image_bytes"].as_str()?).ok()?))
            });
            s.msg.viewer = img;
        }
        "close_viewer" => s.msg.viewer = None,
        "save_attachment" => save_attachment(s, &e, &t("which")),
        "remove_image" => s.confirm("Are you sure you want to remove this image attachment?", |s| s.msg.image = None),
        "remove_file" => {
            if let Ok(i) = t("index").parse::<usize>()
                && i < s.msg.files.len()
            {
                s.msg.files.remove(i);
            }
        }
        "add_files" => add_files(s),
        "add_image" => add_image(
            s,
            match t("quality").as_str() {
                "low" => Some((320, 20)),
                "medium" => Some((640, 60)),
                "high" => Some((1280, 75)),
                _ => None,
            },
        ),
        "load_previous" => load_page(s),
        "record_voice" => record_voice(s, t("mode").parse().unwrap_or(crate::voice::CODEC2_1200)),
        "stop_recording" => stop_recording(s),
        "remove_audio" => s.confirm("Are you sure you want to remove this voice message?", |s| {
            s.msg.audio = None;
            s.msg.playing = None;
        }),
        "play_audio" => play_audio(s, e),
        _ => {}
    }
}

// ---------- views ----------

fn row_card(key: String, active: bool, label: String, f: impl Fn(&mut Ui) + 'static) -> El {
    rem::card(&key, active).w_full().role("button").label(label).focusable(true).press_on_return().on_press(f)
}

fn empty_state(i: &'static Icon, title: &str, detail: &str) -> El {
    col().w_full().py(32.0).gap(6.0).items_center().child(icon(i, 28.0).color(tone::muted())).child(rem::strong(title)).child(rem::muted(detail))
}

fn conversations(s: &Ui) -> El {
    let q = s.msg.search.text.trim().to_lowercase();
    let list = col().w_full().gap(8.0);
    let Some(rs) = s.chat.conversations.records() else {
        return list.child(rem::muted(match s.chat.conversations.ended {
            Some(Err(_)) => "The daemon is out of reach: no conversations received.",
            Some(Ok(_)) => "The daemon failed to list conversations.",
            None => "Loading conversations…",
        }));
    };
    if rs.is_empty() {
        return list.child(empty_state(&INBOX, "No Conversations", "Discover peers on the Announces tab"));
    }
    let shown: Vec<usize> = (0..rs.len()).filter(|&i| { let r = &rs[i]; q.is_empty() || [text_of(r, "display_name"), text_of(r, "custom_name"), r.id.as_str()].iter().any(|t| t.to_lowercase().contains(&q)) }).collect();
    if shown.is_empty() {
        return list.child(empty_state(&SEARCH, "No Search Results", "Your search didn't match any Conversations!"));
    }
    virtual_list("conversation-rows", shown.into(), |s| s.chat.conversations.records(), "c-", conversation_row)
}

/// A sidebar list built only where it shows (Rune's virtual rows): a busy mesh lists hundreds of
/// peers, and building all of them made every frame of the Messages screen slow.
fn virtual_list(key: &str, rows: Rc<[usize]>, records: fn(&Ui) -> Option<&[Record]>, prefix: &'static str, build: fn(&Ui, &Record) -> El) -> El {
    fn at<'a>(s: &'a Ui, records: fn(&Ui) -> Option<&[Record]>, rows: &[usize], i: usize) -> Option<&'a Record> {
        rows.get(i).and_then(|&n| records(s)?.get(n))
    }
    let keys = rows.clone();
    col().key(key).w_full().gap(8.0).growth(GrowthSpec::default()).virtual_rows(
        rows.len(),
        74.0,
        move |s: &Ui, i| at(s, records, &keys, i).map_or_else(|| format!("{prefix}{i}"), |r| format!("{prefix}{}", r.id.as_str())).into(),
        move |s: &Ui, i| at(s, records, &rows, i).map_or_else(col, |r| build(s, r)),
    )
}

fn conversation_row(s: &Ui, r: &Record) -> El {
    let peer = peer_of(r);
    let active = s.msg.selected.as_ref().is_some_and(|p| hash_of(p) == r.id.as_str() && topic_of(p).is_none());
    let (unread, failed) = (flag(r, "unread"), int_of(r, "failed"));
    let name = text_of(r, "name").to_owned();
    let badge = if unread { Some(rem::pill("New", None, tone::accent())) } else if failed > 0 { Some(text("FAILED").font(rem::ui(12.0, 700.0)).color(tone::alert())) } else { None };
    let a11y = format!("{name}{}{}", if unread { ", new" } else { "" }, if failed > 0 { ", failed" } else { "" });
    let h = r.id.as_str().to_owned();
    let mut line = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(mdi::from_json(&peer["lxmf_user_icon"]))
        .child(col().grow(1.0).shrink().gap(2.0).child(text(name).font(rem::ui(16.0, 700.0)).color(if unread || failed > 0 { tone::accent() } else { tone::strong() })).child(text(ago(int_of(r, "updated"))).font(rem::body(12.5)).color(tone::muted())));
    if let Some(b) = badge {
        line = line.child(b);
    }
    row_card(format!("c-{h}"), active, a11y, pick_on(&MESSAGES, "open", &h, "from", "conversations")).child(line)
}

/// The subscribed topics of the chosen hub, as conversation rows above the peers.
fn topic_rows(s: &Ui) -> El {
    let Some(hub) = crate::screens::topics::hub(s) else { return col() };
    let q = s.msg.search.text.trim().to_lowercase();
    let mut list = col().w_full().gap(8.0);
    for id in crate::screens::topics::subscribed(s) {
        let name = format!("# {}", crate::screens::topics::topic_name(s, &hub, &id));
        if !q.is_empty() && !name.to_lowercase().contains(&q) {
            continue;
        }
        let active = s.msg.selected.as_ref().is_some_and(|p| topic_of(p) == Some(id.as_str()));
        let line = row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(mdi::from_json(&crate::screens::topics::topic_icon()))
            .child(col().grow(1.0).shrink().gap(2.0).child(text(name.clone()).font(rem::ui(16.0, 700.0)).color(tone::strong())).child(text(format!("Topic on {}", crate::screens::topics::hub_name(s, &hub))).font(rem::body(12.5)).color(tone::muted()).truncate()));
        list = list.child(row_card(format!("tc-{id}"), active, name, on(&crate::controllers::TOPICS, "open_topic", id.clone())).child(line));
    }
    list
}

fn announces(s: &Ui) -> El {
    let q = s.msg.search.text.trim().to_lowercase();
    let list = col().w_full().gap(8.0);
    let Some(rs) = s.chat.peers.records() else {
        return list.child(rem::muted(if s.chat.peers.ended.is_some() { "The daemon did not list announces." } else { "Loading announces…" }));
    };
    if rs.is_empty() {
        return list.child(empty_state(&QUESTION, "No Peers Discovered", "Waiting for someone to announce!"));
    }
    let mut shown: Vec<usize> = (0..rs.len()).filter(|&i| { let r = &rs[i]; q.is_empty() || [text_of(r, "display_name"), text_of(r, "custom_name"), r.id.as_str()].iter().any(|t| t.to_lowercase().contains(&q)) }).collect();
    if shown.is_empty() {
        return list.child(empty_state(&SEARCH, "No Search Results", "Your search didn't match any Peers!"));
    }
    shown.sort_by_key(|&i| -int_of(&rs[i], "heard"));
    // The daemon can return several announces for one peer; show each peer once, by its newest (as the web build's peers map does).
    let mut seen = std::collections::HashSet::new();
    shown.retain(|&i| seen.insert(rs[i].id.as_str()));
    virtual_list("announce-rows", shown.into(), |s| s.chat.peers.records(), "a-", announce_row)
}

fn announce_row(s: &Ui, r: &Record) -> El {
    let active = s.msg.selected.as_ref().is_some_and(|p| hash_of(p) == r.id.as_str());
    let name = text_of(r, "name").to_owned();
    let mut sub = vec![ago(int_of(r, "heard"))];
    if !text_of(r, "snr").is_empty() {
        sub.push(format!("SNR {}", text_of(r, "snr")));
    }
    row_card(format!("a-{}", r.id.as_str()), active, name.clone(), pick_on(&MESSAGES, "open", r.id.as_str(), "from", "announces")).child(
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(mdi::from_json(&peer_of(r)["lxmf_user_icon"]))
            .child(col().grow(1.0).shrink().gap(2.0).child(text(name).font(rem::ui(16.0, 700.0)).color(tone::strong())).child(text(sub.join(" • ")).font(rem::body(12.5)).color(tone::muted()))),
    )
}

fn contacts(s: &Ui) -> El {
    let q = s.msg.search.text.trim().to_lowercase();
    let mut files = row().gap(8.0).child(rem::btn("Import contacts…", Btn::Plain, true, choose(&MESSAGES, "import_contacts", None)));
    if !s.msg.contacts.is_empty() {
        files = files.child(rem::btn("Export…", Btn::Plain, true, choose(&MESSAGES, "export_contacts", None)).label("Export contacts"));
    }
    let list = col().w_full().gap(8.0).child(files);
    if s.msg.contacts.is_empty() {
        return list.child(empty_state(&QUESTION, "No Contacts", "Open a chat and choose Add to Contacts in its menu"));
    }
    let shown: Vec<&Json> = s.msg.contacts.iter().filter(|c| q.is_empty() || [c["name"].as_str().unwrap_or(""), hash_of(c)].iter().any(|t| t.to_lowercase().contains(&q))).collect();
    if shown.is_empty() {
        return list.child(empty_state(&SEARCH, "No Search Results", "Your search didn't match any Contacts!"));
    }
    shown.into_iter().fold(list, |l, c| l.child(contact_row(s, c)))
}

fn contact_row(s: &Ui, c: &Json) -> El {
    let h = hash_of(c);
    let active = s.msg.selected.as_ref().is_some_and(|p| hash_of(p) == h);
    // The peer's newest announce or conversation names it and gives its icon; the saved name is the fallback.
    let rec = s.chat.peers.records().into_iter().chain(s.chat.conversations.records()).flatten().find(|r| r.id.as_str() == h);
    let name = rec.map(|r| text_of(r, "name").to_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| c["name"].as_str().unwrap_or("Unknown Peer").to_owned());
    let short = if h.len() == 32 { format!("<{}...{}>", &h[..8], &h[24..]) } else { format!("<{h}>") };
    row_card(format!("k-{h}"), active, name.clone(), pick_on(&MESSAGES, "open", h, "from", "contacts")).child(
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(mdi::from_json(&rec.map_or(Json::Null, |r| peer_of(r)["lxmf_user_icon"].clone())))
            .child(col().grow(1.0).shrink().gap(2.0).child(text(name.clone()).font(rem::ui(16.0, 700.0)).color(tone::strong())).child(text(short).font(rem::mono(12.5)).color(tone::muted())))
            .child(col().key(format!("contact-menu-{h}")).child(rem::icon_btn(&icons::MORE, &format!("{name} actions"), pick_on(&MESSAGES, "open_menu", h, "menu", "contact")))),
    )
}

fn identity(s: &Ui) -> El {
    let Some(c) = &s.config else { return col() };
    let addr = c["lxmf_address_hash"].as_str().unwrap_or("");
    let status = match c["last_announced_at"].as_i64() {
        Some(t) if t > 0 => format!("Last announced {}", ago(t)),
        _ => "Not announced yet".into(),
    };
    let avatar = row()
        .role("link")
        .label("Change profile icon")
        .focusable(true)
        .press_on_return()
        .on_press(pick(&SHELL, "go", "to", "profile"))
        .child(mdi::user_icon(c["lxmf_user_icon_name"].as_str(), c["lxmf_user_icon_foreground_colour"].as_str(), c["lxmf_user_icon_background_colour"].as_str()));
    rem::card("identity", false)
        .w_full()
        .gap(10.0)
        .child(rem::eyebrow("My identity"))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(avatar)
                .child(col().grow(1.0).shrink().gap(2.0).child(text(c["display_name"].as_str().unwrap_or("")).font(rem::ui(16.8, 700.0)).color(tone::strong())).child(text(format!("<{addr}>")).font(rem::mono(11.5)).color(tone::muted()).truncate().help(addr))),
        )
        .child(text(status).font(rem::body(13.0)).color(tone::muted()))
        .child(
            row()
                .role("link")
                .label("Edit identity")
                .focusable(true)
                .press_on_return()
                .on_press(pick(&SHELL, "go", "to", "identity"))
                .child(rem::label("▸ Edit identity")),
        )
}

/// Settings › Identity: the display name, the identity hash and LXMF address, the profile icon,
/// and Manage identities (what the sidebar card's "Edit identity" opened before).
pub fn identity_settings(s: &Ui, k: &Kit) -> El {
    let Some(c) = &s.config else { return rem::muted("Loading identity…") };
    let addr = c["lxmf_address_hash"].as_str().unwrap_or("");
    let avatar = row()
        .role("link")
        .label("Change profile icon")
        .focusable(true)
        .press_on_return()
        .on_press(pick(&SHELL, "go", "to", "profile"))
        .child(mdi::user_icon(c["lxmf_user_icon_name"].as_str(), c["lxmf_user_icon_foreground_colour"].as_str(), c["lxmf_user_icon_background_colour"].as_str()));
    col().w_full().max_w(760.0).self_center().gap(16.0)
        .child(
            rem::panel("identity-name").w_full().gap(12.0)
                .child(row().w_full().gap(12.0).center_y().child(avatar).child(col().grow(1.0).shrink().gap(2.0).child(text(c["display_name"].as_str().unwrap_or("")).font(rem::ui(18.0, 700.0)).color(tone::strong())).child(text(format!("<{addr}>")).font(rem::mono(12.0)).color(tone::muted()).truncate().help(addr))))
                .child(rem::label("Display name"))
                .child(row().w_full().gap(8.0).center_y().child(rem::input(k, &s.msg.name_edit, "Display name", "Anonymous Peer", |s: &mut Ui| &mut s.msg.name_edit).grow(1.0)).child(rem::btn("Save", Btn::Plain, !s.msg.name_edit.text.trim().is_empty(), submit(&MESSAGES, "save_display_name", |s| (None, draft("display_name", s.msg.name_edit.text.as_str()))))))
                .child(row().gap(8.0).child(rem::btn("Change profile icon", Btn::Plain, true, pick(&SHELL, "go", "to", "profile")))),
        )
        .child(auto_announce(s))
        .child(
            rem::panel("identity-keys").w_full().gap(8.0)
                .child(rem::label("Identity hash"))
                .child(text(c["identity_hash"].as_str().unwrap_or("")).font(rem::mono(12.0)).color(tone::mono()).wrap())
                .child(rem::label("LXMF address"))
                .child(text(addr).font(rem::mono(12.0)).color(tone::mono()).wrap()),
        )
        .child(
            rem::panel("identity-profiles").w_full().gap(10.0)
                .child(rem::label("Identities"))
                .child(rem::muted("Each profile keeps its own identity, messages and settings."))
                .child(row().child(rem::btn("Manage identities", Btn::Plain, true, choose(&crate::controllers::IDENTITIES, "open", None)))),
        )
}

/// Settings › Identity › Automatic announce: the bundled daemon announces this identity on a timer,
/// set when it starts, so a change applies after a restart.
fn auto_announce(s: &Ui) -> El {
    let h = s.announce_hours;
    let seg = |name: &str, to: u64| rem::tab("announce-every", name, h == to, pick(&SHELL, "announce_every", "hours", to.to_string()));
    let picker = rem::bar("announce-every").w_full().padding(4.0).gap(4.0).role("tablist").label("Automatic announce")
        .child(seg("Off", 0))
        .child(seg("1 h", 1))
        .child(seg("3 h", 3))
        .child(seg("6 h", 6))
        .child(seg("12 h", 12))
        .child(seg("24 h", 24));
    let note = match h {
        0 => "Off: YARA announces only when you press Announce.".to_string(),
        1 => "YARA announces this identity every hour while it runs.".to_string(),
        h => format!("YARA announces this identity every {h} hours while it runs."),
    };
    let p = rem::panel("auto-announce").w_full().gap(12.0).child(rem::label("Automatic announce")).child(picker).child(rem::muted(note));
    if !s.managed {
        p.child(rem::muted("This window uses a daemon it did not start, so that daemon's own setting applies."))
    } else if h != s.announce_started {
        p.child(rem::banner("Restart YARA to apply the new interval.").child(col().grow(1.0)).child(rem::btn("Restart Now", Btn::Plain, true, choose(&SHELL, "restart", None))))
    } else {
        p
    }
}

fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn sidebar(s: &Ui, k: &Kit) -> El {
    let n_conv = s.chat.conversations.records().map_or(0, <[_]>::len);
    let n_peers = s.chat.peers.records().map_or(0, <[_]>::len);
    let tab = s.msg.tab;
    let n_contacts = s.msg.contacts.len();
    let tabs = rem::card("tabs", false).w_full().padding(4.0).child(
        row()
            .w_full()
            .gap(4.0)
            .role("tablist")
            // The counts show on hover, so the three labels fit the sidebar whatever the mesh size.
            .child(rem::tab("sidebar", "Conversations", tab == Tab::Conversations, pick(&MESSAGES, "set_tab", "tab", "conversations")).help(counted(n_conv, "conversation")))
            .child(rem::tab("sidebar", "Announces", tab == Tab::Announces, pick(&MESSAGES, "set_tab", "tab", "announces")).help(counted(n_peers, "announce")))
            .child(rem::tab("sidebar", "Contacts", tab == Tab::Contacts, pick(&MESSAGES, "set_tab", "tab", "contacts")).help(counted(n_contacts, "contact"))),
    );
    let count = match tab {
        Tab::Conversations => n_conv,
        Tab::Announces => n_peers,
        Tab::Contacts => n_contacts,
    };
    let mut pane = rem::panel("sidebar").w(320.0).h_full().gap(12.0).child(tabs);
    if count > 0 {
        let ph = match tab {
            Tab::Conversations => format!("Search {count} Conversations..."),
            Tab::Announces => format!("Search {count} recent announces..."),
            Tab::Contacts => format!("Search {count} contacts..."),
        };
        pane = pane.child(rem::input(k, &s.msg.search, "Search", &ph, |s: &mut Ui| &mut s.msg.search));
    }
    let list = match tab {
        Tab::Conversations => col().w_full().gap(8.0).child(topic_rows(s)).child(conversations(s)),
        Tab::Announces => announces(s),
        Tab::Contacts => contacts(s),
    };
    pane.child(col().key("peer-list").w_full().grow(1.0).shrink().min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(list)).child(identity(s))
}

fn no_chat() -> El {
    col()
        .grow(1.0)
        .h_full()
        .gap(8.0)
        .items_center()
        .justify_center()
        .child(icon(&icons::MESSAGES, 24.0).color(tone::text()))
        .child(text("No active chat").font(rem::ui(18.0, 700.0)).color(tone::strong()).role("heading"))
        .child(rem::muted("Select a conversation or an announce to start chatting."))
        .child(rem::btn("Enter an LXMF address", Btn::Plain, true, choose(&MESSAGES, "compose", None)))
}

fn fact(label: String, msg: String) -> El {
    text(label.clone()).font(rem::body(13.0)).color(tone::muted()).role("button").label(label).focusable(true).press_on_return().on_press(pick(&MESSAGES, "explain", "text", msg))
}

fn stamp_time(cost: i64) -> &'static str {
    match cost {
        24.. => "several hours",
        20.. => "more than an hour",
        18.. => "~5 minutes",
        17.. => "a few minutes",
        16.. => "~1 minute",
        13.. => "~30 seconds",
        9.. => "~10 seconds",
        1.. => "a few seconds",
        _ => "0 seconds",
    }
}

fn topic_header(s: &Ui, p: &Json, topic: &str) -> El {
    let hub = hash_of(p);
    let facts = row().gap(8.0).center_y().child(text(format!("Topic on {}", crate::screens::topics::hub_name(s, hub))).font(rem::body(13.0)).color(tone::muted())).child(text("•").color(tone::muted())).child(text(format!("<{hub}>")).font(rem::mono(12.0)).color(tone::muted()));
    row()
        .key("chat-header")
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .center_y()
        .child(mdi::from_json(&p["lxmf_user_icon"]))
        .child(col().grow(1.0).shrink().gap(2.0).child(text(peer_name(p)).font(rem::ui(20.8, 700.0)).color(tone::strong()).role("heading").help(topic.to_owned())).child(facts))
        .child(col().key("peer-menu-btn").child(rem::icon_btn(&icons::MORE, "Conversation menu", pick(&MESSAGES, "open_menu", "menu", "peer"))))
        .child(rem::icon_btn(&icons::CLOSE, "Close conversation", choose(&MESSAGES, "close", None)))
}

fn header(s: &Ui, p: &Json) -> El {
    if let Some(t) = topic_of(p) {
        return topic_header(s, p, t);
    }
    let h = hash_of(p);
    let mut facts = row().gap(8.0).center_y().child(text(format!("<{h}>")).font(rem::mono(12.0)).color(tone::muted()));
    if let Some(path) = &s.msg.path {
        let hops = path["hops"].as_i64().unwrap_or(0);
        let via = path["next_hop_interface"].as_str().unwrap_or("an unknown interface");
        let label = if hops <= 1 { "Direct".into() } else { format!("{hops} hops away") };
        facts = facts.child(fact(label, format!("{hops} {} away via {via}", if hops == 1 { "hop" } else { "hops" })));
    }
    if let Some(sig) = s.msg.signal.as_ref().filter(|g| !g["snr"].is_null()) {
        let v = |k: &str| if sig[k].is_null() { "???".to_owned() } else { sig[k].to_string() };
        facts = facts.child(text("•").color(tone::muted())).child(fact(format!("SNR {}", sig["snr"]), format!("Signal Quality: {}%\nRSSI: {}dBm\nSNR: {}dB", v("quality"), v("rssi"), v("snr"))));
    }
    if let Some(cost) = s.msg.stamp.as_ref().and_then(|t| t["stamp_cost"].as_i64()).filter(|c| *c > 0) {
        let t = if s.msg.stamp.as_ref().is_some_and(|t| !t["outbound_ticket_expiry"].is_null()) { "instant (you hold a ticket)".to_owned() } else { stamp_time(cost).to_owned() };
        facts = facts.child(text("•").color(tone::muted())).child(fact(
            format!("Stamp Cost {cost}"),
            format!("This peer has enabled stamp security.\n\nYour device must have a ticket, or solve an automated proof of work task each time you send them a message.\n\nTime per message: {t}"),
        ));
    }
    let custom = !p["custom_display_name"].is_null();
    let name = row()
        .gap(6.0)
        .center_y()
        .role("button")
        .label(format!("{}, set a custom display name", peer_name(p)))
        .focusable(true)
        .press_on_return()
        .on_press(choose(&MESSAGES, "custom_name", None))
        .child(if custom { icon(&TAG, 16.0).color(tone::accent()) } else { col() })
        .child(text(peer_name(p)).font(rem::ui(20.8, 700.0)).color(tone::strong()).role("heading"));
    row()
        .key("chat-header")
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .center_y()
        .child(mdi::from_json(&p["lxmf_user_icon"]))
        .child(col().grow(1.0).shrink().gap(2.0).child(name).child(facts))
        .child(col().key("peer-menu-btn").child(rem::icon_btn(&icons::MORE, "Conversation menu", pick(&MESSAGES, "open_menu", "menu", "peer"))))
        .child(rem::icon_btn(&icons::CLOSE, "Close conversation", choose(&MESSAGES, "close", None)))
}

fn status_line(m: &Json) -> El {
    let state = m["state"].as_str().unwrap_or("");
    let imported = m["imported"].as_bool().unwrap_or(false);
    let attempts = m["delivery_attempts"].as_i64().unwrap_or(0);
    let method = m["method"].as_str().unwrap_or("");
    let color = match state {
        "failed" | "cancelled" => tone::alert(),
        "delivered" => tone::ok(),
        "outbound" | "sending" => tone::pending(),
        _ => tone::muted(),
    };
    let mut words = String::new();
    if imported {
        words.push_str("Imported history · ");
    }
    let mut cap = state.chars();
    words.push_str(&cap.next().map(|c| c.to_uppercase().collect::<String>() + cap.as_str()).unwrap_or_default());
    match state {
        "outbound" if attempts >= 1 => words.push_str(&format!(" (attempt {})", attempts + 1)),
        "sent" if method == "opportunistic" && attempts >= 1 => words.push_str(&format!(" (attempt {attempts})")),
        "sent" if method == "propagated" => words.push_str(" to propagation node"),
        "sending" => words.push_str(&format!(" {}%", m["progress"].as_f64().unwrap_or(0.0).round())),
        _ => {}
    }
    let mut info = format!("Created: {}\nMethod: {}", when(secs(&m["timestamp"])), m["method"].as_str().unwrap_or("unknown"));
    if let Some(f) = m["failure_reason"].as_str() {
        info.push_str(&format!("\nFailure: {f}"));
    }
    info.push_str(&attachment_lines(m));
    let mut line = row().gap(8.0).center_y().child(text(words.clone()).font(rem::body(12.5)).color(color).role("button").label(format!("Message state: {words}")).focusable(true).press_on_return().on_press(pick(&MESSAGES, "explain", "text", info)));
    let hash = m["hash"].as_str().unwrap_or("").to_owned();
    if !imported && matches!(state, "outbound" | "sending" | "sent") {
        line = line.child(rem::btn("Cancel", Btn::Plain, true, on(&MESSAGES, "cancel_message", hash.clone())));
    }
    if !imported && state == "failed" {
        line = line.child(rem::btn("Retry", Btn::Plain, true, on(&MESSAGES, "retry_message", hash)));
    }
    let i: &'static Icon = match state {
        "delivered" => &icons::CHECK,
        "cancelled" | "failed" => &icons::CLOSE,
        _ => &icons::MORE,
    };
    line.child(icon(i, 16.0).color(color))
}

fn attachment_lines(m: &Json) -> String {
    let f = &m["fields"];
    let mut out = String::new();
    if f["audio"].is_object() {
        out.push_str(&format!("\nAudio Attachment: {}", bytes(b64len(&f["audio"]["audio_bytes"]))));
    }
    if f["image"].is_object() {
        out.push_str(&format!("\nImage Attachment: {}", bytes(b64len(&f["image"]["image_bytes"]))));
    }
    if let Some(files) = f["file_attachments"].as_array() {
        out.push_str(&format!("\nFile Attachments: {}", bytes(files.iter().map(|x| b64len(&x["file_bytes"])).sum())));
    }
    out
}

fn image_el(s: &Ui, bytes_: &[u8], w: f32, h: f32) -> El {
    match &s.msg.images {
        Some(cache) => col().size(w, h).radius(10.0).pixels(cache.load(bytes_.to_vec()).pixels()),
        None => col().size(w, h).radius(10.0).fill(rem::raised()).child(rem::muted(format!("Image, {}", bytes(bytes_.len())))),
    }
}

fn bubble(s: &Ui, m: &Json) -> El {
    let outbound = !m["is_incoming"].as_bool().unwrap_or(false);
    let state = m["state"].as_str().unwrap_or("");
    let hash = m["hash"].as_str().unwrap_or("").to_owned();
    let f = &m["fields"];
    let mut b = rem::card(&format!("m-{hash}"), outbound).max_w(576.0).gap(8.0).padding(12.0);
    if matches!(state, "cancelled" | "failed") {
        b = b.border(1.0, tone::alert());
    }
    if !outbound && let Some(sender) = f["sender_id"].as_str() {
        b = b.child(text(sender_name(s, sender)).font(rem::ui(13.5, 700.0)).color(tone::accent()).help(sender.to_owned()));
    }
    if let Some(c) = message_menu::words(m) {
        b = b.child(text(c).font(rem::body(14.5)).color(tone::text()).wrap());
    }
    let t = &f["telemetry"];
    if t.is_object() {
        let mut lines = vec!["Telemetry received".to_owned()];
        if let Some(u) = t["utc"].as_i64() {
            lines.push(format!("Time: {}", when(u)));
        }
        if t["battery"].is_object() {
            lines.push(format!("Battery: {}% ({})", t["battery"]["charge_percent"], if t["battery"]["charging"].as_bool().unwrap_or(false) { "charging" } else { "not charging" }));
        }
        if t["sensor_ids"].as_array().is_some_and(|a| a.iter().any(|x| x == 2)) {
            let p = &t["position"];
            lines.push(if p.is_object() { format!("Position: {}, {} (accuracy {} m)", p["latitude"], p["longitude"], p["accuracy"]) } else { "Position unavailable (no coordinates sent)".into() });
        }
        b = b.child(text(lines.join("\n")).font(rem::body(12.5)).color(tone::muted()).wrap());
    }
    if let Some(img) = f["image"]["image_bytes"].as_str().and_then(|x| B64.decode(x).ok()) {
        b = b.child(image_el(s, &img, 320.0, 220.0).role("button").label("Open image").focusable(true).press_on_return().on_press(on(&MESSAGES, "view_image", hash.clone())));
    }
    if f["audio"].is_object() {
        let mode = f["audio"]["audio_mode"].as_i64().unwrap_or(0);
        let data = f["audio"]["audio_bytes"].as_str().and_then(|x| B64.decode(x).ok()).unwrap_or_default();
        let mut r = row().gap(8.0).center_y();
        if crate::voice::can_play(mode as u8) {
            r = r.child(play_btn(s, &hash, "Voice message"));
        } else {
            r = r.child(rem::muted(format!("Unsupported Audio (mode {mode})")));
        }
        b = b.child(r.child(file_row(format!("Audio, {}", bytes(data.len())), &hash, "audio")));
    }
    for (i, a) in f["file_attachments"].as_array().into_iter().flatten().enumerate() {
        b = b.child(file_row(a["file_name"].as_str().unwrap_or("file").to_owned(), &hash, &i.to_string()));
    }
    let open = s.msg.actions.as_deref() == Some(hash.as_str());
    b = b.role("group").on_press(on(&MESSAGES, "toggle_actions", hash.clone()));
    if open {
        b = b.child(rem::divider()).child(rem::btn("Delete", Btn::Danger, true, on(&MESSAGES, "delete_message", hash.clone())));
    }
    let under = if outbound {
        status_line(m)
    } else {
        let mut info = format!("Sent: {}\nReceived: {}\nMethod: {}", when(secs(&m["timestamp"])), when(secs(&m["created_at"])), m["method"].as_str().unwrap_or("unknown"));
        info.push_str(&attachment_lines(m));
        for (k, label, unit) in [("quality", "Signal Quality", "%"), ("rssi", "RSSI", "dBm"), ("snr", "SNR", "dB")] {
            if !m[k].is_null() {
                info.push_str(&format!("\n{label}: {}{unit}", m[k]));
            }
        }
        let when_ = ago(secs(&m["created_at"]));
        text(when_.clone()).font(rem::body(12.5)).color(tone::muted()).role("button").label(format!("Received {when_}")).focusable(true).press_on_return().on_press(pick(&MESSAGES, "explain", "text", info))
    };
    let column = message_menu::opens_on(col().gap(4.0).child(b).child(under), m);
    let line = row().w_full().pt(12.0);
    if outbound { line.justify_end().pl(64.0).child(column.items_end()) } else { line.pr(64.0).child(column) }
}

/// Who posted a topic message the hub relayed: the peer's name if YARA has heard of them.
fn sender_name(s: &Ui, h: &str) -> String {
    let known = s.chat.conversations.records().into_iter().chain(s.chat.peers.records()).flatten().find(|r| r.id.as_str() == h).map(|r| text_of(r, "name").to_owned());
    let saved = s.msg.contacts.iter().find(|c| hash_of(c) == h).and_then(|c| c["name"].as_str()).map(str::to_owned);
    known.or(saved).filter(|n| !n.is_empty() && n != h).unwrap_or_else(|| if h.len() == 32 { format!("<{}…{}>", &h[..8], &h[24..]) } else { h.to_owned() })
}

/// Play / Stop for the voice message `which` (a message hash, or `draft`).
fn play_btn(s: &Ui, which: &str, what: &str) -> El {
    let on_now = s.msg.playing.as_ref().is_some_and(|(h, _)| h == which);
    let (i, label) = if on_now { ("stop", format!("Stop {what}")) } else { ("play", format!("Play {what}")) };
    rem::icon_btn(mdi::get(i), &label, on(&MESSAGES, "play_audio", which.to_owned()))
}

fn file_row(label: String, hash: &str, which: &str) -> El {
    row()
        .gap(8.0)
        .center_y()
        .role("button")
        .label(format!("Save {label}"))
        .focusable(true)
        .press_on_return()
        .on_press(pick_on(&MESSAGES, "save_attachment", hash, "which", which))
        .child(icon(&CLIP, 16.0).color(tone::accent()))
        .child(text(label).font(rem::body(13.5)).color(tone::accent()))
}

fn composer(s: &Ui, k: &Kit) -> El {
    let mut c = col().key("composer").w_full().padding(14.0).gap(8.0);
    if let Some((_, img)) = &s.msg.image {
        let size = bytes(img.len());
        c = c.child(
            row().gap(8.0).center_y().child(image_el(s, img, 128.0, 128.0)).child(col().gap(6.0).child(rem::muted(size)).child(rem::btn("Remove image", Btn::Plain, true, choose(&MESSAGES, "remove_image", None)))),
        );
    }
    if let Some((mode, b, secs)) = &s.msg.audio {
        let kind = match *mode {
            crate::voice::OPUS_OGG => "Opus",
            crate::voice::CODEC2_3200 => "Codec2 3200",
            _ => "Codec2 1200",
        };
        c = c.child(
            row()
                .gap(8.0)
                .center_y()
                .child(play_btn(s, "draft", "recording"))
                .child(text(format!("Voice message {} · {kind}", clock(*secs))).font(rem::body(13.5)))
                .child(rem::muted(bytes(b.len())))
                .child(rem::icon_btn(&icons::CLOSE, "Remove voice message", choose(&MESSAGES, "remove_audio", None))),
        );
    }
    if !s.msg.files.is_empty() {
        let mut chips = row().gap(8.0).wrap();
        for (i, (name, b)) in s.msg.files.iter().enumerate() {
            chips = chips.child(
                rem::card(&format!("file-{i}"), false)
                    .padding(6.0)
                    .child(row().gap(8.0).center_y().child(text(name.clone()).font(rem::body(13.0))).child(rem::muted(bytes(b.len()))).child(rem::icon_btn(&icons::CLOSE, &format!("Remove {name}"), pick(&MESSAGES, "remove_file", "index", i.to_string())))),
            );
        }
        c = c.child(chips);
    }
    // Enter sends; Shift+Enter adds a line, as in the web build.
    let input = rune_kit::TextArea::new(&s.msg.draft)
        .label("Message")
        .placeholder("Send a message...")
        .width(None)
        .rows(3)
        .read_only(s.msg.sending)
        .on_edit(|s: &mut Ui| &mut s.msg.draft)
        .on_key(|s: &mut Ui, e: &rune::KeyEvent, _| {
            if e.key == rune::Key::Enter && !e.mods.shift {
                if !s.msg.draft.text.trim().is_empty() {
                    send_gesture()(s);
                }
                return true;
            }
            false
        })
        .build(k);
    let can = !s.msg.sending && !s.msg.draft.text.trim().is_empty();
    let label = if s.msg.sending {
        "Sending...".to_owned()
    } else {
        format!(
            "Send{}",
            match s.msg.method {
                Some("direct") => " (Direct Link)",
                Some("opportunistic") => " (Opportunistic)",
                Some("propagated") => " (Propagated)",
                _ => "",
            }
        )
    };
    let buttons = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(rem::btn("Add Files", Btn::Plain, true, choose(&MESSAGES, "add_files", None)))
        .child(col().key("image-btn").child(rem::btn("Add Image", Btn::Plain, true, pick(&MESSAGES, "open_menu", "menu", "image"))))
        .child(col().key("voice-btn").child(match &s.msg.recording {
            Some((_, r)) => rem::btn(&format!("Stop recording {}", clock(r.seconds())), Btn::Danger, true, choose(&MESSAGES, "stop_recording", None)),
            None if s.msg.encoding.is_some() => rem::btn("Encoding…", Btn::Plain, false, choose(&MESSAGES, "stop_recording", None)),
            None => rem::btn("Add Voice", Btn::Plain, !s.msg.sending, pick(&MESSAGES, "open_menu", "menu", "voice")),
        }))
        .child(col().grow(1.0))
        .child(
            row()
                .key("send-btn")
                .gap(2.0)
                .child(rem::btn(&label, Btn::Cta, can, send_gesture()))
                .child(rem::icon_btn(&CHEVRON, "Delivery method", pick(&MESSAGES, "open_menu", "menu", "method")).size(44.0, 44.0)),
        );
    c.child(input).child(buttons)
}

fn pane(s: &Ui, k: &Kit) -> El {
    let Some(p) = &s.msg.selected else { return rem::panel("chat").grow(1.0).h_full().child(no_chat()) };
    let mut list = col().w_full().px(12.0).pb(12.0);
    if s.msg.has_more && s.msg.page_req.is_none() && !s.msg.messages.is_empty() {
        list = list.child(row().w_full().justify_center().pt(8.0).child(rem::btn("Load Previous", Btn::Plain, true, choose(&MESSAGES, "load_previous", None))));
    }
    if s.msg.page_req.is_some() && s.msg.messages.is_empty() {
        list = list.child(rem::muted("Loading messages…"));
    }
    let h = hash_of(p);
    // Built only where it shows (Rune's virtual rows), as the sidebar lists: a long history stays cheap.
    let topic = topic_of(p);
    let rows: Rc<[usize]> = (0..s.msg.messages.len()).filter(|&i| (s.msg.messages[i]["source_hash"] == h || s.msg.messages[i]["destination_hash"] == h) && belongs(&s.msg.messages[i], topic)).collect();
    let keys = rows.clone();
    list = list.child(col().key("message-rows").w_full().growth(GrowthSpec::default()).virtual_rows(
        rows.len(),
        88.0,
        move |s: &Ui, i| format!("msg-{}", keys.get(i).and_then(|&n| s.msg.messages.get(n)).and_then(|m| m["hash"].as_str()).unwrap_or("")).into(),
        move |s: &Ui, i| rows.get(i).and_then(|&n| s.msg.messages.get(n)).map_or_else(col, |m| bubble(s, m)),
    ));
    rem::chat_frame("chat")
        .key(format!("chat-{h}"))
        .transition(rune::Transition::offset(18.0, 0.0).combined(rune::Transition::opacity()))
        .transition_motion(rune::Curve::tween(0.24, rune::Easing::EASE_OUT), rune::Anim::INSTANT)
        .grow(1.0)
        .h_full()
        .child(header(s, p))
        .child(rem::divider())
        .child({
            // Older pages load as the person scrolls up (as the web build does), keeping the view on the same messages.
            let near = s.msg.near_top.clone();
            col().key("messages").w_full().grow(1.0).shrink().min_h(0.0).scroll(ScrollSpec { stick_bottom: true }).scroll_anchor().on_scroll_offset(move |at: rune::ScrollPos| {
                if matches!(at.source, rune::ScrollSource::Direct | rune::ScrollSource::Momentum) && at.offset[1] <= 500.0 {
                    near.set(true);
                }
            })
            .child(list)
        })
        .child(rem::divider())
        .child(composer(s, k))
}

pub fn view(s: &Ui, k: &Kit) -> El {
    row().w_full().h_full().gap(12.0).child(sidebar(s, k)).child(pane(s, k))
}

fn menu_item(label: &str, danger: bool, f: impl Fn(&mut Ui) + 'static) -> El {
    row()
        .w_full()
        .px(12.0)
        .py(10.0)
        .radius(8.0)
        .role("menuitem")
        .label(label)
        .focusable(true)
        .press_on_return()
        .hover_fill(rem::hover())
        .on_press(f)
        .child(text(label).font(rem::body(14.0)).color(if danger { tone::alert() } else { tone::text() }))
}

/// Dropdowns and the image viewer, drawn above everything; a click outside closes a dropdown.
pub fn overlays(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    if let Some(m) = s.msg.menu {
        layer.push(col().key("menu-backdrop").absolute(0.0, 0.0).w_full().h_full().on_press(pick(&MESSAGES, "open_menu", "menu", "none")));
        let contact_anchor = format!("contact-menu-{}", s.msg.menu_contact);
        let (anchor, side, items): (&str, Side, Vec<El>) = match m {
            Menu::Contact => (&contact_anchor, Side::Bottom, vec![menu_item("Remove from Contacts", true, on(&MESSAGES, "remove_contact", s.msg.menu_contact.clone()))]),
            Menu::Peer if selected_topic(s).is_some() => {
                let id = selected_topic(s).unwrap_or_default();
                let t = &crate::controllers::TOPICS;
                ("peer-menu-btn", Side::Bottom, vec![menu_item("Show in Topics", false, choose(t, "show_topic", None)), rem::divider(), menu_item("Leave topic", true, on(t, "leave_topic", id))])
            }
            Menu::Peer => {
                let saved = selected_hash(s).is_some_and(|h| is_contact(s, &h));
                let contact = menu_item(if saved { "Remove from Contacts" } else { "Add to Contacts" }, false, choose(&MESSAGES, "toggle_contact", None));
                ("peer-menu-btn", Side::Bottom, vec![contact, menu_item("Set Custom Display Name", false, choose(&MESSAGES, "custom_name", None)), rem::divider(), menu_item("Delete Message History", true, choose(&MESSAGES, "delete_history", None))])
            }
            Menu::Method => (
                "send-btn",
                Side::Top,
                vec![
                    menu_item("Send Automatically", false, pick(&MESSAGES, "set_method", "method", "auto")),
                    rem::divider(),
                    menu_item("Send over Direct Link", false, pick(&MESSAGES, "set_method", "method", "direct")),
                    menu_item("Send Opportunistically", false, pick(&MESSAGES, "set_method", "method", "opportunistic")),
                    menu_item("Send to Propagation Node", false, pick(&MESSAGES, "set_method", "method", "propagated")),
                ],
            ),
            Menu::Voice => (
                "voice-btn",
                Side::Top,
                vec![
                    menu_item("Low Quality - Codec2 (1200)", false, pick(&MESSAGES, "record_voice", "mode", crate::voice::CODEC2_1200.to_string())),
                    menu_item("Medium Quality - Codec2 (3200)", false, pick(&MESSAGES, "record_voice", "mode", crate::voice::CODEC2_3200.to_string())),
                    menu_item("High Quality - OPUS", false, pick(&MESSAGES, "record_voice", "mode", crate::voice::OPUS_OGG.to_string())),
                ],
            ),
            Menu::Image => (
                "image-btn",
                Side::Top,
                vec![
                    menu_item_tx("Low Quality (320x320)", "low"),
                    menu_item_tx("Medium Quality (640x640)", "medium"),
                    menu_item_tx("High Quality (1280x1280)", "high"),
                    menu_item_tx("Original Quality", "original"),
                ],
            ),
        };
        let mut panel = rem::card("menu", false).fill(rem::raised()).shadow(12.0, 30.0, rem::ca(1, 6, 19, 0.6)).w(240.0).padding(4.0).gap(2.0).role("menu").anchored(anchor, side, Align::End, 6.0);
        for i in items {
            panel = panel.child(i);
        }
        layer.push(panel);
    }
    message_menu::overlay(s, layer);
    if let Some((_, img)) = &s.msg.viewer {
        rune_kit::Dialog::new("viewer", "Image").open(true).fit().on_close(choose(&MESSAGES, "close_viewer", None)).child(col().padding(12.0).child(image_el(s, img, 720.0, 520.0))).build(k, layer);
    }
}

fn menu_item_tx(label: &str, quality: &str) -> El {
    menu_item(label, false, pick(&MESSAGES, "add_image", "quality", quality))
}

static INBOX: Icon = Icon::svg(
    "inbox",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M2.25 13.5h3.86a2.25 2.25 0 0 1 2.012 1.244l.256.512a2.25 2.25 0 0 0 2.013 1.244h3.218a2.25 2.25 0 0 0 2.013-1.244l.256-.512a2.25 2.25 0 0 1 2.013-1.244h3.859m-19.5.338V18a2.25 2.25 0 0 0 2.25 2.25h15A2.25 2.25 0 0 0 21.75 18v-4.162c0-.224-.034-.447-.1-.661L19.24 5.338a2.25 2.25 0 0 0-2.15-1.588H6.911a2.25 2.25 0 0 0-2.15 1.588L2.35 13.177a2.25 2.25 0 0 0-.1.661Z"/></svg>"#,
);
static SEARCH: Icon = Icon::svg(
    "search",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="m21 21-5.197-5.197m0 0A7.5 7.5 0 1 0 5.196 5.196a7.5 7.5 0 0 0 10.607 10.607Z"/></svg>"#,
);
static QUESTION: Icon = Icon::svg(
    "question",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M9.879 7.519c1.171-1.025 3.071-1.025 4.242 0 1.172 1.025 1.172 2.687 0 3.712-.203.179-.43.326-.67.442-.745.361-1.45.999-1.45 1.827v.75M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Zm-9 5.25h.008v.008H12v-.008Z"/></svg>"#,
);
static TAG: Icon = Icon::svg(
    "tag",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M9.568 3H5.25A2.25 2.25 0 0 0 3 5.25v4.318c0 .597.237 1.17.659 1.591l9.581 9.581c.699.699 1.78.872 2.607.33a18.095 18.095 0 0 0 5.223-5.223c.542-.827.369-1.908-.33-2.607L11.16 3.66A2.25 2.25 0 0 0 9.568 3Z"/><path stroke-linecap="round" stroke-linejoin="round" d="M6 6h.008v.008H6V6Z"/></svg>"#,
);
static CHEVRON: Icon = Icon::svg(
    "chevron",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.8" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="m19.5 8.25-7.5 7.5-7.5-7.5"/></svg>"#,
);
static CLIP: Icon = Icon::svg(
    "clip",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="m18.375 12.739-7.693 7.693a4.5 4.5 0 0 1-6.364-6.364l10.94-10.94A3 3 0 1 1 19.5 7.372L8.552 18.32m.009-.01-.01.01m5.699-9.941-7.81 7.81a1.5 1.5 0 0 0 2.112 2.13"/></svg>"#,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_helpers_match_the_vue_build() {
        assert_eq!(bytes(0), "0 Bytes");
        assert_eq!(bytes(512), "512 Bytes");
        assert_eq!(bytes(1536), "2 KB");
        assert_eq!(stamp_time(16), "~1 minute");
        assert_eq!(stamp_time(0), "0 seconds");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_454), (2026, 1, 1));
        assert_eq!(ago(now() as i64 - 120), "2 mins ago");
    }
}
