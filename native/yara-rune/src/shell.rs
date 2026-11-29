//! The window frame every YARA screen sits in, as `App.vue` draws it in Rust-daemon mode: the masthead
//! (logo, page title, Node, Sync, New message, "Rust daemon" pill) and the rail (Messages, Settings, About).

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
    /// Settings › Appearance: the style.
    Appearance,
    /// Add (None) or edit the named interface.
    InterfaceForm(Option<String>),
    About,
    ProfileIcon,
}

impl Screen {
    /// The name a `go` gesture carries.
    pub fn slug(&self) -> &'static str {
        match self {
            Screen::Messages => "messages",
            Screen::Interfaces => "interfaces",
            Screen::Propagation => "propagation",
            Screen::Appearance => "appearance",
            Screen::InterfaceForm(None) => "add_interface",
            Screen::InterfaceForm(Some(_)) => "edit_interface",
            Screen::About => "about",
            Screen::ProfileIcon => "profile",
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Screen::Messages => "Messages",
            Screen::Interfaces | Screen::Propagation | Screen::Appearance => "Settings",
            Screen::InterfaceForm(None) => "Add interface",
            Screen::InterfaceForm(Some(_)) => "Edit interface",
            Screen::About => "About",
            Screen::ProfileIcon => "Profile icon",
        }
    }

    fn rail(&self) -> Rail {
        match self {
            Screen::Messages => Rail::Messages,
            Screen::About | Screen::ProfileIcon => Rail::About,
            _ => Rail::Settings,
        }
    }
}

#[derive(PartialEq)]
enum Rail {
    Messages,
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
    e = if here { rem::current_face(e) } else { e.hover_fill(rem::hover()) };
    e
}

fn masthead(s: &Ui) -> El {
    let syncing = s.sync_busy;
    let daemon = match s.chat.reach {
        Reach::Up => rem::pill("Rust daemon", Some(tone::granted()), tone::running()),
        Reach::Unknown => rem::pill("Connecting", Some(tone::warning()), tone::running()),
        Reach::Down { .. } => rem::pill("Daemon out of reach", Some(tone::alert()), tone::warning()),
    };
    rem::bar("masthead")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(10.0)
        .center_y()
        .child(row().grow(1.0).gap(10.0).center_y().child(rem::logo(44.0)).child(text("YARA").font(rune::TextStyle { tracking: 3.0, ..rem::ui(19.5, 700.0) }).color(tone::strong())))
        .child(text(s.screen.title()).font(rem::ui(28.0, 700.0)).color(tone::strong()).role("heading"))
        .child(
            col().grow(1.0).gap(6.0).items_end().child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(rem::btn("Node", Btn::Plain, true, pick(&SHELL, "go", "to", "propagation")))
                    .child(rem::btn(if syncing { "Syncing…" } else { "Sync" }, Btn::Plain, !syncing, choose(&SHELL, "sync", None)))
                    .child(rem::btn("New message", Btn::Cta, true, choose(&SHELL, "new_message", None))),
            )
            .child(daemon.live_region(LiveRegion::Polite)),
        )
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
                .child(rail_link(s, &icons::SETTINGS, "Settings", None, at == Rail::Settings, Screen::Interfaces))
                .child(rail_link(s, &icons::INFO, "About", None, at == Rail::About, Screen::About)),
        )
}

/// The whole window: backdrop, masthead, rail and the current screen.
pub fn frame(s: &Ui, content: El) -> El {
    rem::backdrop(
        col()
            .w_full()
            .h_full()
            .padding(12.0)
            .gap(12.0)
            .child(masthead(s))
            .child(row().key("body").w_full().grow(1.0).shrink().gap(12.0).child(rail(s)).child(col().key("content").grow(1.0).h_full().shrink().child(content))),
    )
}

/// Whether the window waits for its daemon (YARA 1.x's loading page): until the first config arrives.
pub fn starting(s: &Ui) -> bool {
    s.link.is_some() && s.config.is_none()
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
            "appearance" => s.go(Screen::Appearance),
            "add_interface" => s.go(Screen::InterfaceForm(None)),
            "about" => s.go(Screen::About),
            "profile" => s.go(Screen::ProfileIcon),
            other => s.alert(format!("No screen called {other}")),
        },
        "sync" => s.sync_messages(),
        "new_message" => s.compose_new(),
        "restart" => s.restart = true,
        "glass" => {
            let Some(g) = rem::Glass::parse(field(&a, "to")) else { return };
            s.glass = g;
            if let Err(e) = std::fs::write(crate::glass_file(), g.slug()) {
                s.alert(format!("The glass setting applies now but could not be saved for the next start: {e}"));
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
