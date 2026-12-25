//! Adapter for YARA's daemon (issue #3): the same loopback MeshChat-compatible REST/WebSocket API the
//! Electron app uses, mapped onto DUK's `Transport` contract. It keeps no message state of its own:
//! every answer is the daemon's, and WebSocket events only say that something changed.

use digitalrust_client_core::transport::{Answer, Call, Invalid, OperationRef, Outcome, Record, Refused, Transport, Unreachable};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::id::Id;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const CONVERSATIONS: OperationRef = OperationRef { controller: "Conversations", method: "list" };
pub const PEERS: OperationRef = OperationRef { controller: "Peers", method: "list" };
pub const HISTORY: OperationRef = OperationRef { controller: "Messages", method: "list" };
pub const SEND: OperationRef = OperationRef { controller: "Messages", method: "send" };

// shortcut: the newest 100 messages only, no paging; add `after_id` paging with a virtualized list (issue #4).
const HISTORY_COUNT: u32 = 100;

pub struct Daemon {
    base: String,
    agent: ureq::Agent,
}

impl Daemon {
    /// `address` is the daemon's loopback bind, such as `127.0.0.1:9337`.
    pub fn new(address: &str) -> Self {
        Daemon::with_timeout(address, Duration::from_secs(15))
    }

    pub fn with_timeout(address: &str, timeout: Duration) -> Self {
        let agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(timeout)).build().into();
        Daemon { base: format!("http://{address}"), agent }
    }

    /// One request, one outcome. A missing answer is `Unreachable`: the daemon may or may not have acted.
    pub fn call_blocking(&self, call: &Call) -> Result<Outcome, Unreachable> {
        let entity = call.entity.as_ref().map(Id::as_str);
        let (status, body) = match (call.operation, entity) {
            (CONVERSATIONS, _) => self.get("/api/v1/lxmf/conversations")?,
            (PEERS, _) => self.get("/api/v1/announces?aspect=lxmf.delivery&limit=500")?,
            (HISTORY, Some(peer)) if is_hash(peer) => self.get(&format!("/api/v1/lxmf-messages/conversation/{peer}?count={HISTORY_COUNT}&order=desc"))?,
            (SEND, Some(peer)) if is_hash(peer) => {
                let content = match call.input.get("content") {
                    Some(Value::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                let body = json!({ "delivery_method": "direct", "lxmf_message": { "destination_hash": peer, "content": content, "fields": {} } });
                self.post("/api/v1/lxmf-messages/send", &body)?
            }
            (HISTORY | SEND, _) => return Ok(Outcome::Refused(Refused::InvalidInput(Invalid { check: "destination".into(), field: Some("destination_hash".into()), message: "Not a destination hash".into() }))),
            _ => return Ok(Outcome::Refused(Refused::UnknownOperation)),
        };
        Ok(outcome(call.operation, status, &body))
    }

    fn get(&self, path: &str) -> Result<(u16, String), Unreachable> {
        let resp = self.agent.get(&format!("{}{path}", self.base)).call();
        read(resp)
    }

    fn post(&self, path: &str, body: &Json) -> Result<(u16, String), Unreachable> {
        let resp = self.agent.post(&format!("{}{path}", self.base)).header("content-type", "application/json").send(body.to_string());
        read(resp)
    }
}

// shortcut: blocking HTTP inside the future, so it must run on a worker thread (it does); go async if one thread serves many calls.
impl Transport for Daemon {
    fn call(&self, call: Call) -> impl Future<Output = Result<Outcome, Unreachable>> + Send {
        let answer = self.call_blocking(&call);
        async move { answer }
    }
}

fn read(resp: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<(u16, String), Unreachable> {
    let mut resp = resp.map_err(|_| Unreachable)?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(|_| Unreachable)?;
    Ok((status, body))
}

fn is_hash(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Maps the daemon's HTTP answer onto DUK's distinct endings; never turns a failure into an empty list.
pub fn outcome(op: OperationRef, status: u16, body: &str) -> Outcome {
    let json: Json = serde_json::from_str(body).unwrap_or(Json::Null);
    match status {
        200..=299 => {
            let found = match op {
                CONVERSATIONS => json["conversations"].as_array().map(|a| Answer::Many(a.iter().filter_map(conversation).collect())),
                PEERS => json["announces"].as_array().map(|a| Answer::Many(a.iter().filter_map(peer).collect())),
                HISTORY => json["lxmf_messages"].as_array().map(|a| Answer::Many(a.iter().rev().filter_map(message).collect())),
                SEND => message(&json["lxmf_message"]).map(Answer::One),
                _ => None,
            };
            found.map_or(Outcome::Failed, Outcome::Found)
        }
        404 => Outcome::NotFound,
        401 | 403 => Outcome::Refused(Refused::NotAllowed),
        405 | 501 => Outcome::Refused(Refused::UnknownOperation),
        400..=499 => {
            let message = json["message"].as_str().or(json["error"].as_str()).unwrap_or("The daemon refused the request").to_owned();
            Outcome::Refused(Refused::InvalidInput(Invalid { check: "daemon".into(), field: None, message }))
        }
        _ => Outcome::Failed,
    }
}

fn record(entity_type: &str, id: &Json, values: Fields) -> Option<Record> {
    Some(Record { id: Id::from_text(id.as_str()?), entity_type: entity_type.into(), values, related: BTreeMap::new() })
}

fn text(v: &Json) -> Value {
    Value::text(v.as_str().unwrap_or_default())
}

fn name(j: &Json) -> Value {
    let custom = j["custom_display_name"].as_str().filter(|s| !s.is_empty());
    Value::text(custom.or(j["display_name"].as_str()).or(j["destination_hash"].as_str()).unwrap_or("Unknown Peer"))
}

fn int(v: &Json) -> Value {
    Value::Int(v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0))
}

/// The fields a conversation or announce row shows besides its name.
fn person(j: &Json, mut values: Fields) -> Fields {
    let icon = &j["lxmf_user_icon"];
    values.insert("display_name".into(), text(&j["display_name"]));
    values.insert("custom_name".into(), text(&j["custom_display_name"]));
    values.insert("icon".into(), text(&icon["icon_name"]));
    values.insert("icon_fg".into(), text(&icon["foreground_colour"]));
    values.insert("icon_bg".into(), text(&icon["background_colour"]));
    values
}

fn conversation(j: &Json) -> Option<Record> {
    let values = Fields::from([
        ("name".into(), name(j)),
        ("unread".into(), Value::Bool(j["is_unread"].as_bool().unwrap_or(false))),
        ("failed".into(), int(&j["failed_messages_count"])),
        ("updated".into(), int(&j["updated_at"])),
    ]);
    record("Conversation", &j["destination_hash"], person(j, values))
}

fn peer(j: &Json) -> Option<Record> {
    let mut values = Fields::from([("name".into(), name(j)), ("heard".into(), int(&j["updated_at"]))]);
    if let Some(snr) = j["snr"].as_f64() {
        values.insert("snr".into(), Value::text(format!("{snr}")));
    }
    record("Peer", &j["destination_hash"], person(j, values))
}

fn message(j: &Json) -> Option<Record> {
    let values = Fields::from([
        ("content".into(), text(&j["content"])),
        ("incoming".into(), Value::Bool(j["is_incoming"].as_bool().unwrap_or(false))),
        ("state".into(), text(&j["state"])),
        ("timestamp".into(), int(&j["timestamp"])),
        ("failure".into(), text(&j["failure_reason"])),
    ]);
    record("Message", &j["hash"], values)
}

/// A plain request for screens whose data is not a list of records (settings, about, identity).
#[derive(Clone, Debug, PartialEq)]
pub struct Req {
    pub method: &'static str,
    pub path: String,
    pub body: Option<Json>,
}

impl Req {
    pub fn get(path: impl Into<String>) -> Req {
        Req { method: "GET", path: path.into(), body: None }
    }
    pub fn post(path: impl Into<String>, body: Json) -> Req {
        Req { method: "POST", path: path.into(), body: Some(body) }
    }
    pub fn patch(path: impl Into<String>, body: Json) -> Req {
        Req { method: "PATCH", path: path.into(), body: Some(body) }
    }
    pub fn delete(path: impl Into<String>) -> Req {
        Req { method: "DELETE", path: path.into(), body: None }
    }
}

/// How a plain request ended: the same distinct endings as DUK's `Outcome`, with the JSON kept whole.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Ok(Json),
    NotFound,
    /// The daemon refused it, with its message.
    Refused(String),
    NotAllowed,
    /// This daemon does not offer the operation (404/405/501 on a route it lacks).
    Unsupported,
    Failed,
    /// No answer: the daemon may or may not have acted.
    Unreachable,
}

impl Reply {
    pub fn json(&self) -> Option<&Json> {
        match self {
            Reply::Ok(j) => Some(j),
            _ => None,
        }
    }
}

pub fn reply(status: u16, body: &str) -> Reply {
    // Some routes (interface export) answer plain text: keep it as a JSON string.
    let json: Json = serde_json::from_str(body).unwrap_or_else(|_| if body.is_empty() { Json::Null } else { Json::String(body.to_owned()) });
    let message = || json["message"].as_str().or(json["error"].as_str()).unwrap_or("The daemon refused the request").to_owned();
    match status {
        200..=299 => Reply::Ok(json),
        401 | 403 => Reply::NotAllowed,
        404 => Reply::NotFound,
        405 | 501 => Reply::Unsupported,
        400..=499 => Reply::Refused(message()),
        // A failure the daemon explains (503 "Start reticulumd with --config…") keeps its words.
        _ if json["message"].is_string() || json["error"].is_string() => Reply::Refused(message()),
        _ => Reply::Failed,
    }
}

impl Daemon {
    pub fn request(&self, r: &Req) -> Reply {
        let url = format!("{}{}", self.base, r.path);
        let resp = match (r.method, &r.body) {
            ("GET", _) => self.agent.get(&url).call(),
            ("DELETE", _) => self.agent.delete(&url).call(),
            ("PATCH", b) => self.agent.patch(&url).header("content-type", "application/json").send(b.clone().unwrap_or(Json::Null).to_string()),
            (_, b) => self.agent.post(&url).header("content-type", "application/json").send(b.clone().unwrap_or(Json::Null).to_string()),
        };
        match read(resp) {
            Ok((status, body)) => reply(status, &body),
            Err(Unreachable) => Reply::Unreachable,
        }
    }
}

/// What reaches the UI thread.
#[derive(Debug)]
pub enum Event {
    Answer(u64, Result<Outcome, Unreachable>),
    Reply(u64, Reply),
    /// The WebSocket opened (true) or closed (false).
    Link(bool),
    /// The daemon says a message was created, changed state or was deleted: reread, never patch.
    Changed,
    /// Any other WebSocket event, by its `type` (announces, config, propagation).
    Ws(String),
}

enum Job {
    Call(u64, Call),
    Req(u64, Req),
}

/// The adapter's two threads: one runs requests in order, one listens to the daemon's WebSocket.
pub struct Link {
    jobs: Sender<Job>,
    pub events: Receiver<Event>,
    wake: Arc<Mutex<Option<rune::Waker>>>,
    tx: Sender<Event>,
    address: String,
}

/// A request to a topic hub waits for the hub's answer over the mesh (the daemon allows 60 s).
pub const HUB_TIMEOUT: Duration = Duration::from_secs(75);

impl Link {
    pub fn start(address: &str) -> Link {
        let (jobs, queued) = channel::<Job>();
        let (tx, events) = channel();
        let wake: Arc<Mutex<Option<rune::Waker>>> = Arc::default();
        let notify = {
            let wake = wake.clone();
            move |tx: &Sender<Event>, e: Event| {
                let _ = tx.send(e);
                if let Some(w) = wake.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                    w();
                }
            }
        };
        let daemon = Daemon::new(address);
        let link_tx = tx.clone();
        let (tx_jobs, notify_jobs) = (tx.clone(), notify.clone());
        std::thread::spawn(move || {
            for job in queued {
                let e = match job {
                    Job::Call(id, call) => Event::Answer(id, daemon.call_blocking(&call)),
                    Job::Req(id, r) => Event::Reply(id, daemon.request(&r)),
                };
                notify_jobs(&tx_jobs, e);
            }
        });
        let url = format!("ws://{address}/ws");
        std::thread::spawn(move || listen(&url, &tx, &notify));
        Link { jobs, events, wake, tx: link_tx, address: address.to_owned() }
    }

    /// A slow request (a topic hub's answer crosses the mesh) on its own thread, so it never holds
    /// up the ordered requests behind it.
    pub fn request_slow(&self, id: u64, r: Req) {
        let (tx, wake, address) = (self.tx.clone(), self.wake.clone(), self.address.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Event::Reply(id, Daemon::with_timeout(&address, HUB_TIMEOUT).request(&r)));
            if let Some(w) = wake.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                w();
            }
        });
    }

    pub fn set_wake(&self, w: rune::Waker) {
        *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
    }

    pub fn send(&self, id: u64, call: Call) {
        let _ = self.jobs.send(Job::Call(id, call));
    }

    pub fn request(&self, id: u64, r: Req) {
        let _ = self.jobs.send(Job::Req(id, r));
    }
}

/// Reconnects the event stream (not any request) every 2 s while the daemon is away.
fn listen(url: &str, tx: &Sender<Event>, notify: &impl Fn(&Sender<Event>, Event)) {
    let mut ever = false;
    loop {
        if let Ok((mut ws, _)) = tungstenite::connect(url) {
            ever = true;
            notify(tx, Event::Link(true));
            while let Ok(msg) = ws.read() {
                if let tungstenite::Message::Text(t) = msg {
                    if changes_messages(t.as_str()) {
                        notify(tx, Event::Changed);
                    } else if let Some(kind) = serde_json::from_str::<Json>(t.as_str()).ok().and_then(|j| j["type"].as_str().map(str::to_owned)) {
                        notify(tx, Event::Ws(kind));
                    }
                }
            }
            notify(tx, Event::Link(false));
        } else {
            notify(tx, Event::Link(false));
        }
        // While the daemon is still starting (the window opens beside it), look again soon.
        std::thread::sleep(if ever { Duration::from_secs(2) } else { Duration::from_millis(200) });
    }
}

pub fn changes_messages(frame: &str) -> bool {
    let t = serde_json::from_str::<Json>(frame).ok();
    matches!(t.as_ref().and_then(|j| j["type"].as_str()), Some("lxmf.delivery" | "lxmf_message_created" | "lxmf_message_state_updated" | "lxmf_message_deleted"))
}
