//! YARA native shell on Rune + Dionysus UI Kit (issue #2): window, Yara theme, keyboard focus.
//! Not connected to the daemon yet (issue #3), so it says so and never pretends a message was sent.
//! `cargo run` opens a window; `cargo run -- --scene NAME --snap out.png --tree out.json` renders headless.

#![forbid(unsafe_code)]

use digitalrust_client_core::controller::{Action, Controller, Gesture};
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::validation::Refusal;
use rune::{AppSpec, Cx, El, LiveRegion, TextEdit, TextStyle, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, PaletteSeed, TextInput};

#[cfg(test)]
mod tests;

/// The chat's client controller: UI flow only (Dionysus 3.4). Protocol outcomes belong to the daemon.
struct ChatClient;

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

#[derive(Default)]
pub struct Ui {
    search: TextEdit,
    draft: TextEdit,
    /// The last action raised and what became of it, shown in the status line.
    note: Option<String>,
}

impl Ui {
    /// Views only emit gestures; with no transport yet (issue #3) nothing is sent and the draft stays.
    fn gesture(&mut self, g: Gesture) {
        self.note = Some(match ChatClient.raise(g) {
            Ok(_) => "Not sent: YARA's daemon is not connected. Your draft is kept.".to_owned(),
            Err(r) => format!("Refused before sending: {r}"),
        });
    }

    fn send(&mut self) {
        let draft = Fields::from([("content".to_owned(), Value::text(self.draft.text.as_str()))]);
        self.gesture(Gesture::Submit { action: "send_message", entity: None, draft });
    }
}

/// DUK §5 "Yara", on REM Night ops: navy surface #06142F, accent #64BEFF, solid control border #4F78B5.
pub fn yara() -> Kit {
    let c = |h| rune::color::hex(h).expect("valid hex");
    let (bg, accent) = (c("#06142F"), c("#64BEFF"));
    let mut k = Kit::from_palette(PaletteSeed { bg, fg: c("#E6F1FF"), accent });
    // rune-kit paints its primary (Contrast) button in the foreground colour; primary actions carry the accent.
    k.c.bg_contrast = accent;
    k.c.text_contrast = bg;
    k.c.icon_contrast = bg;
    // REM's translucent border fails the contrast target; DUK §5 makes it solid (4.0:1).
    k.c.border_base = c("#4F78B5");
    k
}

fn heading(t: &str, k: &Kit) -> El {
    text(t).font(TextStyle::new(15.0, 600.0)).color(k.c.text_strong).role("heading")
}

fn empty(t: &str, k: &Kit) -> El {
    text(t).color(k.c.text_weak).wrap()
}

pub fn view(s: &Ui, _: &mut Cx<Ui>) -> El {
    let k = &yara();
    let header = row()
        .key("header")
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .center_y()
        .fill(k.c.layer_01)
        .child(text("YARA").font(TextStyle::new(18.0, 700.0)).color(k.c.text_strong).role("heading"))
        .child(text("Daemon: not connected").font(k.ty.small).color(k.c.text_weak));

    let search = TextInput::new(&s.search).label("Search conversations").placeholder("Search").width(None).on_edit(|s: &mut Ui| &mut s.search).build(k);
    let conversations = col()
        .key("conversations")
        .w(300.0)
        .h_full()
        .padding(14.0)
        .gap(12.0)
        .fill(k.c.layer_01)
        .child(heading("Conversations", k))
        .child(search)
        .child(empty("No conversations to show: the daemon is not connected.", k));

    let composer = TextInput::new(&s.draft).label("Message").placeholder("Write a message").width(None).on_edit(|s: &mut Ui| &mut s.draft).build(k);
    let send = Button::new("Send")
        .variant(ButtonVariant::Contrast)
        .disabled(s.draft.text.trim().is_empty())
        .on_press(|s: &mut Ui| s.send())
        .build(k)
        .press_on_return();
    let thread = col()
        .key("thread")
        .grow(1.0)
        .h_full()
        .padding(14.0)
        .gap(12.0)
        .child(heading("Messages", k))
        .child(col().grow(1.0).child(empty("Pick a conversation to see its messages.", k)))
        .child(row().key("composer").w_full().gap(8.0).center_y().child(composer.grow(1.0)).child(send));

    let status = s.note.clone().unwrap_or_else(|| "Native shell (issue #2). The Electron app is unchanged.".to_owned());
    let body = col()
        .key("shell")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header)
        .child(row().key("main").w_full().grow(1.0).shrink().child(conversations).child(thread))
        .child(row().key("status").w_full().px(14.0).py(6.0).fill(k.c.layer_01).child(text(status).font(k.ty.small).color(k.c.text_weak).live_region(LiveRegion::Polite)));
    rune_kit::root(body, Vec::new())
}

/// A named change to the starting state, for headless evidence (`--scene NAME`).
type Scene = fn(&mut Ui);

const SCENES: &[(&str, Scene)] = &[
    ("draft", |s| s.draft = TextEdit::new("Hello from the native shell")),
    ("not-sent", |s| {
        s.draft = TextEdit::new("Hello from the native shell");
        s.send();
    }),
];

fn spec() -> AppSpec<Ui> {
    AppSpec { scenes: SCENES, min_size: Some((720.0, 480.0)), ..AppSpec::new("YARA", (1000.0, 680.0), Ui::default, view) }
}

fn main() {
    rune::run(spec());
}
