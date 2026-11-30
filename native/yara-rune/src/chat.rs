//! The conversation and announce lists, through DUK's `Transport` (records), and whether the daemon is
//! in reach. Views raise gestures on `ChatClient`; each list is reread whole, never patched.

use crate::daemon::{CONVERSATIONS, Event, Link, PEERS};
use digitalrust_client_core::controller::{Action, Controller, Gesture};
use digitalrust_client_core::transport::{Answer, Call, Outcome, Record, Unreachable};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::validation::Refusal;
use std::rc::Rc;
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
    pub link: Option<Rc<Link>>,
    next: u64,
    pub conversations: Slot,
    pub peers: Slot,
    pub reach: Reach,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn text_of<'a>(r: &'a Record, k: &str) -> &'a str {
    match r.values.get(k) {
        Some(Value::Text(t)) => t,
        _ => "",
    }
}

pub fn flag(r: &Record, k: &str) -> bool {
    matches!(r.values.get(k), Some(Value::Bool(true)))
}

pub fn int_of(r: &Record, k: &str) -> i64 {
    match r.values.get(k) {
        Some(Value::Int(n)) => *n,
        _ => 0,
    }
}

impl Chat {
    pub fn new(link: Option<Rc<Link>>) -> Self {
        let mut c = Chat { link, next: 0, conversations: Slot::default(), peers: Slot::default(), reach: Reach::Unknown };
        c.gesture(Gesture::Choose { action: "list_conversations", entity: None });
        c
    }

    /// A view's gesture, raised on the one governing controller and dispatched as calls.
    pub fn gesture(&mut self, g: Gesture) {
        let Ok(a) = ChatClient.raise(g) else { return };
        if a.name == "list_conversations" {
            self.request(true);
            self.request(false);
        }
    }

    fn request(&mut self, conversations: bool) {
        self.next += 1;
        let id = self.next;
        let (slot, op) = if conversations { (&mut self.conversations, CONVERSATIONS) } else { (&mut self.peers, PEERS) };
        slot.waiting = Some(id);
        if let Some(l) = &self.link {
            l.send(id, Call { operation: op, entity: None, input: Fields::new() });
        }
    }

    /// Conversations the daemon marks unread: the count beside "Messages" in the rail.
    pub fn unread_count(&self) -> usize {
        self.conversations.records().map_or(0, |rs| rs.iter().filter(|r| flag(r, "unread")).count())
    }

    /// Applies a list answer or a reachability change; true when something shown changed.
    pub fn apply(&mut self, e: &Event) -> bool {
        match e {
            Event::Link(true) => {
                let was_down = self.reach != Reach::Up;
                self.reach = Reach::Up;
                if was_down {
                    self.gesture(Gesture::Choose { action: "list_conversations", entity: None });
                }
                true
            }
            Event::Link(false) => {
                if !matches!(self.reach, Reach::Down { .. }) {
                    self.reach = Reach::Down { since: now() };
                }
                true
            }
            Event::Changed => {
                self.gesture(Gesture::Choose { action: "list_conversations", entity: None });
                false
            }
            Event::Ws(kind) if kind == "announce" => {
                self.request(false);
                false
            }
            Event::Answer(id, r) => {
                self.saw(r.is_ok());
                // A late answer to a superseded request never overwrites a newer one.
                if self.conversations.waiting == Some(*id) {
                    self.conversations.take(r.clone());
                } else if self.peers.waiting == Some(*id) {
                    self.peers.take(r.clone());
                }
                true
            }
            Event::Reply(_, r) => {
                self.saw(*r != crate::daemon::Reply::Unreachable);
                false
            }
            _ => false,
        }
    }

    /// Any answer at all proves the daemon is in reach; a missing one proves it is not.
    fn saw(&mut self, answered: bool) {
        if answered {
            self.reach = Reach::Up;
        } else if !matches!(self.reach, Reach::Down { .. }) {
            self.reach = Reach::Down { since: now() };
        }
    }
}
