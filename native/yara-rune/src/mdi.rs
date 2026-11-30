//! Material Design Icons by name (`@mdi/js` 7.4.47, Pictogrammers Free License), as MeshChat's
//! `lxmf_user_icon.icon_name` names them, drawn as one filled path in a 24-unit box.

use rune::{Color, El, Icon, icon, row};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static TABLE: &str = include_str!("../assets/mdi.tsv");

/// Every icon name, in the package's order.
pub fn names() -> &'static [&'static str] {
    static N: OnceLock<Vec<&'static str>> = OnceLock::new();
    N.get_or_init(|| TABLE.lines().filter_map(|l| l.split_once('\t').map(|(n, _)| n)).collect())
}

fn path(name: &str) -> Option<&'static str> {
    static P: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    P.get_or_init(|| TABLE.lines().filter_map(|l| l.split_once('\t')).collect()).get(name).copied()
}

/// The icon `name`, or `progress-question` for a name this table does not know (as the web build does).
pub fn get(name: &str) -> &'static Icon {
    static CACHE: OnceLock<Mutex<HashMap<String, &'static Icon>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = cache.get(name) {
        return i;
    }
    let d = path(name).or_else(|| path("progress-question")).unwrap_or("");
    // shortcut: each distinct icon is leaked once (Rune needs &'static); bounded by the 7447 names.
    let body: &'static str = Box::leak(format!(r#"<svg viewBox="0 0 24 24"><path fill="currentColor" d="{d}"/></svg>"#).into_boxed_str());
    let i: &'static Icon = Box::leak(Box::new(Icon::svg("mdi", body)));
    cache.insert(name.to_owned(), i);
    i
}

fn hex(h: &str) -> Option<Color> {
    rune::color::hex(h)
}

/// `LxmfUserIcon` as the current style draws it: the peer's own colours in Night ops; outdoors,
/// the same glyph in the HUD's green on a dark tile, so no tile stays blue or bright.
pub fn user_icon(name: Option<&str>, fg: Option<&str>, bg: Option<&str>) -> El {
    if crate::rem::outdoor() {
        let i = get(name.filter(|n| !n.is_empty()).unwrap_or("account-outline"));
        return row().padding(8.0).radius(3.0).border(1.0, crate::rem::c(crate::rem::hud::BORDER)).fill(crate::rem::c(crate::rem::hud::SELECTED)).child(icon(i, 24.0).color(crate::rem::c(crate::rem::hud::ACCENT)));
    }
    chosen_icon(name, fg, bg)
}

/// The tile in the colours a peer chose (or the grey `account-outline` fallback), whatever the
/// style: the profile icon editor previews these.
pub fn chosen_icon(name: Option<&str>, fg: Option<&str>, bg: Option<&str>) -> El {
    let (i, fg, bg) = match name.filter(|n| !n.is_empty()) {
        Some(n) => (get(n), fg.and_then(hex).unwrap_or(rune::color::hex("#6b7280").unwrap()), bg.and_then(hex).unwrap_or(rune::color::hex("#e5e7eb").unwrap())),
        None => (get("account-outline"), rune::color::hex("#9ca3af").unwrap(), rune::color::hex("#1d3560").unwrap()),
    };
    row().padding(8.0).radius(6.0).fill(bg).child(icon(i, 24.0).color(fg))
}

/// A round badge `d` wide for a JSON `lxmf_user_icon`, or None when the peer chose no icon:
/// the mesh view draws it in place of the plain star.
pub fn badge(j: &serde_json::Value, d: f32) -> Option<El> {
    let name = j["icon_name"].as_str().filter(|n| !n.is_empty())?;
    let (fg, bg) = if crate::rem::outdoor() {
        (crate::rem::c(crate::rem::hud::ACCENT), crate::rem::c(crate::rem::hud::SELECTED))
    } else {
        (j["foreground_colour"].as_str().and_then(hex).unwrap_or(rune::color::hex("#6b7280").unwrap()), j["background_colour"].as_str().and_then(hex).unwrap_or(rune::color::hex("#e5e7eb").unwrap()))
    };
    Some(row().size(d, d).radius(d / 2.0).center().fill(bg).child(icon(get(name), d * 0.7).color(fg)).a11y_hidden())
}

/// The tile for a JSON `lxmf_user_icon` object (`{icon_name, foreground_colour, background_colour}`) or null.
pub fn from_json(j: &serde_json::Value) -> El {
    user_icon(j["icon_name"].as_str(), j["foreground_colour"].as_str(), j["background_colour"].as_str())
}
