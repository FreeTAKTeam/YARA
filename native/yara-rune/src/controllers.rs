//! Dionysus client controllers (Dionysus 2.4, 3.1–3.4): every view emits a typed `Gesture` to the one
//! controller that governs it; the controller checks it syntactically and raises an `Action`; the
//! screen's dispatcher carries the action out (UI flow and requests to the daemon). Views never call
//! actions, the daemon or a file dialog directly. Business rules stay in the daemon.

use crate::Ui;
use digitalrust_client_core::controller::{Action, Controller, Gesture};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::entity::Restriction;
use digitalrust_core::id::Id;
use digitalrust_core::validation::Refusal;

/// One controller per screen: its name, and the actions whose input must be checked before sending.
pub struct Client {
    pub name: &'static str,
    /// (action, field) pairs that must hold non-empty text, checked before anything is sent.
    pub required: &'static [(&'static str, &'static str)],
    /// Actions that need an entity (a peer, an interface, a node) and refuse without one.
    pub on_entity: &'static [&'static str],
}

impl Controller for Client {
    fn name(&self) -> &'static str {
        self.name
    }

    /// UI flow and syntax only (Dionysus 3.4): a missing entity or empty required text is refused here.
    fn raise(&self, gesture: Gesture) -> Result<Action, Refusal> {
        let (name, entity, input) = match gesture {
            Gesture::Choose { action, entity } => (action, entity, Fields::new()),
            Gesture::Submit { action, entity, draft } => (action, entity, draft),
        };
        if self.on_entity.contains(&name) && entity.as_ref().is_none_or(|e| e.as_str().is_empty()) {
            return Err(Refusal::UnknownValue { entity_type: self.name.into(), value: format!("{name} needs a target") });
        }
        for (_, field) in self.required.iter().filter(|(a, _)| *a == name) {
            if !matches!(input.get(*field), Some(Value::Text(t)) if !t.trim().is_empty()) {
                return Err(Refusal::Restriction { value: (*field).into(), restriction: Restriction::MaxChars(0) });
            }
        }
        Ok(Action { controller: self.name, name, entity, input })
    }
}

pub static SHELL: Client = Client { name: "ShellClient", required: &[], on_entity: &[] };
pub static MESSAGES: Client = Client {
    name: "MessagesClient",
    required: &[("send_message", "content"), ("save_display_name", "display_name")],
    on_entity: &["open", "send_message", "cancel_message", "retry_message", "delete_message", "open_message_menu", "copy_message", "mark_read", "save_attachment", "view_image", "play_audio"],
};
pub static INTERFACES: Client = Client {
    name: "InterfacesClient",
    required: &[],
    on_entity: &["enable_interface", "disable_interface", "edit_interface", "export_interface", "delete_interface", "connect_node", "toggle_interface_menu"],
};
pub static INTERFACE_FORM: Client = Client { name: "InterfaceFormClient", required: &[("save_interface", "name")], on_entity: &["use_community"] };
pub static PROPAGATION: Client = Client { name: "PropagationClient", required: &[("use_address", "address")], on_entity: &["use_node"] };
pub static GOTENNA: Client = Client { name: "GoTennaClient", required: &[("shout", "text")], on_entity: &["connect"] };
pub static ABOUT: Client = Client { name: "AboutClient", required: &[("show_in_folder", "path"), ("open_link", "url")], on_entity: &[] };
pub static NETWORK: Client = Client { name: "NetworkClient", required: &[], on_entity: &["select", "fold", "open_chat", "level"] };
pub static TOPICS: Client = Client {
    name: "TopicsClient",
    required: &[("use_hub_address", "address")],
    on_entity: &["select_topic", "subscribe", "open_topic", "leave_topic", "use_hub"],
};
pub static IDENTITIES: Client = Client { name: "IdentitiesClient", required: &[], on_entity: &["use_profile"] };
pub static WELCOME: Client = Client { name: "WelcomeClient", required: &[], on_entity: &["choose_source"] };
pub static PROFILE: Client = Client {
    name: "ProfileClient",
    required: &[("toggle_swatches", "which"), ("pick_colour", "which"), ("pick_colour", "hex")],
    on_entity: &["choose_icon"],
};


/// The handler a view attaches to a control: `choose(&MESSAGES, "open", Some(id))`.
pub fn choose(c: &'static Client, action: &'static str, entity: Option<Id>) -> impl Fn(&mut Ui) + Clone + 'static {
    move |s: &mut Ui| s.gesture(c, Gesture::Choose { action, entity: entity.clone() })
}

/// `choose` on an entity given by name (a peer hash, an interface name, a node hash).
pub fn on(c: &'static Client, action: &'static str, entity: impl Into<String>) -> impl Fn(&mut Ui) + Clone + 'static {
    choose(c, action, Some(Id::from_text(entity.into())))
}

/// A submitted form: `draft` reads the drafts from state when the person submits.
pub fn submit(c: &'static Client, action: &'static str, draft: impl Fn(&Ui) -> (Option<Id>, Fields) + Clone + 'static) -> impl Fn(&mut Ui) + Clone + 'static {
    move |s: &mut Ui| {
        let (entity, draft) = draft(s);
        s.gesture(c, Gesture::Submit { action, entity, draft });
    }
}

/// A one-field submission with a fixed value (a chosen colour, a delivery method, a tab).
pub fn pick(c: &'static Client, action: &'static str, field: &'static str, value: impl Into<String>) -> impl Fn(&mut Ui) + Clone + 'static {
    let value = value.into();
    move |s: &mut Ui| s.gesture(c, Gesture::Submit { action, entity: None, draft: Fields::from([(field.to_owned(), Value::text(value.clone()))]) })
}

/// A right click on an entity: the gesture carries the point (window points, `x` and `y`) its menu opens at.
pub fn at_point(c: &'static Client, action: &'static str, entity: impl Into<String>) -> impl Fn(&mut Ui, rune::PointerPress, &mut rune::Tx) + Clone + 'static {
    let entity = Id::from_text(entity.into());
    move |s: &mut Ui, p, _| {
        let draft = Fields::from([("x", p.x), ("y", p.y)].map(|(f, v)| (f.to_owned(), Value::Int(v.round() as i64))));
        s.gesture(c, Gesture::Submit { action, entity: Some(entity.clone()), draft });
    }
}

/// The point an `at_point` gesture carried.
pub fn point(a: &Action) -> (f32, f32) {
    let at = |f: &str| if let Some(Value::Int(v)) = a.input.get(f) { *v as f32 } else { 0.0 };
    (at("x"), at("y"))
}

pub fn text<'a>(a: &'a Action, field: &str) -> &'a str {
    match a.input.get(field) {
        Some(Value::Text(t)) => t,
        _ => "",
    }
}

pub fn entity(a: &Action) -> String {
    a.entity.as_ref().map_or(String::new(), |e| e.as_str().to_owned())
}

type OnPaths = Box<dyn FnOnce(&mut Ui, Vec<std::path::PathBuf>)>;
type OnPath = Box<dyn FnOnce(&mut Ui, std::path::PathBuf)>;

/// A file dialog an action asks for; the frame loop opens it (views never touch dialogs).
pub enum FileAsk {
    Open { title: String, filters: Vec<(String, Vec<String>)>, then: OnPaths, many: bool },
    Save { title: String, file_name: String, then: OnPath },
    Folder { title: String, then: OnPath },
}

impl Ui {
    /// A view's gesture: raised on its governing controller, then dispatched by the screen that owns it.
    pub fn gesture(&mut self, c: &Client, g: Gesture) {
        match c.raise(g) {
            Ok(a) => {
                self.last_action = Some((a.controller, a.name));
                crate::screens::dispatch(self, a);
            }
            Err(r) => self.alert(refusal_text(&r)),
        }
    }

    pub fn ask_open(&mut self, title: &str, filters: &[(&str, &[&str])], many: bool, then: impl FnOnce(&mut Ui, Vec<std::path::PathBuf>) + 'static) {
        let filters = filters.iter().map(|(n, e)| ((*n).to_owned(), e.iter().map(|x| (*x).to_owned()).collect())).collect();
        self.file_ask = Some(FileAsk::Open { title: title.into(), filters, then: Box::new(then), many });
    }

    pub fn ask_folder(&mut self, title: &str, then: impl FnOnce(&mut Ui, std::path::PathBuf) + 'static) {
        self.file_ask = Some(FileAsk::Folder { title: title.into(), then: Box::new(then) });
    }

    pub fn ask_save(&mut self, title: &str, file_name: &str, then: impl FnOnce(&mut Ui, std::path::PathBuf) + 'static) {
        self.file_ask = Some(FileAsk::Save { title: title.into(), file_name: file_name.into(), then: Box::new(then) });
    }
}

/// What a person is told when a controller refuses before anything is sent.
pub fn refusal_text(r: &Refusal) -> String {
    match r {
        Refusal::Restriction { value, .. } => format!("{} cannot be empty.", value.replace('_', " ")),
        Refusal::UnknownValue { value, .. } => format!("Nothing was sent: {value}."),
        r => r.to_string(),
    }
}

/// Puts the text an action asked to copy on the system clipboard, with the frame's `Tx`.
pub fn run_copy(s: &mut Ui, tx: &mut rune::Tx) {
    let Some(text) = s.copy.take() else { return };
    tx.copy_then(text, |s: &mut Ui, r, _| {
        // A newer copy winning is no failure.
        if let Err(rune::CopyError::Failed(e)) = r {
            s.alert(format!("Could not copy the message: {e}"));
        }
    });
}

/// Opens a requested file dialog with the frame's `Tx`, then hands the answer back to the action.
pub fn run_file_ask(s: &mut Ui, tx: &mut rune::Tx) {
    let Some(ask) = s.file_ask.take() else { return };
    match ask {
        FileAsk::Open { title, filters, then, many } => {
            let options = rune::FileDialogOptions { title, filters, ..Default::default() };
            if many {
                tx.open_files(options, move |s: &mut Ui, r, _| match r {
                    Ok(paths) => then(s, paths.unwrap_or_default()),
                    Err(e) => s.alert(format!("No file dialog is available: {e}")),
                });
            } else {
                tx.open_file(options, move |s: &mut Ui, r, _| match r {
                    Ok(path) => then(s, path.into_iter().collect()),
                    Err(e) => s.alert(format!("No file dialog is available: {e}")),
                });
            }
        }
        FileAsk::Folder { title, then } => {
            let options = rune::FileDialogOptions { title, ..Default::default() };
            tx.open_folder(options, move |s: &mut Ui, r, _| match r {
                Ok(Some(p)) => then(s, p),
                Ok(None) => {}
                Err(e) => s.alert(format!("No file dialog is available: {e}")),
            });
        }
        FileAsk::Save { title, file_name, then } => {
            let options = rune::FileDialogOptions { title, file_name: Some(file_name), ..Default::default() };
            tx.save_file(options, move |s: &mut Ui, r, _| match r {
                Ok(Some(p)) => then(s, p),
                Ok(None) => {}
                Err(e) => s.alert(format!("No file dialog is available: {e}")),
            });
        }
    }
}
