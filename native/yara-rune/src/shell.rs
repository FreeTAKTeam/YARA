//! The window frame every YARA screen sits in, as `App.vue` draws it in Rust-daemon mode: the masthead
//! (logo, page title, Announce and Sync icon buttons, New message, the Mesh tile, which opens the network view) and the rail (Messages, Topics, Network, Settings, About).

use crate::controllers::{SHELL, choose, pick, text as field};
use crate::{Modal, Ui};
use digitalrust_client_core::controller::Action;
use crate::chat::Reach;
use crate::rem::{self, Btn, icons, tone};
use rune::{El, Icon, LiveRegion, col, icon, row, text};

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Messages,
    Interfaces,
    Propagation,
    /// Settings › Topics: the Reticulum Community Hub whose topics YARA shows.
    TopicHub,
    /// The topics of the chosen hub, to browse and subscribe; a subscribed topic chats in Messages.
    Topics,
    /// Settings › Identity: display name, hashes, profile icon, Manage identities.
    Identity,
    /// Settings › Appearance: the style.
    Appearance,
    GoTenna,
    /// Add (None) or edit the named interface.
    InterfaceForm(Option<String>),
    About,
    ProfileIcon,
    /// The mesh network view, opened from the rail or the Mesh tile.
    Network,
}

impl Screen {
    /// The name a `go` gesture carries.
    pub fn slug(&self) -> &'static str {
        match self {
            Screen::Messages => "messages",
            Screen::Interfaces => "interfaces",
            Screen::Propagation => "propagation",
            Screen::TopicHub => "topic_hub",
            Screen::Topics => "topics",
            Screen::Identity => "identity",
            Screen::Appearance => "appearance",
            Screen::GoTenna => "gotenna",
            Screen::InterfaceForm(None) => "add_interface",
            Screen::InterfaceForm(Some(_)) => "edit_interface",
            Screen::About => "about",
            Screen::ProfileIcon => "profile",
            Screen::Network => "network",
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Screen::Messages => "Messages",
            Screen::Topics => "Topics",
            Screen::Interfaces | Screen::Propagation | Screen::TopicHub | Screen::Identity | Screen::Appearance | Screen::GoTenna => "Settings",
            Screen::InterfaceForm(None) => "Add interface",
            Screen::InterfaceForm(Some(_)) => "Edit interface",
            Screen::About => "About",
            Screen::ProfileIcon => "Profile icon",
            Screen::Network => "Mesh network",
        }
    }

    fn rail(&self) -> Rail {
        match self {
            Screen::Messages => Rail::Messages,
            Screen::Topics => Rail::Topics,
            Screen::Network => Rail::Network,
            Screen::About | Screen::ProfileIcon => Rail::About,
            _ => Rail::Settings,
        }
    }
}

#[derive(PartialEq)]
enum Rail {
    Messages,
    Topics,
    Network,
    Settings,
    About,
}

fn rail_link(s: &Ui, i: &'static Icon, name: &str, badge: Option<usize>, here: bool, to: Screen) -> El {
    let label = match badge {
        Some(n) if n > 0 => format!("{name} · {n}"),
        _ => name.to_owned(),
    };
    let fg = if here { tone::on_current() } else { tone::tab() };
    let mut e = col()
        .w_full()
        .py(10.0)
        .gap(4.0)
        .radius(12.0)
        .items_center()
        .role("link")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .on_press(pick(&SHELL, "go", "to", to.slug()))
        .child(icon(i, 22.0).color(fg))
        .child(text(label).font(rem::ui(12.0, 600.0)).color(fg));
    let _ = s;
    e = if here { rem::current_face(e, "rail", 12.0) } else { e.hover_fill(rem::hover()) };
    e
}

/// How tall the window's titlebar band is: the frame's 12 point margin and the masthead below it.
/// The window's own buttons sit in this band, at the masthead's right end.
pub const TITLEBAR: f32 = 72.0;

fn masthead(s: &Ui, chrome: rune::ChromeInsets, maximized: bool) -> El {
    let syncing = s.sync_busy;
    let (dot, name) = match s.chat.reach {
        Reach::Up => (tone::granted(), "Mesh connected"),
        Reach::Unknown => (tone::warning(), "Connecting to the mesh"),
        Reach::Down { .. } => (tone::alert(), "Mesh out of reach"),
    };
    // The tile opens the network view (MeshChat's Network Visualiser).
    let mesh = rem::status_tile(dot, name, receiving(s)).role("button").label(format!("{name}, show the network")).help(format!("{name} · Show the network")).focusable(true).press_on_return().on_press(pick(&SHELL, "go", "to", "network"));
    let sync = rem::tool_btn(crate::mdi::get("sync"), if syncing { "Syncing…" } else { "Sync messages" }, !syncing, choose(&SHELL, "sync", None));
    let mut tools = row()
        .grow(1.0)
        .gap(8.0)
        .center_y()
        .justify_end()
        .child(rem::tool_btn(crate::mdi::get("broadcast"), "Announce", true, choose(&SHELL, "announce", None)))
        .child(sync)
        .child(rem::btn("New message", Btn::Cta, true, choose(&SHELL, "new_message", None)))
        .child(mesh.live_region(LiveRegion::Polite));
    if own_window_buttons(chrome) {
        let w = |i: &str, name: &str, op: &'static str| rem::tool_btn(crate::mdi::get(i), name, true, pick(&SHELL, "window", "do", op));
        tools = tools
            .child(col().w(4.0))
            .child(w("minus", "Minimize", "minimize"))
            .child(if maximized { w("window-restore", "Restore", "maximize") } else { w("window-maximize", "Maximize", "maximize") })
            .child(w("window-close", "Close", "close").hover_fill(rem::alert_wash()));
    }
    rem::bar("masthead")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(10.0)
        .center_y()
        // Pressing the bar moves the window; a double press maximizes it. Its buttons keep their presses.
        .window_drag()
        .pl(12.0 + chrome.leading)
        .pr(12.0 + chrome.trailing)
        .child(row().grow(1.0).gap(10.0).center_y().child(rem::logo(44.0)).child(text("YARA").font(rune::TextStyle { tracking: 3.0, ..rem::ui(19.5, 700.0) }).color(tone::strong())))
        .child(text(s.screen.title()).font(rem::ui(28.0, 700.0)).color(tone::strong()).role("heading"))
        .child(tools)
}

/// How long the Mesh tile pulses after the daemon last sent something.
pub const RECEIVING: f64 = 2.0;

/// Whether data arrived from the daemon in the last `RECEIVING` seconds.
pub fn receiving(s: &Ui) -> bool {
    s.rx_at.is_some_and(|t| s.now - t < RECEIVING)
}

/// Whether YARA draws the window's buttons itself: where it replaced the system's titlebar
/// (Windows, GNOME on Wayland), but not on macOS, which keeps its traffic lights.
fn own_window_buttons(chrome: rune::ChromeInsets) -> bool {
    chrome.height > 0.0 && !cfg!(target_os = "macos")
}

/// What the window buttons ask; the frame loop carries it out (`Tx` minimizes, maximizes, closes).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WindowOp {
    Minimize,
    Maximize,
    Close,
}

fn rail(s: &Ui) -> El {
    let at = s.screen.rail();
    let unread = s.chat.unread_count();
    rem::bar("rail")
        .w(92.0)
        .h_full()
        .padding(6.0)
        .role("navigation")
        .label("Main")
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(rail_link(s, &icons::MESSAGES, "Messages", Some(unread), at == Rail::Messages, Screen::Messages))
                .child(rail_link(s, &icons::TOPICS, "Topics", None, at == Rail::Topics, Screen::Topics))
                .child(rail_link(s, &icons::NETWORK, "Network", None, at == Rail::Network, Screen::Network))
                .child(rail_link(s, &icons::SETTINGS, "Settings", None, at == Rail::Settings, Screen::Interfaces))
                .child(rail_link(s, &icons::INFO, "About", None, at == Rail::About, Screen::About)),
        )
}

/// The screen, keyed by which one it is, so a new screen fades and slides in when you switch to it.
/// The old one leaves at once, so the two never share the layout; Reduce Motion makes it a fade.
fn screen_in(s: &Ui, content: El) -> El {
    col()
        .key(format!("screen-{}", s.screen.slug()))
        .w_full()
        .h_full()
        .transition(rune::Transition::offset(0.0, 14.0).combined(rune::Transition::opacity()))
        .transition_motion(rune::Curve::tween(0.26, rune::Easing::EASE_OUT), rune::Anim::INSTANT)
        .child(content)
}

/// The whole window: backdrop, masthead, rail and the current screen. The masthead is the window's
/// titlebar (as YARA 1.x's), so it keeps clear of the window's own buttons (`chrome`).
pub fn frame(s: &Ui, content: El, chrome: rune::ChromeInsets, maximized: bool) -> El {
    rem::backdrop(
        col()
            .w_full()
            .h_full()
            .padding(12.0)
            .gap(12.0)
            .child(masthead(s, chrome, maximized))
            .child(row().key("body").w_full().grow(1.0).shrink().gap(12.0).child(rail(s)).child(col().key("content").grow(1.0).h_full().shrink().child(screen_in(s, content)))),
    )
}

/// Whether the window waits for its daemon (YARA 1.x's loading page): until the first config arrives.
pub fn starting(s: &Ui) -> bool {
    s.link.is_some() && s.config.is_none() && s.welcome.is_none()
}

/// The splash while the daemon starts: YARA's mark, a scanning bar, and what it waits for.
pub fn splash(s: &Ui) -> El {
    let status = if !s.managed {
        format!("Connecting to YARA on {}", s.address)
    } else if s.now < 15.0 {
        "Starting Rust daemon".into()
    } else {
        // First start creates the identity and settings, which can take a while.
        "Still starting, waiting for the daemon API".into()
    };
    let t = (s.now % 1.4 / 1.4) as f32;
    let bar = row()
        .w(320.0)
        .h(4.0)
        .radius(2.0)
        .fill(rem::track())
        .child(col().w(320.0 * t * 0.62))
        .child(rem::cta(col().w(122.0).h(4.0).radius(2.0), 110.0));
    rem::backdrop(
        col()
            .key("splash")
            .w_full()
            .h_full()
            .items_center()
            .justify_center()
            .gap(28.0)
            .child(rem::logo(152.0))
            .child(col().items_center().gap(8.0).child(rem::eyebrow("Yet Another Reticulum Application")).child(text("YARA").font(rem::ui(57.6, 700.0)).color(tone::strong()).role("heading")))
            .child(
                col().items_center().gap(12.0).child(bar).child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .live_region(LiveRegion::Polite)
                        .child(col().size(8.0, 8.0).radius(4.0).fill(tone::pending()))
                        .child(text(status.to_uppercase()).label(status).font(rem::ui(14.7, 600.0)).color(tone::running())),
                ),
            )
            .child(text(format!("v{} · Lightweight Reticulum chat", env!("CARGO_PKG_VERSION"))).font(rem::mono(13.0)).color(tone::muted())),
    )
}

/// ShellClient's actions: navigation, the masthead's Sync and New message, and the dialog buttons.
pub fn dispatch(s: &mut Ui, a: Action) {
    match a.name {
        "go" => match field(&a, "to") {
            "messages" => s.go(Screen::Messages),
            "interfaces" => s.go(Screen::Interfaces),
            "propagation" => s.go(Screen::Propagation),
            "topic_hub" => s.go(Screen::TopicHub),
            "topics" => s.go(Screen::Topics),
            "identity" => s.go(Screen::Identity),
            "appearance" => s.go(Screen::Appearance),
            "add_interface" => s.go(Screen::InterfaceForm(None)),
            "about" => s.go(Screen::About),
            "profile" => s.go(Screen::ProfileIcon),
            "network" => s.go(Screen::Network),
            other => s.alert(format!("No screen called {other}")),
        },
        "sync" => s.sync_messages(),
        "announce" => crate::screens::messages::announce(s),
        "window" => {
            s.window_op = match field(&a, "do") {
                "minimize" => Some(WindowOp::Minimize),
                "maximize" => Some(WindowOp::Maximize),
                "close" => Some(WindowOp::Close),
                _ => None,
            }
        }
        "new_message" => s.compose_new(),
        "restart" => s.restart = true,
        "glass" => {
            let Some(g) = rem::Glass::parse(field(&a, "to")) else { return };
            s.glass = g;
            if let Err(e) = std::fs::write(crate::glass_file(), g.slug()) {
                s.alert(format!("The glass setting applies now but could not be saved for the next start: {e}"));
            }
        }
        "announce_every" => {
            let Ok(h) = field(&a, "hours").parse::<u64>() else { return };
            s.announce_hours = h;
            if let Err(e) = std::fs::write(crate::announce_file(), h.to_string()) {
                s.alert(format!("The announce interval could not be saved: {e}"));
            }
        }
        "style" => {
            let Some(st) = rem::Style::parse(field(&a, "to")) else { return };
            s.style = st;
            crate::set_window_icon(st);
            if let Err(e) = std::fs::write(crate::style_file(), st.slug()) {
                s.alert(format!("The style applies now but could not be saved for the next start: {e}"));
            }
        }
        "modal_cancel" => s.modal = None,
        "modal_ok" => match s.modal.take() {
            Some(Modal::Confirm(_, ok)) => ok(s),
            Some(Modal::Prompt { edit, then, .. }) => then(s, edit.text.to_string()),
            _ => {}
        },
        _ => {}
    }
}
