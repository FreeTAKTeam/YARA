//! REM "Night ops" on Rune: the tokens and surfaces of `src/frontend/style.css` and `tailwind.config.js`,
//! so native screens look like the Vue ones. Controls stay keyboard reachable and named.

use rune::{Color, El, Family, Icon, LiveRegion, TextEdit, TextStyle, col, icon, row, text};
use rune_kit::{Kit, Menu, PaletteSeed, TextInput};

pub fn c(h: &str) -> Color {
    rune::color::hex(h).expect("valid hex")
}

pub fn ca(r: u8, g: u8, b: u8, a: f32) -> Color {
    c(&format!("#{r:02x}{g:02x}{b:02x}{:02x}", (a * 255.0).round() as u8))
}

/// The outdoor style: R3AKT UAS's HUD palette (`Hud` in r3akt-uas's Android app), black-green
/// with phosphor green, amber and red, made to read in the field. Body text is at least 7:1 on every
/// ground it sits on, red at least 4.5:1, and control borders at least 3:1.
pub mod hud {
    pub const SURFACE: &str = "#0A0F0B";
    /// `Hud.PLATE`'s colour, opaque: panels and fields.
    pub const RAISED: &str = "#040C08";
    pub const TEXT: &str = "#FFFFFF";
    /// White at about 75%: `Hud.DIM` (45%) is too faint for body text.
    pub const MUTED: &str = "#C2C5C3";
    pub const ACCENT: &str = "#3DFF7A";
    /// `Hud.INK_GO`: text on the green.
    pub const ON_ACCENT: &str = "#04140A";
    /// `Hud.GREEN_DIM` on the surface: control frames.
    pub const BORDER: &str = "#269348";
    /// `Hud.GREEN_LINE` on the surface: panel edges and dividers.
    pub const LINE: &str = "#1C6332";
    /// The green at 15% and 10%: a selected row or own message, and hover.
    pub const SELECTED: &str = "#12331C";
    pub const HOVER: &str = "#0F2516";
    /// The amber at 12%: behind a warning banner.
    pub const BANNER: &str = "#27220E";
    pub const SUCCESS: &str = "#3DFF7A";
    pub const WARNING: &str = "#FFB020";
    pub const FAILURE: &str = "#FF4A4A";
}

/// Which style the window draws: following the system, or one chosen in Settings.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Style {
    /// Outdoor while the system is light, Night ops while it is dark.
    #[default]
    System,
    Night,
    Outdoor,
}

impl Style {
    pub fn parse(s: &str) -> Option<Style> {
        match s.trim() {
            "system" => Some(Style::System),
            "night" => Some(Style::Night),
            "outdoor" => Some(Style::Outdoor),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Style::System => "system",
            Style::Night => "night",
            Style::Outdoor => "outdoor",
        }
    }

    /// Whether this style draws Outdoor, given the system's light/dark setting.
    pub fn outdoor(self, system_dark: bool) -> bool {
        match self {
            Style::System => !system_dark,
            Style::Night => false,
            Style::Outdoor => true,
        }
    }
}

/// The frosted-glass look of Night ops: on, off, or decided by the platform.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Glass {
    /// On, except on a Raspberry Pi or when the window draws on the CPU.
    #[default]
    Auto,
    On,
    Off,
}

impl Glass {
    pub fn parse(s: &str) -> Option<Glass> {
        match s.trim() {
            "auto" => Some(Glass::Auto),
            "on" => Some(Glass::On),
            "off" => Some(Glass::Off),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Glass::Auto => "auto",
            Glass::On => "on",
            Glass::Off => "off",
        }
    }

    /// Whether to draw glass on a platform that is weak (`weak`) or not.
    pub fn on(self, weak: bool) -> bool {
        match self {
            Glass::Auto => !weak,
            Glass::On => true,
            Glass::Off => false,
        }
    }
}

/// A platform where blurring costs too much: a Raspberry Pi, or Mesa's CPU renderer chosen for the
/// window (the Pi's start script does that; `WGPU_ADAPTER_NAME=llvmpipe`).
pub fn weak_platform() -> bool {
    static WEAK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WEAK.get_or_init(|| {
        let cpu = std::env::var("WGPU_ADAPTER_NAME").is_ok_and(|n| ["llvmpipe", "lavapipe", "swiftshader"].iter().any(|s| n.to_lowercase().contains(s)));
        let pi = std::fs::read_to_string("/proc/device-tree/model").is_ok_and(|m| m.contains("Raspberry Pi"));
        cpu || pi
    })
}

static GLASS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True while Night ops draws frosted glass (never outdoors: the HUD is opaque plates).
pub fn glass() -> bool {
    !outdoor() && GLASS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_glass(on: bool) {
    GLASS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// CSS `blur(16px)`, as YARA 1.x's `.rem-bar`.
const FROST: f32 = 16.0;
/// How much of a panel's fill stays with glass: panels and bars let 18% of the page through,
/// cards (which sit on panels) 9%.
const GLASS_ALPHA: f32 = 0.82;
const CARD_ALPHA: f32 = 0.91;

static OUTDOOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True while the outdoor HUD style is in use instead of REM Night ops.
pub fn outdoor() -> bool {
    OUTDOOR.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_outdoor(on: bool) {
    OUTDOOR.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The Night ops colour, or the HUD one outdoors.
fn pick(night: &str, day: &str) -> Color {
    c(if outdoor() { day } else { night })
}

/// Corner radius: REM's rounded panels, or the HUD's 3 px.
fn round(night: f32) -> f32 {
    if outdoor() { night.min(3.0) } else { night }
}

pub mod tone {
    use super::*;
    pub fn text() -> Color { pick("#def1ff", hud::TEXT) }
    pub fn strong() -> Color { pick("#f3fbff", hud::TEXT) }
    pub fn muted() -> Color { pick("#9cb3d6", hud::MUTED) }
    pub fn label() -> Color { pick("#8da7cd", hud::MUTED) }
    pub fn tab() -> Color { pick("#8ea5ca", hud::MUTED) }
    pub fn accent() -> Color { pick("#64beff", hud::ACCENT) }
    pub fn button() -> Color { pick("#8fdbff", hud::TEXT) }
    pub fn eyebrow() -> Color { pick("#38bdf8", hud::ACCENT) }
    pub fn on_cta() -> Color { pick("#032748", hud::ON_ACCENT) }
    pub fn ok() -> Color { pick("#8df3c1", hud::SUCCESS) }
    pub fn granted() -> Color { pick("#70f0a4", hud::SUCCESS) }
    pub fn warning() -> Color { pick("#ffd36e", hud::WARNING) }
    pub fn alert() -> Color { pick("#ff7a86", hud::FAILURE) }
    pub fn running() -> Color { pick("#6ac1ff", hud::SUCCESS) }
    pub fn mono() -> Color { pick("#afbed8", hud::MUTED) }
    /// A message on its way, the splash's "starting" dot.
    pub fn pending() -> Color { pick("#ffcf7b", hud::WARNING) }
    /// The IFAC network name in Settings.
    /// Text on the current tab or rail item.
    pub fn on_current() -> Color { pick("#03192f", hud::ON_ACCENT) }
    pub fn network() -> Color { pick("#c084fc", hud::TEXT) }
}

/// A control's border.
pub fn line() -> Color {
    if outdoor() { c(hud::BORDER) } else { ca(74, 133, 207, 0.45) }
}

/// Under the pointer on a Close button: the alert colour, faint.
pub fn alert_wash() -> Color {
    if outdoor() { ca(255, 74, 74, 0.3) } else { ca(255, 100, 117, 0.3) }
}

/// Fill under the pointer.
pub fn hover() -> Color {
    if outdoor() { c(hud::HOVER) } else { ca(16, 52, 98, 0.6) }
}

/// An opaque surface above the page: menus, placeholders.
pub fn raised() -> Color {
    if outdoor() { c(hud::RAISED) } else { c("#071a38") }
}

/// Track behind a progress bar or a pill.
pub fn track() -> Color {
    if outdoor() { c(hud::HOVER) } else { ca(9, 61, 108, 0.68) }
}

/// The primary-action fill: REM's cyan gradient, or the HUD's solid green.
pub fn cta(e: El, angle: f32) -> El {
    if outdoor() { e.fill(c(hud::ACCENT)) } else { e.linear_gradient(angle, [(0.0, c("#00a8ff")), (1.0, c("#14f0ff"))]) }
}

/// Border width: 1 px, or the HUD's 1.5 px frames.
fn bw() -> f32 {
    if outdoor() { 1.5 } else { 1.0 }
}

/// rune-kit's own controls (text inputs, selects) in the REM palette.
pub fn kit() -> Kit {
    let bg = pick("#06142F", hud::SURFACE);
    let mut k = Kit::from_palette(PaletteSeed { bg, fg: tone::text(), accent: tone::accent() });
    k.c.bg_contrast = tone::accent();
    k.c.text_contrast = tone::on_cta();
    k.c.icon_contrast = tone::on_cta();
    k.c.border_base = if outdoor() { c(hud::BORDER) } else { ca(75, 118, 185, 0.44) };
    k
}

/// A right-click menu, open at a window point. Build it with `menu_kit`: its outline and its fill,
/// a step brighter than `raised`, set it off from the dark cards it opens over.
pub fn context_menu(key: &str, label: &str, (x, y): (f32, f32)) -> Menu {
    Menu::new(key).label(label).open(true).at(x, y).surface_fill(pick("#0c3260", hud::SELECTED)).inner_border(1.5).padding(6.0)
}

/// The kit for `context_menu`: an accent outline and the cards' corners.
pub fn menu_kit() -> Kit {
    let mut k = kit();
    k.c.std_border = tone::accent();
    k.radius.md = round(14.0);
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
    let e = col().key("backdrop").w_full().h_full();
    if outdoor() {
        return e.fill(c(hud::SURFACE)).child(child);
    }
    let e = e.linear_gradient(170.0, [(0.0, c("#030914")), (0.44, c("#091632")), (1.0, c("#06142f"))]);
    if !glass() {
        return e.child(child);
    }
    // REM's page as YARA 1.x draws it: two blue glows and a 26 px grid, which the glass frosts.
    let glow = |at: [f32; 2], r: f32, a: f32, rgb: (u8, u8, u8)| col().w_full().h_full().radial_gradient(at, r, [(0.0, ca(rgb.0, rgb.1, rgb.2, a)), (1.0, ca(rgb.0, rgb.1, rgb.2, 0.0))]);
    let line = ca(34, 69, 115, 0.2);
    let rows = col().absolute(0.0, 0.0).w_full().h_full().gap(25.0).children((0..120).map(|_| col().w_full().h(1.0).fill(line)));
    let cols = row().absolute(0.0, 0.0).w_full().h_full().gap(25.0).children((0..200).map(|_| col().w(1.0).h_full().fill(line)));
    e.child(rows).child(cols).child(glow([0.85, 0.12], 760.0, 0.62, (35, 124, 255)).child(glow([0.08, 0.92], 620.0, 0.5, (10, 164, 255)).child(child)))
}

/// `.rem-panel`
pub fn panel(key: &str) -> El {
    let e = col().key(key).radius(round(16.0)).padding(14.0);
    if outdoor() {
        e.border(1.0, c(hud::LINE)).fill(c(hud::RAISED))
    } else {
        let a = if glass() { GLASS_ALPHA } else { 1.0 };
        let e = e.border(1.0, ca(74, 120, 193, 0.33)).linear_gradient(150.0, [(0.0, ca(9, 25, 55, 0.9 * a)), (1.0, ca(7, 16, 37, 0.92 * a))]);
        if glass() { e.backdrop_blur(FROST) } else { e }
    }
}

/// The conversation pane: a panel like the others (with glass, 18% see-through and frosted).
pub fn chat_frame(key: &str) -> El {
    panel(key).padding(0.0)
}

/// `.rem-card`, or `.rem-card-active` when `active`.
pub fn card(key: &str, active: bool) -> El {
    let e = col().key(key).radius(round(14.0)).padding(12.0);
    if outdoor() {
        return e.border(1.0, c(if active { hud::BORDER } else { hud::LINE })).fill(c(if active { hud::SELECTED } else { hud::RAISED }));
    }
    // Over a panel, REM's own card alphas; with glass a card shows 9% of the page instead.
    let a = |rem: f32| if glass() { CARD_ALPHA } else { rem };
    if active {
        e.border(1.0, ca(73, 173, 255, 0.7)).fill(ca(7, 47, 84, a(0.74))).shadow(0.0, 26.0, ca(33, 153, 255, 0.42))
    } else {
        e.border(1.0, ca(74, 133, 207, 0.38)).fill(ca(5, 20, 44, a(0.72)))
    }
}

/// `.rem-bar`
pub fn bar(key: &str) -> El {
    let e = row().key(key).radius(round(15.0));
    if outdoor() {
        e.border(1.0, c(hud::LINE)).fill(c(hud::RAISED))
    } else {
        let a = if glass() { GLASS_ALPHA } else { 1.0 };
        let e = e.border(1.0, ca(74, 137, 214, 0.28)).linear_gradient(135.0, [(0.0, ca(5, 21, 43, 0.88 * a)), (1.0, ca(3, 13, 33, 0.88 * a))]).shadow(18.0, 40.0, ca(1, 6, 19, 0.28));
        if glass() { e.backdrop_blur(FROST) } else { e }
    }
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
    let mut p = row().gap(6.0).px(12.0).py(4.0).radius(999.0).center_y().fill(track());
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
        .radius(round(if kind == Btn::Cta { 11.0 } else { 12.0 }))
        .role("button")
        .label(label_text)
        .focusable(enabled)
        .child(caps(label_text, 13.6, 700.0, 1.0).color(fg));
    b = match kind {
        Btn::Cta if outdoor() => cta(b, 110.0),
        Btn::Cta => cta(b, 110.0).shadow(0.0, 20.0, ca(20, 220, 255, 0.4)),
        Btn::Danger if outdoor() => b.border(1.5, c(hud::FAILURE)).fill(c(hud::RAISED)).hover_fill(hover()),
        _ => plain(b),
    };
    if enabled { b.press_on_return().on_press(f) } else { b.opacity(0.55).disabled(true) }
}

/// A plain control's face: REM's navy gradient, or a HUD plate in a green frame.
fn plain(e: El) -> El {
    if outdoor() {
        e.border(1.5, c(hud::BORDER)).fill(c(hud::RAISED)).hover_fill(hover())
    } else {
        e.border(1.0, ca(74, 133, 207, 0.45)).linear_gradient(180.0, [(0.0, ca(10, 35, 72, 0.88)), (1.0, ca(6, 24, 54, 0.92))]).hover_fill(ca(16, 52, 98, 0.95))
    }
}

/// An icon-only REM button; `name` is what a screen reader says.
pub fn icon_btn<S: 'static>(i: &'static Icon, name: &str, f: impl Fn(&mut S) + 'static) -> El {
    plain(row().size(36.0, 36.0).center_y().justify_center().radius(round(10.0)))
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .on_press(f)
        .child(icon(i, 18.0).color(tone::button()))
}

/// A rectangular icon button as tall as a REM button (the masthead's tools and window buttons):
/// `name` is what a screen reader says and the tooltip shown on hover.
pub fn tool_btn<S: 'static>(i: &'static Icon, name: &str, enabled: bool, f: impl Fn(&mut S) + 'static) -> El {
    let b = plain(row().min_h(44.0).w(56.0).center_y().justify_center().radius(round(12.0)))
        .role("button")
        .label(name)
        .help(name)
        .focusable(enabled)
        .child(icon(i, 20.0).color(tone::button()));
    if enabled { b.press_on_return().on_press(f) } else { b.opacity(0.55).disabled(true) }
}

/// A status tile the size of a tool button: a dot in `color`, named `name` for screen readers and
/// on hover. While `busy`, a halo around the dot pulses (data arriving).
pub fn status_tile(color: Color, name: &str, busy: bool) -> El {
    let mut dot = col().size(14.0, 14.0).radius(7.0).fill(color);
    if !outdoor() {
        dot = dot.shadow(0.0, 10.0, color.alpha(0.6));
    }
    let tile = plain(row().min_h(44.0).w(56.0).center_y().justify_center().radius(round(12.0)))
        .role("status")
        .label(name)
        .help(name)
        .hover_fill(c("#00000000"));
    if !busy {
        return tile.child(dot);
    }
    // A ring behind the dot that pulses; keyed, so it starts when data starts arriving. The tile
    // is 56 × 44 (with its border), the ring 30 × 30, centred.
    let ring = col()
        .key("mesh-pulse")
        .absolute(13.0, 7.0)
        .size(30.0, 30.0)
        .radius(15.0)
        .paint_order(-1)
        .fill(color.alpha(0.3))
        .border(1.5, color.alpha(0.75))
        .looping(rune::LoopSpec::opacity(0.8, 0.0, 0.1, 1.0));
    tile.child(ring).child(dot)
}

/// One segment of a REM tab bar (`.rem-tab-active` when current); `group` names the bar, so its
/// highlight glides between its segments.
pub fn tab<S: 'static>(group: &str, label_text: &str, current: bool, f: impl Fn(&mut S) + 'static) -> El {
    let r = round(10.0);
    let t = row()
        .grow(1.0)
        .h(40.0)
        .radius(r)
        .center_y()
        .justify_center()
        .role("tab")
        .label(label_text)
        .focusable(true)
        .press_on_return()
        .on_press(f)
        .child(caps(label_text, 13.6, 700.0, 1.0).color(if current { tone::on_current() } else { tone::tab() }));
    if current { current_face(t, group, r) } else { t.hover_fill(hover()) }
}

/// The current tab or rail item's highlight, behind its label: REM's blue gradient with a glow, or
/// the HUD's solid green. Items of one `group` share it, so it glides to the item picked.
pub fn current_face(e: El, group: &str, radius: f32) -> El {
    let face = col().absolute(0.0, 0.0).w_full().h_full().radius(radius).paint_order(-1).matched(format!("current-{group}"))
        // Short, because while it glides Rune draws it above the labels.
        .matched_motion(rune::Curve::tween(0.22, rune::Easing::EASE_OUT));
    let face = if outdoor() {
        face.fill(c(hud::ACCENT))
    } else {
        face.linear_gradient(180.0, [(0.0, c("#32baff")), (1.0, c("#1597ee"))]).shadow(0.0, 24.0, ca(50, 186, 255, 0.55))
    };
    e.child(face)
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
        .radius(round(12.0))
        .center_y()
        .border(bw(), if outdoor() { c(hud::WARNING) } else { ca(255, 211, 110, 0.45) })
        .fill(if outdoor() { c(hud::BANNER) } else { ca(66, 46, 9, 0.55) })
        .live_region(LiveRegion::Polite)
        .child(icon(&icons::INFO, 18.0).color(tone::warning()))
        .child(text(s).font(body(14.0)).color(tone::warning()).wrap())
}

/// A labelled value as the About page shows it: small caps label over a value.
pub fn field(name: &str, value: El) -> El {
    col().w_full().gap(4.0).px(12.0).py(10.0).child(label(name)).child(value)
}

pub fn divider() -> El {
    col().w_full().h(1.0).fill(if outdoor() { c(hud::LINE) } else { ca(74, 133, 207, 0.25) })
}

/// Heroicons (MIT) and the YARA mark, as the Vue app draws them.
pub mod icons {
    use rune::Icon;

    pub static LOGO: Icon = Icon::svg(
        "yara",
        r##"<svg viewBox="0 0 24 24" fill="none" stroke="#14f0ff" stroke-linecap="round" stroke-linejoin="round"><path d="M5 4H19M5 4 12 20.5M19 4 12 20.5" stroke-width="1" opacity="0.45"/><path d="M5 4 12 12.5 19 4M12 12.5V20.5" stroke-width="2.4"/><circle cx="5" cy="4" r="2" fill="#071936" stroke-width="1.6"/><circle cx="19" cy="4" r="2" fill="#071936" stroke-width="1.6"/><circle cx="12" cy="20.5" r="2" fill="#071936" stroke-width="1.6"/><circle cx="12" cy="12.5" r="1.7" fill="#14f0ff" stroke="none"/></svg>"##,
    );
    /// The mark in the HUD's green, on its black tile.
    pub static LOGO_HUD: Icon = Icon::svg(
        "yara-hud",
        r##"<svg viewBox="0 0 24 24" fill="none" stroke="#3DFF7A" stroke-linecap="round" stroke-linejoin="round"><path d="M5 4H19M5 4 12 20.5M19 4 12 20.5" stroke-width="1" opacity="0.45"/><path d="M5 4 12 12.5 19 4M12 12.5V20.5" stroke-width="2.4"/><circle cx="5" cy="4" r="2" fill="#0A0F0B" stroke-width="1.6"/><circle cx="19" cy="4" r="2" fill="#0A0F0B" stroke-width="1.6"/><circle cx="12" cy="20.5" r="2" fill="#0A0F0B" stroke-width="1.6"/><circle cx="12" cy="12.5" r="1.7" fill="#3DFF7A" stroke="none"/></svg>"##,
    );
    /// Heroicons `hashtag` (outline), as the rail's other items: the Topics tab.
    pub static TOPICS: Icon = Icon::svg(
        "topics",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M5.25 8.25h15m-16.5 7.5h15m-1.8-13.5-3.6 19.5m-2.1-19.5-3.6 19.5"/></svg>"#,
    );
    pub static MESSAGES: Icon = Icon::svg(
        "messages",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M20.25 8.511c.884.284 1.5 1.128 1.5 2.097v4.286c0 1.136-.847 2.1-1.98 2.193-.34.027-.68.052-1.02.072v3.091l-3-3c-1.354 0-2.694-.055-4.02-.163a2.115 2.115 0 0 1-.825-.242m9.345-8.334a2.126 2.126 0 0 0-.476-.095 48.64 48.64 0 0 0-8.048 0c-1.131.094-1.976 1.057-1.976 2.192v4.286c0 .837.46 1.58 1.155 1.951m9.345-8.334V6.637c0-1.621-1.152-3.026-2.760-3.235A48.455 48.455 0 0 0 11.25 3c-2.115 0-4.198.137-6.240.402-1.608.209-2.760 1.614-2.760 3.235v6.226c0 1.621 1.152 3.026 2.760 3.235.577.075 1.157.14 1.740.194V21l4.155-4.155"/></svg>"#,
    );
    pub static SETTINGS: Icon = Icon::svg(
        "settings",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M9.594 3.94c.09-.542.56-.94 1.11-.94h2.593c.55 0 1.02.398 1.11.94l.213 1.281c.063.374.313.686.645.87.074.04.147.083.22.127.325.196.72.257 1.075.124l1.217-.456a1.125 1.125 0 0 1 1.37.49l1.296 2.247a1.125 1.125 0 0 1-.26 1.431l-1.003.827c-.293.241-.438.613-.43.992a7.723 7.723 0 0 1 0 .255c-.008.378.137.75.43.991l1.004.827c.424.35.534.955.26 1.43l-1.298 2.247a1.125 1.125 0 0 1-1.369.491l-1.217-.456c-.355-.133-.75-.072-1.076.124a6.47 6.47 0 0 1-.22.128c-.331.183-.581.495-.644.869l-.213 1.281c-.09.543-.56.94-1.11.94h-2.594c-.55 0-1.019-.398-1.11-.94l-.213-1.281c-.062-.374-.312-.686-.644-.87a6.52 6.52 0 0 1-.22-.127c-.325-.196-.72-.257-1.076-.124l-1.217.456a1.125 1.125 0 0 1-1.369-.49l-1.297-2.247a1.125 1.125 0 0 1 .26-1.431l1.004-.827c.292-.24.437-.613.43-.991a6.932 6.932 0 0 1 0-.255c.007-.38-.138-.751-.43-.992l-1.004-.827a1.125 1.125 0 0 1-.26-1.43l1.297-2.247a1.125 1.125 0 0 1 1.37-.491l1.216.456c.356.133.751.072 1.076-.124.072-.044.146-.086.22-.128.332-.183.582-.495.644-.869l.214-1.28Z"/><path stroke-linecap="round" stroke-linejoin="round" d="M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z"/></svg>"#,
    );
    /// Heroicons' share: nodes and links, for the mesh network view.
    pub static NETWORK: Icon = Icon::svg(
        "network",
        r#"<svg viewBox="0 0 24 24" fill="none" stroke-width="1.5" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" d="M7.217 10.907a2.25 2.25 0 1 0 0 2.186m0-2.186c.18.324.283.696.283 1.093s-.103.77-.283 1.093m0-2.186 9.566-5.314m-9.566 7.5 9.566 5.314m0 0a2.25 2.25 0 1 0 3.935 2.186 2.25 2.25 0 0 0-3.935-2.186Zm0-12.814a2.25 2.25 0 1 0 3.933-2.185 2.25 2.25 0 0 0-3.933 2.185Z"/></svg>"#,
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
        .border(1.0, if outdoor() { c(hud::BORDER) } else { ca(73, 173, 255, 0.48) })
        .fill(if outdoor() { c(hud::SURFACE) } else { ca(7, 25, 54, 0.84) })
        .shadow(0.0, 8.0, if outdoor() { ca(0, 0, 0, 0.0) } else { ca(20, 240, 255, 0.3) })
        .label("YARA")
        .child(icon(if outdoor() { &icons::LOGO_HUD } else { &icons::LOGO }, size * 0.72))
}

#[cfg(test)]
mod tests {
    use super::hud::*;

    fn lum(hex: &str) -> f64 {
        let v = u32::from_str_radix(&hex[1..7], 16).unwrap();
        let ch = |s: u32| {
            let c = f64::from((v >> s) & 0xff) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn glass_is_off_on_weak_platforms_only_in_auto() {
        use super::Glass;
        assert!(Glass::Auto.on(false) && !Glass::Auto.on(true));
        assert!(Glass::On.on(true) && !Glass::Off.on(false));
        for g in [Glass::Auto, Glass::On, Glass::Off] {
            assert_eq!(Glass::parse(g.slug()), Some(g));
        }
    }

    #[test]
    fn style_follows_the_system_only_when_asked() {
        use super::Style;
        assert!(Style::System.outdoor(false) && !Style::System.outdoor(true));
        assert!(!Style::Night.outdoor(false) && Style::Outdoor.outdoor(true));
        for st in [Style::System, Style::Night, Style::Outdoor] {
            assert_eq!(Style::parse(st.slug()), Some(st));
        }
        assert_eq!(Style::parse("garbage"), None);
    }

    #[test]
    fn outdoor_text_and_frames_meet_their_contrast_floors() {
        for ground in [SURFACE, RAISED, HOVER, SELECTED, BANNER] {
            for fg in [TEXT, MUTED, ACCENT, WARNING] {
                assert!(contrast(fg, ground) >= 7.0, "{fg} on {ground}: {:.2}", contrast(fg, ground));
            }
        }
        for ground in [SURFACE, RAISED, HOVER] {
            assert!(contrast(FAILURE, ground) >= 4.5, "red on {ground}: {:.2}", contrast(FAILURE, ground));
            assert!(contrast(BORDER, ground) >= 3.0, "frame on {ground}: {:.2}", contrast(BORDER, ground));
        }
        assert!(contrast(ON_ACCENT, ACCENT) >= 7.0, "text on the green");
    }
}
