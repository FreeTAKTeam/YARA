//! YARA native frontend on Rune + Dionysus UI Kit: every screen of the Vue app in Rust-daemon mode
//! (Messages, Settings → Interfaces / Propagation, Add/Edit interface, About, Profile icon), against
//! the existing daemon's loopback REST/WebSocket API.
//! Views only emit gestures or call `Ui` actions; screen modules decide UI flow; `daemon` speaks HTTP.
//! `cargo run -- --daemon 127.0.0.1:9337` opens a window; `-- --scene NAME --snap out.png` renders headless.

#![forbid(unsafe_code)]
// A Windows release build is a window, not a console program (no console window behind it).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod backup;
mod chat;
mod columba;
mod controllers;
mod daemon;
mod field_menu;
mod local;
mod profiles;
mod localtime;
mod mdi;
mod rem;
mod scenes;
mod screens;
mod shell;
mod voice;
#[cfg(test)]
mod tests;

use chat::Chat;
use daemon::{Event, Link, Reply, Req};
use rune::{AppSpec, Cx, El, TextEdit, Tx, col, text};
use rune_kit::{Dialog, Kit};
use serde_json::Value as Json;
use shell::Screen;
use std::collections::BTreeMap;
use std::rc::Rc;

pub const DEFAULT_DAEMON: &str = "127.0.0.1:9337";

type Then = Box<dyn FnOnce(&mut Ui, Reply)>;
type OnText = Rc<dyn Fn(&mut Ui, String)>;

/// A blocking question, as the web build's alert / confirm / prompt dialogs.
pub enum Modal {
    Alert(String),
    Confirm(String, Rc<dyn Fn(&mut Ui)>),
    /// `secret` hides what is typed.
    Prompt { title: String, edit: Box<TextEdit>, secret: bool, then: OnText },
}

pub struct Ui {
    pub screen: Screen,
    pub address: String,
    pub link: Option<Rc<Link>>,
    next_req: u64,
    /// Requests awaiting a reply, with what to do with it (and the request, for tests and scenes).
    pending: BTreeMap<u64, (Req, Then)>,
    pub modal: Option<Modal>,
    /// A file dialog an action asked for; the frame loop opens it.
    pub file_ask: Option<controllers::FileAsk>,
    /// Text an action asked to copy; the frame loop puts it on the clipboard.
    pub copy: Option<String>,
    /// A text field's right-click menu, where the system has none of its own.
    pub field_menu: Option<rune::FieldMenuRequest>,
    /// The last action a controller raised (controller, action), for tests and evidence.
    pub last_action: Option<(&'static str, &'static str)>,
    /// The daemon's config (`GET /api/v1/config`, WS `config`); None until it arrives.
    pub config: Option<Json>,
    pub app_info: Option<Json>,
    pub sync_busy: bool,
    pub chat: Chat,
    pub msg: screens::messages::State,
    pub settings: screens::settings::State,
    pub gotenna: screens::gotenna::State,
    pub form: screens::interface_form::State,
    pub prop: screens::propagation::State,
    pub net: screens::network::State,
    pub about: screens::about::State,
    pub profile: screens::profile::State,
    pub ids: screens::identities::State,
    /// The first start's choice of identity, until it is made; the daemon waits for it.
    pub welcome: Option<screens::welcome::State>,
    pub topics: screens::topics::State,
    /// This window started the bundled daemon (`local`), so it can restart both.
    pub managed: bool,
    /// "Restart Now": the frame loop stops the daemon and starts YARA again.
    pub restart: bool,
    /// Night ops, Outdoor, or following the system's light/dark setting (Settings › Style).
    pub style: rem::Style,
    /// Night ops' frosted glass: Auto (off on weak platforms), On or Off (Settings › Appearance).
    pub glass: rem::Glass,
    /// Automatic announce every so many hours, 0 = off (Settings › Identity), and the value the
    /// running daemon was started with: a change applies when YARA restarts.
    pub announce_hours: u64,
    pub announce_started: u64,
    /// A window button pressed (minimize, maximize, close), for the frame loop to carry out.
    pub window_op: Option<shell::WindowOp>,
    /// When the daemon last sent something over the WebSocket: the Mesh tile pulses after it.
    pub rx_at: Option<f64>,
    /// Seconds since start, from the frame clock; timers compare against it.
    pub now: f64,
}

impl Ui {
    /// The first answers a window needs; asked again when a starting daemon first comes up.
    fn load_start(&mut self) {
        self.load_config();
        self.fetch(Req::get("/api/v1/app/info"), |s, r| {
            if let Some(j) = r.json() {
                s.app_info = Some(j["app_info"].clone());
            }
        });
        screens::messages::enter(self);
    }

    pub fn new(link: Option<Rc<Link>>, address: &str) -> Self {
        let mut s = Ui {
            screen: Screen::Messages,
            address: address.to_owned(),
            chat: Chat::new(link.clone()),
            link,
            next_req: 0,
            pending: BTreeMap::new(),
            modal: None,
            file_ask: None,
            copy: None,
            field_menu: None,
            last_action: None,
            config: None,
            app_info: None,
            sync_busy: false,
            msg: Default::default(),
            settings: Default::default(),
            gotenna: Default::default(),
            form: Default::default(),
            prop: Default::default(),
            net: Default::default(),
            about: Default::default(),
            profile: Default::default(),
            ids: Default::default(),
            welcome: None,
            topics: Default::default(),
            managed: false,
            restart: false,
            style: rem::Style::default(),
            glass: rem::Glass::default(),
            announce_hours: DEFAULT_ANNOUNCE_HOURS,
            announce_started: DEFAULT_ANNOUNCE_HOURS,
            window_op: None,
            rx_at: None,
            now: 0.0,
        };
        s.load_start();
        s
    }

    /// Sends one request; `then` runs with its reply on the UI thread.
    pub fn fetch(&mut self, r: Req, then: impl FnOnce(&mut Ui, Reply) + 'static) -> u64 {
        self.next_req += 1;
        let id = self.next_req;
        if let Some(l) = &self.link {
            if screens::topics::is_hub_request(&r) {
                l.request_slow(id, r.clone());
            } else {
                l.request(id, r.clone());
            }
        }
        self.pending.insert(id, (r, Box::new(then)));
        id
    }

    /// Requests not answered yet, oldest first (for scenes and tests that answer them by hand).
    pub fn waiting(&self) -> Vec<(u64, Req)> {
        self.pending.iter().map(|(id, (r, _))| (*id, r.clone())).collect()
    }

    /// Answers request `id`, as the adapter does when the daemon replies.
    pub fn land(&mut self, id: u64, r: Reply) {
        if let Some((_, then)) = self.pending.remove(&id) {
            then(self, r);
        }
    }

    /// Answers the oldest waiting request whose path starts with `path`; false when none is waiting.
    pub fn answer(&mut self, path: &str, r: Reply) -> bool {
        match self.waiting().into_iter().find(|(_, q)| q.path.starts_with(path)) {
            Some((id, _)) => {
                self.land(id, r);
                true
            }
            None => false,
        }
    }

    pub fn load_config(&mut self) {
        self.fetch(Req::get("/api/v1/config"), |s, r| {
            if let Some(j) = r.json() {
                s.set_config(j["config"].clone());
            }
        });
    }

    pub fn set_config(&mut self, c: Json) {
        self.config = Some(c);
        screens::messages::config_changed(self);
        screens::topics::config_changed(self);
        screens::profile::config_changed(self);
    }

    pub fn cfg(&self, key: &str) -> &Json {
        self.config.as_ref().map_or(&Json::Null, |c| &c[key])
    }

    pub fn go(&mut self, to: Screen) {
        self.screen = to.clone();
        match to {
            Screen::Messages => screens::messages::enter(self),
            Screen::Interfaces => screens::settings::enter(self),
            Screen::InterfaceForm(name) => screens::interface_form::enter(self, name),
            Screen::Propagation => screens::propagation::enter(self),
            Screen::GoTenna => screens::gotenna::enter(self),
            Screen::Network => screens::network::enter(self),
            Screen::Topics => screens::topics::enter(self),
            Screen::TopicHub => screens::topics::enter_hub(self),
            Screen::Identity | Screen::Appearance => {}
            Screen::About => screens::about::enter(self),
            Screen::ProfileIcon => screens::profile::enter(self),
        }
    }

    pub fn alert(&mut self, msg: impl Into<String>) {
        self.modal = Some(Modal::Alert(msg.into()));
    }

    pub fn confirm(&mut self, msg: impl Into<String>, ok: impl Fn(&mut Ui) + 'static) {
        self.modal = Some(Modal::Confirm(msg.into(), Rc::new(ok)));
    }

    pub fn prompt(&mut self, title: impl Into<String>, ok: impl Fn(&mut Ui, String) + 'static) {
        self.modal = Some(Modal::Prompt { title: title.into(), edit: Box::default(), secret: false, then: Rc::new(ok) });
    }

    /// `prompt` for a password or a private key: what is typed or pasted stays hidden.
    pub fn prompt_secret(&mut self, title: impl Into<String>, ok: impl Fn(&mut Ui, String) + 'static) {
        self.modal = Some(Modal::Prompt { title: title.into(), edit: Box::default(), secret: true, then: Rc::new(ok) });
    }

    /// Masthead "Sync": fetch messages held for us on the chosen propagation node.
    pub fn sync_messages(&mut self) {
        if self.sync_busy {
            return;
        }
        if self.cfg("lxmf_preferred_propagation_node_destination_hash").as_str().is_none_or(str::is_empty) {
            self.go(Screen::Propagation);
            return;
        }
        self.sync_busy = true;
        self.fetch(Req::get("/api/v1/lxmf/propagation-node/sync"), |s, r| {
            s.sync_busy = false;
            match r {
                Reply::Ok(j) => s.alert(format!("Sync complete. {} messages received.", j["messages_received"].as_i64().unwrap_or(0))),
                Reply::Refused(m) => s.alert(m),
                Reply::Unreachable => s.alert("Sync failed: the daemon is out of reach."),
                _ => s.alert("Sync failed"),
            }
            screens::propagation::refresh_status(s);
        });
    }

    /// Masthead "New message": the compose flow, on the Messages screen.
    pub fn compose_new(&mut self) {
        if self.screen != Screen::Messages {
            self.go(Screen::Messages);
        }
        screens::messages::compose(self, None);
    }

    /// One adapter event, routed to whoever owns it.
    pub fn apply(&mut self, e: Event) {
        self.chat.apply(&e);
        match e {
            Event::Reply(id, r) => self.land(id, r),
            Event::Ws(kind) => {
                match kind.as_str() {
                    "config" | "announced" => self.load_config(),
                    _ => {}
                }
                screens::messages::on_ws(self, &kind);
            }
            Event::Changed => screens::messages::on_change(self),
            Event::Link(true) if self.config.is_none() => self.load_start(),
            Event::Link(true) => screens::messages::on_change(self),
            _ => {}
        }
    }

    /// Timers: status polling and the 5 s list refresh, run from the frame clock.
    pub fn tick(&mut self, now: f64) {
        self.now = now;
        screens::about::poll(self);
        screens::messages::tick(self);
        screens::identities::tick(self);
        match self.screen {
            Screen::Interfaces => screens::settings::tick(self),
            Screen::Propagation => screens::propagation::tick(self),
            Screen::Network => screens::network::tick(self),
            _ => {}
        }
    }
}

/// The style chosen in Settings, for every profile on this machine.
pub fn style_file() -> std::path::PathBuf {
    profiles::root().join("yara-2-style")
}

/// YARA_STYLE (system, night, outdoor) overrides the saved choice; scenes default to Night ops.
fn chosen_style(headless: bool) -> rem::Style {
    match std::env::var("YARA_STYLE").ok().and_then(|v| rem::Style::parse(&v)) {
        Some(st) => st,
        None if headless => rem::Style::Night,
        None => std::fs::read_to_string(style_file()).ok().and_then(|v| rem::Style::parse(&v)).unwrap_or_default(),
    }
}

const ICON_NIGHT: &[u8] = include_bytes!("../assets/icons/org.freetakteam.Yara2-256.png");
const ICON_OUTDOOR: &[u8] = include_bytes!("../assets/icons/org.freetakteam.Yara2-outdoor-256.png");

/// The window icon for a style: blue for Night ops, green for Outdoor. Following the system, macOS
/// swaps the Dock icon with the system's appearance; Linux and Windows can't (see `set_window_icon`).
fn window_icon(style: rem::Style) -> rune::AppIcon {
    match style {
        rem::Style::Night => rune::AppIcon::Image(ICON_NIGHT.to_vec()),
        rem::Style::Outdoor => rune::AppIcon::Image(ICON_OUTDOOR.to_vec()),
        rem::Style::System if cfg!(target_os = "macos") => rune::AppIcon::Pair { light: ICON_OUTDOOR.to_vec(), dark: ICON_NIGHT.to_vec() },
        // shortcut: Rune shows a pair's light image here, so Follow system keeps the Night ops icon on Linux and Windows.
        rem::Style::System => rune::AppIcon::Image(ICON_NIGHT.to_vec()),
    }
}

/// Sets the window icon for `style`. macOS changes the Dock icon at once; on Linux and Windows a
/// window keeps the icon it opened with, so a change shows from the next start.
pub fn set_window_icon(style: rem::Style) {
    if let Err(e) = rune::set_app_icon_choice(window_icon(style)) {
        eprintln!("YARA 2: no window icon: {e}");
    }
}

/// The glass choice made in Settings, for every profile on this machine.
pub fn glass_file() -> std::path::PathBuf {
    profiles::root().join("yara-2-glass")
}

pub const DEFAULT_ANNOUNCE_HOURS: u64 = 6;

/// The automatic announce interval chosen in Settings, in hours, for every profile on this machine.
pub fn announce_file() -> std::path::PathBuf {
    profiles::root().join("yara-2-announce")
}

fn saved_announce_hours() -> u64 {
    std::fs::read_to_string(announce_file()).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(DEFAULT_ANNOUNCE_HOURS)
}

fn init() -> Ui {
    let args = rune::extra_args();
    // `--daemon ADDR` only connects (a daemon run elsewhere); otherwise YARA runs its bundled daemon.
    let given = args.iter().position(|a| a == "--daemon").and_then(|i| args.get(i + 1)).cloned();
    let address = given.clone().or_else(|| std::env::var("RUST_POC_BIND").ok()).unwrap_or_else(|| DEFAULT_DAEMON.into());
    // Headless evidence scenes feed their own answers; they never touch a daemon.
    let headless = std::env::args().any(|a| a == "--scene");
    let announce_hours = if headless { DEFAULT_ANNOUNCE_HOURS } else { saved_announce_hours() };
    // A daemon already answering (YARA 1.x) is shared as it is; a source build has none bundled.
    let bundled = local::bundled().filter(|_| !headless && given.is_none() && !local::up(&address));
    let first = bundled.is_some() && local::first_run();
    let started = match bundled {
        Some(d) if !first => Some(local::start(&d, &address, announce_hours * 3600)),
        _ => None,
    };
    let mut s = Ui::new((!headless).then(|| Rc::new(Link::start(&address))), &address);
    s.announce_hours = announce_hours;
    s.announce_started = announce_hours;
    match started {
        Some(Ok(notice)) => {
            s.managed = true;
            if let Some(n) = notice {
                s.alert(n);
            }
        }
        Some(Err(e)) => s.alert(e),
        None => {}
    }
    if first {
        screens::welcome::open(&mut s);
    }
    s.style = chosen_style(headless);
    // YARA_GLASS (auto, on, off) overrides the saved choice; scenes default to no glass.
    s.glass = match std::env::var("YARA_GLASS").ok().and_then(|v| rem::Glass::parse(&v)) {
        Some(g) => g,
        None if headless => rem::Glass::Off,
        None => std::fs::read_to_string(glass_file()).ok().and_then(|v| rem::Glass::parse(&v)).unwrap_or_default(),
    };
    s.ids.running = profiles::read(&profiles::root()).map_or_else(|_| "default".into(), |r| r.active);
    // `--open HASH`: open that conversation at start, as the web build's `/messages/HASH` route does.
    if let Some(h) = args.iter().position(|a| a == "--open").and_then(|i| args.get(i + 1)) {
        screens::messages::compose(&mut s, Some(h.clone()));
    }
    s
}

/// When the process started, if `YARA_BENCH` is set (taken first thing in `main`).
static BENCH: std::sync::OnceLock<Option<std::time::Instant>> = std::sync::OnceLock::new();

/// `YARA_BENCH=1`: timing markers on stderr for the performance comparison (issue #5); silent otherwise.
fn bench(s: &Ui) {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    static USABLE: AtomicBool = AtomicBool::new(false);
    static SHOWN: AtomicUsize = AtomicUsize::new(0);
    let Some(start) = BENCH.get().copied().flatten() else { return };
    let ms = start.elapsed().as_millis();
    if !USABLE.load(Ordering::Relaxed) && s.chat.conversations.records().is_some_and(|r| !r.is_empty()) && s.config.is_some() {
        USABLE.store(true, Ordering::Relaxed);
        eprintln!("bench usable {ms}");
    }
    static OPEN: AtomicBool = AtomicBool::new(false);
    if s.msg.selected.is_some() && !OPEN.swap(true, Ordering::Relaxed) {
        eprintln!("bench open {ms}");
    }
    let n = s.msg.messages.len();
    if n != SHOWN.swap(n, Ordering::Relaxed) {
        eprintln!("bench messages {n} {ms}");
    }
}

fn poll(s: &mut Ui, now: f64, tx: &mut Tx) -> bool {
    let events: Vec<Event> = s.link.as_ref().map(|l| l.events.try_iter().collect()).unwrap_or_default();
    // Timer-driven views redraw each tick too, including the tick on which they end.
    if !events.is_empty() {
        s.rx_at = Some(now);
    }
    let timed = screens::network::moving(s) || shell::receiving(s) || shell::starting(s) || s.msg.recording.is_some() || s.msg.encoding.is_some() || s.msg.playing.is_some() || s.about.checking.is_some() || s.ids.job.is_some();
    let changed = !events.is_empty() || timed;
    for e in events {
        s.apply(e);
    }
    s.tick(now);
    if s.msg.near_top.take() && s.msg.has_more {
        s.gesture(&controllers::MESSAGES, digitalrust_client_core::controller::Gesture::Choose { action: "load_previous", entity: None });
    }
    bench(s);
    controllers::run_file_ask(s, tx);
    controllers::run_copy(s, tx);
    match s.window_op.take() {
        Some(shell::WindowOp::Minimize) => tx.minimize(),
        Some(shell::WindowOp::Maximize) => tx.toggle_maximized(),
        Some(shell::WindowOp::Close) => tx.close_window(),
        None => {}
    }
    if s.managed
        && let Some(status) = local::exited()
    {
        s.managed = false;
        s.alert(if shell::starting(s) { format!("The daemon stopped while starting ({status}).") } else { format!("The daemon stopped ({status}). Restart YARA.") });
    }
    // A backup being written or read finishes first.
    if s.ids.job.is_none() && std::mem::take(&mut s.restart) {
        // The daemon goes first, so the new one finds the profile and port free.
        local::stop();
        tx.relaunch();
    }
    // The splash's bar and the turning galaxy move; otherwise a timer tick each second is enough.
    tx.wake_at(now + if shell::starting(s) || screens::network::moving(s) { 1.0 / 30.0 } else { 1.0 });
    screens::gotenna::poll(s) || changed
}

fn modal(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    let Some(m) = &s.modal else { return };
    let close = controllers::choose(&controllers::SHELL, "modal_cancel", None);
    let ok = controllers::choose(&controllers::SHELL, "modal_ok", None);
    let (title, body) = match m {
        Modal::Alert(msg) => ("YARA", col().gap(12.0).padding(16.0).child(text(msg.clone()).font(rem::body(14.5)).wrap()).child(rem::btn("OK", rem::Btn::Cta, true, ok))),
        Modal::Confirm(msg, _) => (
            "Confirm",
            col().gap(12.0).padding(16.0).child(text(msg.clone()).font(rem::body(14.5)).wrap()).child(
                rune::row().gap(8.0).child(rem::btn("Cancel", rem::Btn::Plain, true, close.clone())).child(rem::btn("OK", rem::Btn::Cta, true, ok)),
            ),
        ),
        Modal::Prompt { title, edit, secret, .. } => (
            title.as_str(),
            col()
                .gap(12.0)
                .padding(16.0)
                .child({
                    let input = rune_kit::TextInput::new(edit).label(title.clone()).width(None).on_edit(|s: &mut Ui| match &mut s.modal {
                        Some(Modal::Prompt { edit, .. }) => &mut **edit,
                        _ => unreachable!("prompt input only exists while a prompt is open"),
                    });
                    if *secret { input.secure() } else { input }.build(k)
                })
                .child(rune::row().gap(8.0).child(rem::btn("Cancel", rem::Btn::Plain, true, close.clone())).child(rem::btn("OK", rem::Btn::Cta, true, ok))),
        ),
    };
    Dialog::new("modal", title).open(true).fit().on_close(close).child(body).build(k, layer);
}

pub fn view(s: &Ui, cx: &mut Cx<Ui>) -> El {
    rem::set_outdoor(s.style.outdoor(cx.system_dark()));
    screens::network::set_still(cx.system_reduced_motion());
    rem::set_glass(s.glass.on(rem::weak_platform() || cx.renderer_kind().is_cpu()));
    // The window's own buttons in YARA's colour, as YARA 1.x's titleBarOverlay symbolColor.
    cx.caption_color(rem::tone::button());
    let k = &rem::kit();
    if s.welcome.is_some() {
        let mut layer = Vec::new();
        modal(s, k, &mut layer);
        field_menu::overlay(s, &mut layer);
        return rune_kit::root(screens::welcome::view(s, k).window_drag(), layer);
    }
    if shell::starting(s) {
        let mut layer = Vec::new();
        modal(s, k, &mut layer);
        return rune_kit::root(shell::splash(s).window_drag(), layer);
    }
    let content = match &s.screen {
        Screen::Messages => screens::messages::view(s, k),
        Screen::Interfaces | Screen::Propagation | Screen::TopicHub | Screen::Identity | Screen::Appearance | Screen::GoTenna => screens::settings::view(s, k, &s.screen),
        Screen::Topics => screens::topics::view(s, k),
        Screen::InterfaceForm(_) => screens::interface_form::view(s, k),
        Screen::About => screens::about::view(s, k),
        Screen::Network => screens::network::view(s, k),
        Screen::ProfileIcon => screens::profile::view(s, k),
    };
    let mut layer = Vec::new();
    if s.screen == Screen::Messages {
        screens::messages::overlays(s, k, &mut layer);
    }
    screens::identities::overlay(s, k, &mut layer);
    modal(s, k, &mut layer);
    field_menu::overlay(s, &mut layer);
    rune_kit::root(shell::frame(s, content, cx.chrome_insets(), cx.is_maximized()), layer)
}

static FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/ChakraPetch-400.ttf"),
    include_bytes!("../fonts/ChakraPetch-500.ttf"),
    include_bytes!("../fonts/ChakraPetch-600.ttf"),
    include_bytes!("../fonts/ChakraPetch-700.ttf"),
    include_bytes!("../fonts/Rajdhani-500.ttf"),
    include_bytes!("../fonts/Rajdhani-600.ttf"),
    include_bytes!("../fonts/Rajdhani-700.ttf"),
];

fn spec() -> AppSpec<Ui> {
    AppSpec {
        scenes: scenes::SCENES,
        poll: Some(poll),
        setup: Some(|s: &mut Ui, waker| {
            s.msg.images = Some(rune::ImageCache::new(waker.clone()));
            if let Some(l) = &s.link {
                l.set_wake(waker);
            }
        }),
        fonts: FONTS,
        families: ("Chakra Petch", "ui-monospace"),
        min_size: Some((960.0, 600.0)),
        ..AppSpec::new("YARA", (1280.0, 800.0), init, view)
    }
}

/// The id the window reports to the desktop (Wayland app_id, X11 WM_CLASS): GNOME and other
/// desktops show the icon of the `.desktop` entry with this name (install-linux.sh installs it).
pub const APP_ID: &str = "org.freetakteam.Yara2";

fn main() {
    BENCH.get_or_init(|| std::env::var_os("YARA_BENCH").map(|_| std::time::Instant::now()));
    rune::set_app_id(APP_ID);
    // The window's own icon, for desktops that read it (X11, KWin and others; Windows' title bar and taskbar).
    set_window_icon(chosen_style(std::env::args().any(|a| a == "--scene")));
    // YARA draws its own titlebar (the masthead) with the window's buttons in it, as YARA 1.x does:
    // on Windows and GNOME (Wayland) YARA's own minimize/maximize/close, on macOS the traffic
    // lights. Elsewhere on Linux the desktop's frame stays.
    // The bundled daemon ends with the app, however it ends.
    let panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        local::stop();
        panic(p);
    }));
    rune::App::new(spec()).titlebar(rune::Titlebar::new(shell::TITLEBAR).controls(cfg!(target_os = "macos"))).on_quit(|_, _| local::stop()).on_field_menu(field_menu::ask).run();
    local::stop();
}

