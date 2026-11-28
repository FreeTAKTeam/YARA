//! Chat client state: UI flow only (Dionysus 3.4). Views raise gestures on `ChatClient`; this turns the
//! action into one call to the daemon and keeps each answer apart (empty, refused, failed, out of reach).
//! Message state is always the daemon's last answer, reread on every change event.

use crate::daemon::{CONVERSATIONS, Event, HISTORY, Link, PEERS, SEND};
use digitalrust_client_core::controller::{Action, Controller, Gesture};
use digitalrust_client_core::transport::{Answer, Call, Outcome, Record, Refused, Unreachable};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::id::Id;
use digitalrust_core::validation::Refusal;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct ChatClient;

impl Controller for ChatClient {
    fn name(&self) -> &'static str {
        "ChatClient"
    }

    fn raise(&self, gesture: Gesture) -> Result<Action, Refusal> {
        let (name, entity, input) = match gesture {
            Gesture::Choose { action, entity } => (action, entity, Fields::new()),
            Gesture::Submit { action, entity, draft } => (action, entity, draft),
        };
        Ok(Action { controller: self.name(), name, entity, input })
    }
}

/// One request slot: what the daemon last answered, and which request is still awaited.
#[derive(Default)]
pub struct Slot {
    pub waiting: Option<u64>,
    pub ended: Option<Result<Outcome, Unreachable>>,
    /// When the last answer with data arrived (seconds since the epoch).
    pub at: Option<u64>,
}

impl Slot {
    pub fn records(&self) -> Option<&[Record]> {
        match &self.ended {
            Some(Ok(Outcome::Found(Answer::Many(v)))) => Some(v),
            _ => None,
        }
    }

    /// Keeps the last data when an answer goes missing, so it can be shown as earlier data.
    fn take(&mut self, r: Result<Outcome, Unreachable>) {
        self.waiting = None;
        if r.is_err() && self.records().is_some() {
            return;
        }
        if matches!(r, Ok(Outcome::Found(_))) {
            self.at = Some(now());
        }
        self.ended = Some(r);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Unknown,
    Up,
    Down { since: u64 },
}

pub struct Chat {
    pub link: Option<Link>,
    next: u64,
    pub conversations: Slot,
    pub peers: Slot,
    pub history: Slot,
    pub send: Slot,
    pub selected: Option<(Id, String)>,
    pub reach: Reach,
    /// What the last send ended in, shown next to the composer; None while nothing to say.
    pub note: Option<String>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Chat {
    pub fn new(link: Option<Link>) -> Self {
        let mut c = Chat { link, next: 0, conversations: Slot::default(), peers: Slot::default(), history: Slot::default(), send: Slot::default(), selected: None, reach: Reach::Unknown, note: None };
        c.gesture(Gesture::Choose { action: "list_conversations", entity: None });
        c
    }

    /// A view's gesture, raised on the one governing controller and dispatched as one call.
    pub fn gesture(&mut self, g: Gesture) {
        let Ok(a) = ChatClient.raise(g) else { return };
        match a.name {
            "list_conversations" => {
                self.request(CONVERSATIONS, None, Fields::new());
                self.request(PEERS, None, Fields::new());
                if let Some((id, _)) = self.selected.clone() {
                    self.request(HISTORY, Some(id), Fields::new());
                }
            }
            "open" => {
                let Some(id) = a.entity else { return };
                if self.selected.as_ref().is_some_and(|(s, _)| *s == id) {
                    return;
                }
                let name = self.name_of(&id);
                self.selected = Some((id.clone(), name));
                self.history = Slot::default();
                self.note = None;
                self.request(HISTORY, Some(id), Fields::new());
            }
            "send_message" => {
                if self.send.waiting.is_some() {
                    return;
                }
                self.note = None;
                self.request(SEND, a.entity, a.input);
            }
            _ => {}
        }
    }

    fn name_of(&self, id: &Id) -> String {
        let all = self.conversations.records().into_iter().chain(self.peers.records()).flatten();
        all.filter(|r| r.id == *id).find_map(|r| match r.values.get("name") {
            Some(Value::Text(t)) => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_else(|| id.as_str().to_owned())
    }

    fn request(&mut self, op: digitalrust_client_core::transport::OperationRef, entity: Option<Id>, input: Fields) {
        self.next += 1;
        let id = self.next;
        let slot = match op {
            CONVERSATIONS => &mut self.conversations,
            PEERS => &mut self.peers,
            HISTORY => &mut self.history,
            _ => &mut self.send,
        };
        slot.waiting = Some(id);
        if let Some(l) = &self.link {
            l.send(id, Call { operation: op, entity, input });
        }
    }

    /// Applies one event; returns true when the composer's draft should be cleared (the daemon took it).
    pub fn apply(&mut self, e: Event) -> bool {
        match e {
            Event::Link(true) => {
                let was_down = self.reach != Reach::Up;
                self.reach = Reach::Up;
                // Back in reach: reread everything the daemon owns.
                if was_down {
                    self.gesture(Gesture::Choose { action: "list_conversations", entity: None });
                }
                false
            }
            Event::Link(false) => {
                if !matches!(self.reach, Reach::Down { .. }) {
                    self.reach = Reach::Down { since: now() };
                }
                false
            }
            Event::Changed => {
                self.gesture(Gesture::Choose { action: "list_conversations", entity: None });
                false
            }
            Event::Answer(id, r) => self.answer(id, r),
        }
    }

    fn answer(&mut self, id: u64, r: Result<Outcome, Unreachable>) -> bool {
        match &r {
            Err(Unreachable) if !matches!(self.reach, Reach::Down { .. }) => self.reach = Reach::Down { since: now() },
            Ok(_) => self.reach = Reach::Up,
            _ => {}
        }
        // A late answer to a superseded request never overwrites a newer one.
        if self.conversations.waiting == Some(id) {
            self.conversations.take(r);
        } else if self.peers.waiting == Some(id) {
            self.peers.take(r);
        } else if self.history.waiting == Some(id) {
            self.history.take(r);
        } else if self.send.waiting == Some(id) {
            let taken = matches!(r, Ok(Outcome::Found(_)));
            self.note = match &r {
                Ok(Outcome::Found(_)) => None,
                Ok(Outcome::Refused(Refused::InvalidInput(i))) => Some(format!("Not sent: {}. Your draft is kept.", i.message)),
                Ok(Outcome::Refused(Refused::NotAllowed)) => Some("Not sent: the daemon does not allow it. Your draft is kept.".into()),
                Ok(Outcome::Refused(Refused::UnknownOperation)) => Some("Not sent: this daemon cannot send messages. Your draft is kept.".into()),
                Ok(Outcome::NotFound) => Some("Not sent: the daemon does not know this peer. Your draft is kept.".into()),
                Ok(Outcome::Failed) => Some("Not sent: the daemon failed. Your draft is kept.".into()),
                Err(Unreachable) => Some("No answer from the daemon: the message may or may not be queued, and it is not sent again. Your draft is kept.".into()),
            };
            self.send.take(r);
            if taken {
                self.gesture(Gesture::Choose { action: "list_conversations", entity: None });
            }
            return taken;
        }
        false
    }

    /// Delivery wording follows the daemon's state: a local HTTP success is only "Queued".
    pub fn state_label(state: &str, incoming: bool) -> &'static str {
        match (incoming, state) {
            (true, _) => "Received",
            (_, "outbound") => "Queued",
            (_, "sending") => "Sending",
            (_, "sent") => "Sent",
            (_, "delivered") => "Delivered",
            (_, "failed") => "Failed",
            (_, "cancelled") => "Cancelled",
            _ => "Unknown state",
        }
    }
}
