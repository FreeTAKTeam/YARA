//! Native client for the Linux goTenna service. The service owns Bluetooth and message history.

use crate::Ui;
use crate::controllers::{GOTENNA, choose, entity, on, submit, text as field};
use crate::rem::{self, Btn, tone};
use crate::shell::Screen;
use digitalrust_client_core::controller::Action;
use digitalrust_core::concept::{Fields, Value};
use rune::{El, ScrollSpec, TextEdit, col, row, text};
use rune_kit::{Kit, TextArea};
use serde_json::{Value as Json, json};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

const ORIGIN: &str = "http://127.0.0.1:8766";
const UNREACHABLE: &str = "Could not reach the goTenna service at 127.0.0.1:8766.";

#[derive(Default)]
pub struct State {
    snapshot: Option<Json>,
    service_error: Option<String>,
    action_error: Option<String>,
    draft: TextEdit,
    pending: Option<Pending>,
    read_at: f64,
}

struct Pending {
    reply: Receiver<Result<Json, String>>,
    operation: Operation,
}

#[derive(Clone, Copy, PartialEq)]
enum Operation {
    Read,
    Discover,
    Connect,
    Disconnect,
    Battery,
    Shout,
}

impl Operation {
    fn path(self) -> &'static str {
        match self {
            Self::Read => "/api/v1/state",
            Self::Discover => "/api/v1/discovery",
            Self::Connect => "/api/v1/connect",
            Self::Disconnect => "/api/v1/disconnect",
            Self::Battery => "/api/v1/battery/refresh",
            Self::Shout => "/api/v1/shouts",
        }
    }

    fn progress(self) -> &'static str {
        match self {
            Self::Read => "Reading radio status…",
            Self::Discover => "Scanning for radios…",
            Self::Connect => "Connecting to the radio…",
            Self::Disconnect => "Disconnecting the radio…",
            Self::Battery => "Reading battery…",
            Self::Shout => "Submitting Shout…",
        }
    }
}

fn request(agent: &ureq::Agent, origin: &str, op: Operation, body: &Json) -> Result<Json, String> {
    let url = format!("{origin}{}", op.path());
    let response = if op == Operation::Read {
        agent.get(&url).call()
    } else {
        agent.post(&url).header("Origin", origin).send_json(body)
    };
    let unanswered = || {
        if op == Operation::Shout {
            format!("{UNREACHABLE} Check the Shout history before sending again.")
        } else {
            UNREACHABLE.into()
        }
    };
    let mut response = response.map_err(|_| unanswered())?;
    let status = response.status();
    let reply = response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_json::<Json>();
    if !status.is_success() {
        let mut error = reply
            .ok()
            .and_then(|j| j["error"].as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("The goTenna service returned HTTP {status}."));
        if op == Operation::Shout && !status.is_client_error() {
            error.push_str(" Check the Shout history before sending again.");
        }
        return Err(error);
    }
    let reply = reply.map_err(|_| {
        if op == Operation::Shout {
            unanswered()
        } else {
            "The goTenna service returned an unreadable response.".into()
        }
    })?;
    match op {
        Operation::Read if reply["mode"] != "hardware"
            || !reply["connection"]["connected"].is_boolean()
            || !reply["limits"]["shoutTextBytes"].is_number()
            || !reply["messages"].is_array() =>
        {
            Err("This endpoint does not provide the goTenna radio API.".into())
        }
        Operation::Shout if status.as_u16() != 202 || reply["message"]["id"] != body["requestId"] => {
            Err("The service did not confirm the Shout was queued. Check the Shout history before sending again.".into())
        }
        _ => Ok(reply),
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn start(s: &mut Ui, op: Operation, body: Json) {
    if s.gotenna.pending.is_some() {
        return;
    }
    if op != Operation::Read {
        s.gotenna.action_error = None;
    }
    let (tx, reply) = mpsc::channel();
    s.gotenna.pending = Some(Pending {
        reply,
        operation: op,
    });
    let timeout = if op == Operation::Read { 3 } else { 35 };
    if std::thread::Builder::new()
        .name("yara-gotenna".into())
        .spawn(move || {
            let _ = tx.send(request(
                &agent(Duration::from_secs(timeout)),
                ORIGIN,
                op,
                &body,
            ));
        })
        .is_err()
    {
        s.gotenna.pending = None;
        s.gotenna.action_error = Some("Could not start the goTenna request.".into());
        s.gotenna.read_at = s.now + 5.0;
    }
}

pub fn enter(s: &mut Ui) {
    start(s, Operation::Read, Json::Null);
}

/// Reread the service's snapshot only while its panel is visible. Poll never issues a radio command.
pub fn poll(s: &mut Ui) -> bool {
    let mut changed = false;
    if let Some(pending) = &s.gotenna.pending {
        let result = match pending.reply.try_recv() {
            Ok(reply) => Some(reply),
            Err(TryRecvError::Disconnected) => Some(Err(UNREACHABLE.into())),
            Err(TryRecvError::Empty) => None,
        };
        if let Some(result) = result {
            let op = pending.operation;
            let state = &mut s.gotenna;
            state.pending = None;
            state.read_at = s.now
                + if op != Operation::Read {
                    0.0
                } else if result.is_ok() {
                    2.0
                } else {
                    5.0
                };
            match (op, result) {
                (Operation::Read, Ok(snapshot)) => {
                    state.snapshot = Some(snapshot);
                    state.service_error = None;
                }
                (Operation::Read, Err(error)) => state.service_error = Some(error),
                (Operation::Shout, Ok(_)) => state.draft = TextEdit::default(),
                (_, Err(error)) => state.action_error = Some(error),
                (_, Ok(_)) => {}
            }
            changed = true;
        }
    }
    if s.screen == Screen::GoTenna && s.gotenna.pending.is_none() && s.now >= s.gotenna.read_at {
        enter(s);
    }
    changed
}

fn state_data(state: &State) -> &Json {
    state.snapshot.as_ref().unwrap_or(&Json::Null)
}

fn available(state: &State) -> bool {
    state.snapshot.is_some()
        && state.service_error.is_none()
        && state
            .pending
            .as_ref()
            .is_none_or(|req| req.operation == Operation::Read)
}

fn connected(state: &State) -> bool {
    state_data(state)["connection"]["connected"] == true
}

fn can_shout(state: &State) -> bool {
    let draft = &state.draft.text;
    let limits = &state_data(state)["limits"];
    available(state)
        && connected(state)
        && limits["shoutSendAvailable"] == true
        && !draft.trim().is_empty()
        && limits["shoutTextBytes"]
            .as_u64()
            .is_some_and(|n| draft.len() as u64 <= n)
}

pub fn dispatch(s: &mut Ui, a: Action) {
    if a.name == "console" {
        super::about::open(s, ORIGIN);
        return;
    }
    let state = &s.gotenna;
    if !available(state) {
        return;
    }
    let (op, body) = match a.name {
        "discover" if !connected(state) => (Operation::Discover, json!({"timeoutSeconds": 7})),
        "connect" if !connected(state) => (Operation::Connect, json!({"address": entity(&a)})),
        "disconnect" if connected(state) => (Operation::Disconnect, json!({})),
        "battery" if connected(state) => (Operation::Battery, json!({})),
        "shout" if can_shout(state) => (
            Operation::Shout,
            json!({
                "text": field(&a, "text"),
                "requestId": uuid::Uuid::new_v4().to_string(),
            }),
        ),
        _ => return,
    };
    // An in-flight snapshot can finish independently; it must not block a click or apply late.
    if state
        .pending
        .as_ref()
        .is_some_and(|req| req.operation == Operation::Read)
    {
        s.gotenna.pending = None;
    }
    start(s, op, body);
}

fn battery_label(battery: &Json, connected: bool, now: chrono::DateTime<chrono::Utc>) -> String {
    let updated = battery["updatedAt"]
        .as_str()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
    let max_age = battery["staleAfterSeconds"].as_i64().unwrap_or(120);
    let recent = updated.is_some_and(|t| {
        let age = now.signed_duration_since(t).num_seconds();
        (0..max_age).contains(&age)
    });
    let reading = match battery["percent"]
        .as_u64()
        .filter(|p| *p <= 100 && battery["verified"] == true)
    {
        Some(percent)
            if connected && recent && battery["source"] != "saved-radio-2-system-info" =>
        {
            format!("{percent}%")
        }
        Some(percent) => format!("{percent}% (stale)"),
        None => "Unknown".into(),
    };
    let when = updated
        .map(|t| {
            format!(
                " · {}",
                t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S")
            )
        })
        .unwrap_or_default();
    format!("Battery {reading}{when}")
}

pub fn view(s: &Ui, kit: &Kit) -> El {
    let state = &s.gotenna;
    let data = state_data(state);
    let online = available(state);
    let connected = connected(state);
    let connection = &data["connection"];
    let status = if state.service_error.is_some() {
        "Service unavailable"
    } else {
        match connection["status"].as_str() {
            Some("connected") => "Radio connected",
            Some("connecting") => "Radio connecting",
            Some("disconnecting") => "Radio disconnecting",
            Some("error") => "Radio connection failed",
            Some("disconnected") => "Radio disconnected",
            _ => "Reading radio status…",
        }
    };
    let plain = |label, action, enabled| {
        rem::btn(label, Btn::Plain, enabled, choose(&GOTENNA, action, None))
    };
    let mut radio = rem::panel("gotenna-radio")
        .w_full()
        .gap(8.0)
        .child(rem::heading("goTenna Mesh"))
        .child(
            text(status).color(if connected && state.service_error.is_none() {
                tone::ok()
            } else {
                tone::muted()
            }),
        );
    if let Some(name) = connection["device"]["name"].as_str()
        && let Some(address) = connection["device"]["address"].as_str()
    {
        radio = radio.child(rem::muted(format!("{name} · {address}")));
    }
    radio = radio
        .child(rem::muted(battery_label(
            &data["battery"],
            connected && state.service_error.is_none(),
            chrono::Utc::now(),
        )))
        .child(
            row()
                .gap(8.0)
                .wrap()
                .child(plain("Scan for radios", "discover", online && !connected))
                .child(plain("Disconnect", "disconnect", online && connected))
                .child(plain("Read battery", "battery", online && connected))
                .child(plain(
                    "Open map and radio tools",
                    "console",
                    state.snapshot.is_some() && state.service_error.is_none(),
                )),
        );
    for device in data["discovery"]["devices"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if !connected && let Some(address) = device["address"].as_str() {
            let name = device["name"].as_str().unwrap_or("goTenna Mesh");
            radio = radio.child(
                row()
                    .gap(8.0)
                    .wrap()
                    .center_y()
                    .child(rem::muted(format!("{name} · {address}")))
                    .child(rem::btn(
                        &format!("Connect {address}"),
                        Btn::Cta,
                        online,
                        on(&GOTENNA, "connect", address),
                    )),
            );
        }
    }
    if let Some(pending) = &state.pending
        && pending.operation != Operation::Read
    {
        radio = radio.child(rem::muted(pending.operation.progress()));
    }
    for error in [
        state.service_error.as_deref(),
        state.action_error.as_deref(),
        data["connection"]["error"].as_str(),
        data["discovery"]["error"].as_str(),
    ]
    .into_iter()
    .flatten()
    {
        radio = radio.child(rem::muted(error).color(tone::alert()));
    }
    if let Some(message) = data["discovery"]["message"]
        .as_str()
        .filter(|_| !connected && online)
    {
        radio = radio.child(rem::muted(message));
    }

    let mut history = col()
        .key("gotenna-history")
        .gap(6.0)
        .w_full()
        .max_h(300.0)
        .shrink()
        .scroll(ScrollSpec { stick_bottom: true });
    let mut has_messages = false;
    for message in data["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["public"] == true || m["messageClass"] == "SHOUT")
    {
        has_messages = true;
        let sender = message["sender"].as_str().unwrap_or("Unknown sender");
        let stamp = message["timestamp"]
            .as_str()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%H:%M:%S")
                    .to_string()
            })
            .unwrap_or_default();
        let status = match message["status"].as_str() {
            Some("received") => "Received",
            Some("queued") => "Queued",
            Some("accepted") => "Accepted by radio",
            Some("failed") => "Failed",
            _ => "Status unknown",
        };
        let outgoing = message["direction"] == "outgoing";
        history = history.child(
            rem::card(message["id"].as_str().unwrap_or("shout"), outgoing)
                .w_full()
                .gap(4.0)
                .child(rem::muted(format!(
                    "{} · {stamp} · {status}",
                    if outgoing { "You" } else { sender }
                )))
                .child(
                    text(message["text"].as_str().unwrap_or_default())
                        .font(rem::body(15.0))
                        .wrap(),
                )
                .children(message["detail"].as_str().map(rem::muted)),
        );
    }
    if !has_messages && state.snapshot.is_some() {
        history = history.child(rem::muted("No Shouts in the current service history."));
    }
    let input = TextArea::new(&state.draft)
        .label("Public Shout")
        .placeholder("Write a public Shout…")
        .width(None)
        .rows(3)
        .read_only(
            state
                .pending
                .as_ref()
                .is_some_and(|req| req.operation == Operation::Shout),
        )
        .on_edit(|s: &mut Ui| &mut s.gotenna.draft)
        .build(kit);
    let mut chat = rem::panel("gotenna-chat").w_full().gap(8.0)
        .child(rem::heading("Shout chat"))
        .child(rem::muted("Shouts are public to nearby goTenna users. Radio acceptance does not confirm delivery."))
        .child(history).child(input);
    if connected
        && data["limits"]["shoutSendAvailable"] != true
        && let Some(reason) = data["limits"]["shoutSendUnavailableReason"].as_str()
    {
        chat = chat.child(rem::muted(reason));
    }
    let count = match data["limits"]["shoutTextBytes"].as_u64() {
        Some(max) => format!("{} / {max} UTF-8 bytes", state.draft.text.len()),
        None => format!("{} UTF-8 bytes", state.draft.text.len()),
    };
    chat = chat.child(
        row()
            .gap(8.0)
            .wrap()
            .center_y()
            .child(rem::muted(count))
            .child(rem::btn(
                "Send public Shout",
                Btn::Cta,
                can_shout(state),
                submit(&GOTENNA, "shout", |s| {
                    (
                        None,
                        Fields::from([("text".into(), Value::text(s.gotenna.draft.text.clone()))]),
                    )
                }),
            )),
    );
    col()
        .key("gotenna-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .w_full()
                .max_w(760.0)
                .self_center()
                .gap(12.0)
                .child(radio)
                .child(chat),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn settings_panel_renders_a_received_shout_and_historical_battery() {
        let mut ui = Ui::new(None, crate::DEFAULT_DAEMON);
        ui.screen = Screen::GoTenna;
        ui.gotenna.snapshot = Some(json!({
            "connection": {"status": "connected", "connected": true},
            "battery": {"percent": 75, "verified": true, "source": "saved-radio-2-system-info"},
            "limits": {"shoutSendAvailable": true, "shoutTextBytes": 180},
            "messages": [{
                "id": "mock-1", "direction": "incoming", "status": "received",
                "timestamp": "2026-12-01T14:00:00Z", "sender": "Mock peer",
                "public": true, "text": "Mock incoming Shout"
            }]
        }));
        let mut runtime = rune::Runtime::new(
            ui,
            crate::view,
            (1280.0, 800.0),
            rune::Env {
                system_dark: true,
                scale: 1.0,
            },
        );
        runtime.frame(1.0 / 60.0);
        let tree = runtime.accessibility_tree();
        for expected in [
            "goTenna Mesh",
            "Mock incoming Shout",
            "Battery 75% (stale)",
            "Send public Shout",
        ] {
            assert!(
                tree.nodes.iter().any(|(_, n)| n
                    .label()
                    .or(n.value())
                    .is_some_and(|v| v.contains(expected))),
                "missing {expected} from the goTenna Settings panel"
            );
        }
    }

    #[test]
    fn public_shout_checks_utf8_bytes_and_connection_state() {
        let mut state = State {
            snapshot: Some(json!({
                "connection": {"connected": true},
                "limits": {"shoutSendAvailable": true, "shoutTextBytes": 180}
            })),
            draft: TextEdit::new("😀".repeat(45)),
            ..State::default()
        };
        assert!(can_shout(&state));
        state.draft = TextEdit::new("😀".repeat(46));
        assert!(!can_shout(&state));
        state.draft = TextEdit::new("hello");
        state.service_error = Some(UNREACHABLE.into());
        assert!(!can_shout(&state));
    }

    #[test]
    fn shout_posts_json_with_the_local_origin_and_checks_the_receipt() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let expected_origin = origin.clone();
        let worker = std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut wire = BufReader::new(socket);
            let mut header = String::new();
            assert!(wire.read_line(&mut header).unwrap() > 0);
            assert_eq!(header.trim_end(), "POST /api/v1/shouts HTTP/1.1");
            let mut length = None;
            let mut sent_origin = None;
            loop {
                header.clear();
                assert!(wire.read_line(&mut header).unwrap() > 0);
                if header == "\r\n" {
                    break;
                }
                if let Some((name, value)) = header.trim_end().split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        length = Some(value.trim().parse::<usize>().unwrap());
                    }
                    if name.eq_ignore_ascii_case("origin") {
                        sent_origin = Some(value.trim().to_owned());
                    }
                }
            }
            assert_eq!(sent_origin.as_deref(), Some(expected_origin.as_str()));
            let mut body = vec![0; length.unwrap()];
            wire.read_exact(&mut body).unwrap();
            let sent = serde_json::from_slice::<Json>(&body).unwrap();
            assert_eq!(sent["text"], "hello 🛰️");
            assert_eq!(sent["requestId"], "fixture-id");
            let reply = json!({"message": {"id": "fixture-id", "status": "queued"}}).to_string();
            write!(wire.get_mut(), "HTTP/1.1 202 Accepted\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}", reply.len()).unwrap();
        });
        let response = request(
            &agent(Duration::from_secs(3)),
            &origin,
            Operation::Shout,
            &json!({"text": "hello 🛰️", "requestId": "fixture-id"}),
        )
        .unwrap();
        assert_eq!(response["message"]["status"], "queued");
        worker.join().unwrap();
    }
}
