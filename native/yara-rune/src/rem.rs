//! REM "Night ops" on Rune: the tokens and surfaces of `src/frontend/style.css` and `tailwind.config.js`,
//! so native screens look like the Vue ones. Controls stay keyboard reachable and named.

use rune::{Color, El, Family, Icon, LiveRegion, TextEdit, TextStyle, col, icon, row, text};
use rune_kit::{Kit, PaletteSeed, TextInput};

pub fn c(h: &str) -> Color {
    rune::color::hex(h).expect("valid hex")
}

pub fn ca(r: u8, g: u8, b: u8, a: f32) -> Color {
    c(&format!("#{r:02x}{g:02x}{b:02x}{:02x}", (a * 255.0).round() as u8))
}

pub mod tone {
    use super::*;
    pub fn text() -> Color { c("#def1ff") }
    pub fn strong() -> Color { c("#f3fbff") }
    pub fn muted() -> Color { c("#9cb3d6") }
    pub fn label() -> Color { c("#8da7cd") }
    pub fn tab() -> Color { c("#8ea5ca") }
    pub fn accent() -> Color { c("#64beff") }
    pub fn button() -> Color { c("#8fdbff") }
    pub fn eyebrow() -> Color { c("#38bdf8") }
    pub fn on_cta() -> Color { c("#032748") }
    pub fn ok() -> Color { c("#8df3c1") }
    pub fn granted() -> Color { c("#70f0a4") }
    pub fn warning() -> Color { c("#ffd36e") }
    pub fn alert() -> Color { c("#ff6475") }
    pub fn running() -> Color { c("#6ac1ff") }
    pub fn mono() -> Color { c("#afbed8") }
}

/// rune-kit's own controls (text inputs, selects) in the REM palette.
pub fn kit() -> Kit {
    let mut k = Kit::from_palette(PaletteSeed { bg: c("#06142F"), fg: tone::text(), accent: tone::accent() });
    k.c.bg_contrast = tone::accent();
    k.c.text_contrast = c("#06142F");
    k.c.icon_contrast = c("#06142F");
    k.c.border_base = ca(75, 118, 185, 0.44);
    k
}

const UI: Family = Family::Named("Rajdhani");

/// Rajdhani, as `font-ui`: labels, buttons, headings.
pub fn ui(size: f32, weight: f32) -> TextStyle {
    TextStyle { family: UI, ..TextStyle::new(size, weight) }
}

/// Chakra Petch, as `font-sans`: body text.
pub fn body(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0)
}

pub fn mono(size: f32) -> TextStyle {
    TextStyle { family: Family::SystemMono, ..TextStyle::new(size, 400.0) }
}

fn caps(s: &str, size: f32, weight: f32, tracking: f32) -> El {
    // Upper case is only the look: a screen reader gets the words as written.
    text(s.to_uppercase()).font(TextStyle { tracking, ..ui(size, weight) }).label(s)
}

/// The window backdrop: navy gradient with REM's 26 px grid feel.
pub fn backdrop(child: El) -> El {
    col().key("backdrop").w_full().h_full().linear_gradient(170.0, [(0.0, c("#030914")), (0.44, c("#091632")), (1.0, c("#06142f"))]).child(child)
}

/// `.rem-panel`
pub fn panel(key: &str) -> El {
    col().key(key).radius(16.0).border(1.0, ca(74, 120, 193, 0.33)).padding(14.0).linear_gradient(150.0, [(0.0, ca(9, 25, 55, 0.9)), (1.0, ca(7, 16, 37, 0.92))])
}

/// `.rem-card`, or `.rem-card-active` when `active`.
pub fn card(key: &str, active: bool) -> El {
    let e = col().key(key).radius(14.0).padding(12.0);
    if active {
        e.border(1.0, ca(73, 173, 255, 0.48)).fill(ca(7, 47, 84, 0.74)).shadow(0.0, 18.0, ca(33, 153, 255, 0.14))
    } else {
        e.border(1.0, ca(74, 133, 207, 0.38)).fill(ca(5, 20, 44, 0.72))
    }
}

/// `.rem-bar`
pub fn bar(key: &str) -> El {
    row().key(key).radius(15.0).border(1.0, ca(74, 137, 214, 0.28)).linear_gradient(135.0, [(0.0, ca(5, 21, 43, 0.88)), (1.0, ca(3, 13, 33, 0.88))]).shadow(18.0, 40.0, ca(1, 6, 19, 0.28))
}

pub fn eyebrow(s: &str) -> El {
    caps(s, 10.5, 800.0, 1.4).color(tone::eyebrow())
}

pub fn label(s: &str) -> El {
    caps(s, 11.5, 700.0, 1.3).color(tone::label())
}

pub fn heading(s: &str) -> El {
    text(s).font(ui(20.8, 700.0)).color(tone::strong()).role("heading")
}

pub fn muted(s: impl Into<String>) -> El {
    text(s).font(body(14.0)).color(tone::muted()).wrap()
}

pub fn strong(s: impl Into<String>) -> El {
    text(s).font(ui(16.0, 700.0)).color(tone::strong())
}

/// `.rem-pill`
pub fn pill(s: &str, dot: Option<Color>, color: Color) -> El {
    let mut p = row().gap(6.0).px(12.0).py(4.0).radius(999.0).center_y().fill(ca(9, 61, 108, 0.68));
    if let Some(d) = dot {
        p = p.child(col().size(8.0, 8.0).radius(4.0).fill(d));
    }
    p.child(caps(s, 13.0, 600.0, 1.0).color(color))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Btn {
    /// `.rem-btn`
    Plain,
    /// `.rem-btn-cta`, the one primary action in a region.
    Cta,
    /// `.rem-btn` in alert colour, for destructive actions.
    Danger,
}

/// A REM button: focusable, named, pressed by Space or Return; a disabled one leaves the Tab order.
pub fn btn<S: 'static>(label_text: &str, kind: Btn, enabled: bool, f: impl Fn(&mut S) + 'static) -> El {
    let fg = match kind {
        Btn::Cta => tone::on_cta(),
        Btn::Danger => tone::alert(),
        Btn::Plain => tone::button(),
    };
    let mut b = row()
        .min_h(44.0)
        .px(if kind == Btn::Cta { 16.0 } else { 12.0 })
        .gap(6.0)
        .center_y()
        .justify_center()
        .radius(if kind == Btn::Cta { 11.0 } else { 12.0 })
        .role("button")
        .label(label_text)
        .focusable(enabled)
        .child(caps(label_text, 13.6, 700.0, 1.0).color(fg));
    b = match kind {
        Btn::Cta => b.linear_gradient(110.0, [(0.0, c("#00a8ff")), (1.0, c("#14f0ff"))]),
        _ => b.border(1.0, ca(74, 133, 207, 0.45)).linear_gradient(180.0, [(0.0, ca(10, 35, 72, 0.88)), (1.0, ca(6, 24, 54, 0.92))]).hover_fill(ca(16, 52, 98, 0.95)),
    };
    if enabled { b.press_on_return().on_press(f) } else { b.opacity(0.55).disabled(true) }
}

/// An icon-only REM button; `name` is what a screen reader says.
pub fn icon_btn<S: 'static>(i: &'static Icon, name: &str, f: impl Fn(&mut S) + 'static) -> El {
    row()
        .size(36.0, 36.0)
        .center_y()
        .justify_center()
        .radius(10.0)
        .border(1.0, ca(74, 133, 207, 0.45))
        .linear_gradient(180.0, [(0.0, ca(10, 35, 72, 0.88)), (1.0, ca(6, 24, 54, 0.92))])
        .hover_fill(ca(16, 52, 98, 0.95))
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .on_press(f)
        .child(icon(i, 18.0).color(tone::button()))
}

/// One segment of a REM tab bar (`.rem-tab-active` when current).
pub fn tab<S: 'static>(label_text: &str, current: bool, f: impl Fn(&mut S) + 'static) -> El {
    let t = row()
        .grow(1.0)
        .h(40.0)
        .radius(10.0)
        .center_y()
        .justify_center()
        .role("tab")
        .label(label_text)
        .focusable(true)
        .press_on_return()
        .on_press(f)
        .child(caps(label_text, 13.6, 700.0, 1.0).color(if current { c("#03192f") } else { tone::tab() }));
    if current { t.linear_gradient(180.0, [(0.0, c("#32baff")), (1.0, c("#1597ee"))]).shadow(0.0, 18.0, ca(50, 186, 255, 0.28)) } else { t.hover_fill(ca(16, 52, 98, 0.6)) }
}

/// `.rem-input`: a named single-line text field.
pub fn input<S: 'static>(k: &Kit, edit: &TextEdit, name: &str, placeholder: &str, f: fn(&mut S) -> &mut TextEdit) -> El {
    TextInput::new(edit).label(name).placeholder(placeholder).width(None).on_edit(f).build(k)
}

/// A status line that a screen reader announces politely.
pub fn note(s: impl Into<String>, color: Color) -> El {
    text(s).font(body(13.5)).color(color).wrap().live_region(LiveRegion::Polite)
}

/// A REM warning banner, like "Restart YARA to apply…".
pub fn banner(s: &str) -> El {
    row()
        .w_full()
        .gap(10.0)
        .px(14.0)
        .py(10.0)
        .radius(12.0)
        .center_y()
        .border(1.0, ca(255, 211, 110, 0.45))
        .fill(ca(66, 46, 9, 0.55))
        .live_region(LiveRegion::Polite)
        .child(icon(&icons::INFO, 18.0).color(tone::warning()))
        .child(text(s).font(body(14.0)).color(tone::warning()).wrap())
}

/// A labelled value as the About page shows it: small caps label over a value.
pub fn field(name: &str, value: El) -> El {
    col().w_full().gap(4.0).px(12.0).py(10.0).child(label(name)).child(value)
}

pub fn divider() -> El {
    col().w_full().h(1.0).fill(ca(74, 133, 207, 0.25))
}

/// Heroicons (MIT) and the YARA mark, as the Vue app draws them.
pub mod icons {
    use rune::Icon;

    pub static LOGO: Icon = Icon::svg(
        "yara",
        r##"<svg viewBox="0 0 24 24" fill="none" stroke="#14f0ff" stroke-linecap="round" stroke-linejoin="round"><path d="M5 4H19M5 4 12 20.5M19 4 12 20.5" stroke-width="1" opacity="0.45"/><path d="M5 4 12 12.5 19 4M12 12.5V20.5" stroke-width="2.4"/><circle cx="5" cy="4" r="2" fill="#071936" stroke-width="1.6"/><circle cx="19" cy="4" r="2" fill="#071936" stroke-width="1.6"/><circle cx="12" cy="20.5" r="2" fill="#071936" stroke-width="1.6"/><circle cx="12" cy="12.5" r="1.7" fill="#14f0ff" stroke="none"/></svg>"##,
    );
    pub static MESSAGES: Icon = Icon::svg(
        "messages",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M20.25 8.511c.884.284 1.5 1.128 1.5 2.097v4.286c0 1.136-.847 2.1-1.98 2.193-.34.027-.68.052-1.02.072v3.091l-3-3c-1.354 0-2.694-.055-4.02-.163a2.115 2.115 0 0 1-.825-.242m9.345-8.334a2.126 2.126 0 0 0-.476-.095 48.64 48.64 0 0 0-8.048 0c-1.131.094-1.976 1.057-1.976 2.192v4.286c0 .837.46 1.58 1.155 1.951m9.345-8.334V6.637c0-1.621-1.152-3.026-2.760-3.235A48.455 48.455 0 0 0 11.25 3c-2.115 0-4.198.137-6.240.402-1.608.209-2.760 1.614-2.760 3.235v6.226c0 1.621 1.152 3.026 2.760 3.235.577.075 1.157.14 1.740.194V21l4.155-4.155"/></svg>"#,
    );
    pub static SETTINGS: Icon = Icon::svg(
        "settings",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M9.594 3.94c.09-.542.56-.94 1.11-.94h2.593c.55 0 1.02.398 1.11.94l.213 1.281c.063.374.313.686.645.87.074.04.147.083.22.127.325.196.72.257 1.075.124l1.217-.456a1.125 1.125 0 0 1 1.37.49l1.296 2.247a1.125 1.125 0 0 1-.26 1.431l-1.003.827c-.293.241-.438.613-.43.992a7.723 7.723 0 0 1 0 .255c-.008.378.137.75.43.991l1.004.827c.424.35.534.955.26 1.43l-1.298 2.247a1.125 1.125 0 0 1-1.369.491l-1.217-.456c-.355-.133-.75-.072-1.076.124a6.47 6.47 0 0 1-.22.128c-.331.183-.581.495-.644.869l-.213 1.281c-.09.543-.56.94-1.11.94h-2.594c-.55 0-1.019-.398-1.11-.94l-.213-1.281c-.062-.374-.312-.686-.644-.87a6.52 6.52 0 0 1-.22-.127c-.325-.196-.72-.257-1.076-.124l-1.217.456a1.125 1.125 0 0 1-1.369-.49l-1.297-2.247a1.125 1.125 0 0 1 .26-1.431l1.004-.827c.292-.24.437-.613.43-.991a6.932 6.932 0 0 1 0-.255c.007-.38-.138-.751-.43-.992l-1.004-.827a1.125 1.125 0 0 1-.26-1.43l1.297-2.247a1.125 1.125 0 0 1 1.37-.491l1.216.456c.356.133.751.072 1.076-.124.072-.044.146-.086.22-.128.332-.183.582-.495.644-.869l.214-1.28Z"/><path stroke-linecap="round" stroke-linejoin="round" d="M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z"/></svg>"#,
    );
    pub static INFO: Icon = Icon::svg(
        "info",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="m11.25 11.25.041-.02a.75.75 0 0 1 1.063.852l-.708 2.836a.75.75 0 0 0 1.063.853l.041-.021M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Zm-9-3.75h.008v.008H12V8.25Z"/></svg>"#,
    );
    pub static CLOSE: Icon = Icon::svg(
        "close",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M6 18 18 6M6 6l12 12"/></svg>"#,
    );
    pub static MORE: Icon = Icon::svg(
        "more",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M12 6.75a.75.75 0 1 1 0-1.5.75.75 0 0 1 0 1.5ZM12 12.75a.75.75 0 1 1 0-1.5.75.75 0 0 1 0 1.5ZM12 18.75a.75.75 0 1 1 0-1.5.75.75 0 0 1 0 1.5Z"/></svg>"#,
    );
    pub static POWER: Icon = Icon::svg(
        "power",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M5.636 5.636a9 9 0 1 0 12.728 0M12 3v9"/></svg>"#,
    );
    pub static GLOBE: Icon = Icon::svg(
        "globe",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M12 21a9.004 9.004 0 0 0 8.716-6.747M12 21a9.004 9.004 0 0 1-8.716-6.747M12 21c2.485 0 4.5-4.03 4.5-9S14.485 3 12 3m0 18c-2.485 0-4.5-4.03-4.5-9S9.515 3 12 3m0 0a8.997 8.997 0 0 1 7.843 4.582M12 3a8.997 8.997 0 0 0-7.843 4.582m15.686 0A11.953 11.953 0 0 1 12 10.5c-2.998 0-5.74-1.1-7.843-2.918m15.686 0A8.959 8.959 0 0 1 21 12c0 .778-.099 1.533-.284 2.253m0 0A17.919 17.919 0 0 1 12 16.5c-3.162 0-6.133-.815-8.716-2.247m0 0A9.015 9.015 0 0 1 3 12c0-1.605.42-3.113 1.157-4.418"/></svg>"#,
    );
    pub static CHECK: Icon = Icon::svg(
        "check",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="2" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="m4.5 12.75 6 6 9-13.5"/></svg>"#,
    );
}

/// The logo tile from the masthead and About page.
pub fn logo(size: f32) -> El {
    row()
        .size(size, size)
        .radius(size / 4.0)
        .center_y()
        .justify_center()
        .border(1.0, ca(73, 173, 255, 0.48))
        .fill(ca(7, 25, 54, 0.84))
        .shadow(0.0, 8.0, ca(20, 240, 255, 0.3))
        .label("YARA")
        .child(icon(&icons::LOGO, size * 0.72))
}
