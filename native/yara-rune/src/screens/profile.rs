//! Profile icon (`ProfileIconPage.vue`): pick colours and an MDI icon, saved to the daemon's config.
//! Colours only preview until an icon is chosen and confirmed, as in the web build.

use crate::controllers::{PROFILE, choose, entity, on, pick, submit, text as field};
use crate::rem::{self, tone};
use digitalrust_core::concept::{Fields, Value};
use crate::{Reply, Req, Ui, mdi};
use rune::{El, Link, Span, TextEdit, col, rich, row, text};
use rune_kit::Kit;
use serde_json::{Value as Json, json};

const FG: &str = "#6b7280";
const BG: &str = "#e5e7eb";
const MAX_ROWS: usize = 100;

/// Material base colours plus black and white, as the swatch grid offers them.
const SWATCHES: [&str; 21] = [
    "#f44336", "#e91e63", "#9c27b0", "#673ab7", "#3f51b5", "#2196f3", "#03a9f4", "#00bcd4", "#009688", "#4caf50", "#8bc34a",
    "#cddc39", "#ffeb3b", "#ffc107", "#ff9800", "#ff5722", "#795548", "#607d8b", "#9e9e9e", "#000000", "#ffffff",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Which {
    Bg,
    Fg,
}

impl Which {
    /// The name a gesture carries.
    fn slug(self) -> &'static str {
        match self {
            Which::Bg => "bg",
            Which::Fg => "fg",
        }
    }

    fn from_slug(t: &str) -> Option<Which> {
        match t {
            "bg" => Some(Which::Bg),
            "fg" => Some(Which::Fg),
            _ => None,
        }
    }
}

pub struct State {
    pub search: TextEdit,
    pub fg: TextEdit,
    pub bg: TextEdit,
    /// The colour whose swatch grid is open.
    pub picking: Option<Which>,
}

impl Default for State {
    fn default() -> Self {
        State { search: TextEdit::default(), fg: TextEdit::new(FG), bg: TextEdit::new(BG), picking: None }
    }
}

pub fn enter(s: &mut Ui) {
    s.load_config();
}

/// Saved colours (or the defaults) replace any unsaved preview whenever config changes.
pub fn config_changed(s: &mut Ui) {
    let pick = |k: &str, d: &str| s.cfg(k).as_str().filter(|v| !v.is_empty()).unwrap_or(d).to_owned();
    let (fg, bg) = (pick("lxmf_user_icon_foreground_colour", FG), pick("lxmf_user_icon_background_colour", BG));
    s.profile.fg = TextEdit::new(fg);
    s.profile.bg = TextEdit::new(bg);
}

/// `#rrggbb` (alpha dropped from `#rrggbbaa`, as the picker did), or None.
pub fn colour(e: &TextEdit) -> Option<String> {
    let t = e.text.trim();
    let t = if t.len() == 9 { &t[..7] } else { t };
    (t.len() == 7 && t.starts_with('#') && t[1..].bytes().all(|b| b.is_ascii_hexdigit())).then(|| t.to_owned())
}

/// Case-insensitive substring match, at most 100 names.
pub fn matches(search: &str) -> Vec<&'static str> {
    let q = search.to_lowercase();
    mdi::names().iter().copied().filter(|n| n.contains(&q)).take(MAX_ROWS).collect()
}

pub fn pick_colour(s: &mut Ui, which: Which, hex: &str) {
    *edit(s, which) = TextEdit::new(hex);
}

fn edit(s: &mut Ui, which: Which) -> &mut TextEdit {
    match which {
        Which::Bg => &mut s.profile.bg,
        Which::Fg => &mut s.profile.fg,
    }
}

/// Click on an icon row: check colours, confirm, then save all three.
pub fn choose_icon(s: &mut Ui, name: &str) {
    let Some(fg) = colour(&s.profile.fg) else { return s.alert("Please select an icon colour first") };
    let Some(bg) = colour(&s.profile.bg) else { return s.alert("Please select a background colour first") };
    let name = name.to_owned();
    s.confirm("Are you sure you want to set this as your profile icon?", move |s| save(s, json!(name), json!(fg), json!(bg)));
}

pub fn remove(s: &mut Ui) {
    s.confirm(
        "Are you sure you want to remove your profile icon? Anyone that has already received it will continue to see it until you send them a new icon.",
        |s| save(s, Json::Null, Json::Null, Json::Null),
    );
}

fn save(s: &mut Ui, name: Json, fg: Json, bg: Json) {
    let body = json!({ "config": { "lxmf_user_icon_name": name, "lxmf_user_icon_foreground_colour": fg, "lxmf_user_icon_background_colour": bg } });
    s.fetch(Req::patch("/api/v1/config", body), |s, r| match r {
        Reply::Ok(j) => s.set_config(j["config"].clone()),
        Reply::Refused(m) => s.alert(m),
        _ => s.alert("Failed to save config!"),
    });
}

fn bullet(e: El) -> El {
    row().w_full().gap(8.0).child(text("•").font(rem::body(14.0)).color(tone::muted())).child(col().grow(1.0).shrink().child(e))
}

fn intro() -> El {
    let (lead, link, tail) = ("You can ", "remove your icon", ", however it will still show for anyone that already received it.");
    let all = format!("{lead}{link}{tail}");
    let at = lead.len()..lead.len() + link.len();
    let mut span = Span::new(at.start, at.end).color(tone::accent());
    span.underline = Some(tone::accent());
    let remove_line = rich(all, vec![span]).font(rem::body(14.0)).color(tone::muted()).link(Link::new(at, "remove")).on_link(|s: &mut Ui, _: &str, _| choose(&PROFILE, "remove_icon", None)(s));
    rem::panel("profile-intro")
        .w_full()
        .gap(8.0)
        .child(rem::heading("Customise your Profile Icon"))
        .child(bullet(rem::muted("Personalise your profile with a custom coloured icon.")))
        .child(bullet(rem::muted("This icon will be sent in all of your outgoing messages.")))
        .child(bullet(rem::muted("When you send someone a message, they will see your new icon.")))
        .child(bullet(remove_line))
}

fn swatch(hex: &str, size: f32, name: String) -> El {
    let fill = rune::color::hex(hex).unwrap_or(rem::c("#000000"));
    row().size(size, size).radius(8.0).border(1.0, rem::ca(74, 133, 207, 0.6)).fill(fill).role("button").label(name).focusable(true).press_on_return()
}

fn colour_row(s: &Ui, k: &Kit, which: Which) -> El {
    let (title, word, e, f): (&str, &str, &TextEdit, fn(&mut Ui) -> &mut TextEdit) = match which {
        Which::Bg => ("Background Colour", "Background colour", &s.profile.bg, |s| &mut s.profile.bg),
        Which::Fg => ("Icon Colour", "Icon colour", &s.profile.fg, |s| &mut s.profile.fg),
    };
    let current = colour(e).unwrap_or_default();
    let open = s.profile.picking == Some(which);
    let trigger = swatch(&current, 36.0, format!("Choose {}", word.to_lowercase())).checked(open).on_press(pick(&PROFILE, "toggle_swatches", "which", which.slug()));
    let mut c = col().w_full().gap(10.0).px(12.0).py(10.0).child(
        row().w_full().gap(12.0).center_y().child(trigger).child(col().grow(1.0).shrink().gap(4.0).child(rem::label(title)).child(rem::input(k, e, &format!("{word} hex"), "#rrggbb", f))),
    );
    if open {
        let grid = SWATCHES.iter().map(|&h| {
            swatch(h, 28.0, format!("{word} {h}")).checked(current == h).on_press(submit(&PROFILE, "pick_colour", move |_: &Ui| {
                (None, Fields::from([("which".to_owned(), Value::text(which.slug())), ("hex".to_owned(), Value::text(h))]))
            }))
        });
        c = c.child(row().w_full().flex_wrap().gap(6.0).children(grid));
    }
    c
}

fn colours(s: &Ui, k: &Kit) -> El {
    rem::panel("profile-colours")
        .w_full()
        .gap(12.0)
        .child(rem::heading("Select your Colours"))
        .child(rem::card("profile-colours-card", false).padding(0.0).w_full().child(colour_row(s, k, Which::Bg)).child(rem::divider()).child(colour_row(s, k, Which::Fg)))
}

fn icons(s: &Ui, k: &Kit) -> El {
    let saved = s.cfg("lxmf_user_icon_name").as_str().unwrap_or_default();
    let (fg, bg) = (s.profile.fg.text.as_str(), s.profile.bg.text.as_str());
    let found = matches(&s.profile.search.text);
    let rows = found.iter().map(|&name| {
        let here = name == saved;
        let mut r = rem::card(&format!("icon-{name}"), here)
            .w_full()
            .padding(8.0)
            .role("button")
            .label(if here { format!("{name}, current icon") } else { name.to_owned() })
            .focusable(true)
            .press_on_return()
            .on_press(on(&PROFILE, "choose_icon", name))
            .child(row().gap(12.0).center_y().child(mdi::user_icon(Some(name), Some(fg), Some(bg))).child(text(name).font(rem::body(14.0)).color(tone::text())));
        if !here {
            r = r.hover_fill(rem::ca(16, 52, 98, 0.6));
        }
        r
    });
    let mut p = rem::panel("profile-icons")
        .w_full()
        .gap(8.0)
        .child(rem::heading("Select your Icon"))
        .child(rem::input(k, &s.profile.search, "Search icons", &format!("Search {} icons...", mdi::names().len()), |s: &mut Ui| &mut s.profile.search))
        .children(rows);
    if found.is_empty() {
        p = p.child(rem::note("No icons match your search.", tone::muted()));
    } else if found.len() == MAX_ROWS {
        p = p.child(rem::note("A maximum of 100 icons are shown.", tone::muted()));
    }
    p
}

pub fn view(s: &Ui, k: &Kit) -> El {
    let page = col().w_full().gap(12.0).child(intro()).child(colours(s, k)).child(icons(s, k));
    col().key("profile").w_full().scroll(rune::ScrollSpec { stick_bottom: false }).grow(1.0).shrink().child(page)
}

fn config(icon: Json, fg: Json, bg: Json) -> Reply {
    Reply::Ok(json!({ "config": { "display_name": "Anonymous Peer", "lxmf_address_hash": "39686bdd05146a8e2f1c3b4d5e6f7a8b",
        "lxmf_user_icon_name": icon, "lxmf_user_icon_foreground_colour": fg, "lxmf_user_icon_background_colour": bg } }))
}

/// No icon saved yet: default colours, first 100 icons.
pub fn scene_profile(s: &mut Ui) {
    s.go(crate::shell::Screen::ProfileIcon);
    s.answer("/api/v1/config", config(Json::Null, Json::Null, Json::Null));
}

/// A saved `alien-outline`, searched for "ALIEN" (case-insensitive), background swatches open.
pub fn scene_profile_search(s: &mut Ui) {
    s.go(crate::shell::Screen::ProfileIcon);
    s.answer("/api/v1/config", config(json!("alien-outline"), json!("#ffffff"), json!("#673ab7")));
    s.profile.search = TextEdit::new("ALIEN");
    s.profile.picking = Some(Which::Bg);
}

/// ProfileClient's actions: colour preview, choosing an icon, and removing it.
pub fn dispatch(s: &mut Ui, a: digitalrust_client_core::controller::Action) {
    let which = Which::from_slug(field(&a, "which"));
    match (a.name, which) {
        ("toggle_swatches", Some(w)) => s.profile.picking = if s.profile.picking == Some(w) { None } else { Some(w) },
        ("pick_colour", Some(w)) => pick_colour(s, w, field(&a, "hex")),
        ("choose_icon", _) => choose_icon(s, &entity(&a)),
        ("remove_icon", _) => remove(s),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Modal;
    use digitalrust_client_core::controller::Gesture;
    use digitalrust_core::id::Id;
    use rune::{Env, Runtime};

    fn ui() -> Ui {
        let mut s = Ui::new(None, crate::DEFAULT_DAEMON);
        while let Some((id, _)) = s.waiting().first().cloned() {
            s.land(id, Reply::Failed);
        }
        s
    }

    fn names(s: Ui) -> Vec<String> {
        let mut rt = Runtime::new(s, crate::view, (1280.0, 800.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        rt.accessibility_tree().nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(|l| l.to_string())).collect()
    }

    fn ok(s: &mut Ui) {
        match s.modal.take() {
            Some(Modal::Confirm(_, f)) => f(s),
            _ => panic!("expected a confirm"),
        }
    }

    #[test]
    fn search_is_case_insensitive_and_capped() {
        assert_eq!(matches("").len(), 100);
        assert!(matches("ALIEN").contains(&"alien-outline"));
        assert!(matches("zzzz-nothing").is_empty());
        // Names round-trip, so the old lossy `alpha-abox` is gone.
        assert!(matches("alpha-a-box").contains(&"alpha-a-box"));
    }

    #[test]
    fn colours_default_and_follow_config() {
        let mut s = ui();
        scene_profile(&mut s);
        assert_eq!((s.profile.fg.text.as_str(), s.profile.bg.text.as_str()), (FG, BG));
        let mut s = ui();
        scene_profile_search(&mut s);
        assert_eq!(colour(&s.profile.bg).as_deref(), Some("#673ab7"));
        assert_eq!(colour(&TextEdit::new("#AABBCCDD")).as_deref(), Some("#AABBCC"));
        assert_eq!(colour(&TextEdit::new("red")), None);
    }

    #[test]
    fn picking_previews_then_choosing_saves_all_three() {
        let mut s = ui();
        scene_profile(&mut s);
        pick(&PROFILE, "toggle_swatches", "which", "bg")(&mut s);
        assert_eq!(s.profile.picking, Some(Which::Bg));
        let draft = Fields::from([("which".to_owned(), Value::text("bg")), ("hex".to_owned(), Value::text("#2196f3"))]);
        s.gesture(&PROFILE, Gesture::Submit { action: "pick_colour", entity: None, draft });
        assert!(s.waiting().is_empty(), "picking a colour saves nothing");
        s.gesture(&PROFILE, Gesture::Choose { action: "choose_icon", entity: Some(Id::from_text("alien-outline".to_owned())) });
        ok(&mut s);
        let (_, req) = s.waiting().pop().unwrap();
        assert_eq!((req.method, req.path.as_str()), ("PATCH", "/api/v1/config"));
        assert_eq!(req.body.unwrap()["config"], json!({ "lxmf_user_icon_name": "alien-outline", "lxmf_user_icon_foreground_colour": FG, "lxmf_user_icon_background_colour": "#2196f3" }));
        s.answer("/api/v1/config", config(json!("alien-outline"), json!(FG), json!("#2196f3")));
        assert_eq!(s.cfg("lxmf_user_icon_name"), "alien-outline");
    }

    #[test]
    fn bad_colour_alerts_and_remove_sends_nulls() {
        let mut s = ui();
        scene_profile(&mut s);
        s.profile.fg = TextEdit::new("nope");
        s.gesture(&PROFILE, Gesture::Choose { action: "choose_icon", entity: None });
        assert!(s.modal.is_some() && s.waiting().is_empty(), "no icon, nothing sent");
        s.gesture(&PROFILE, Gesture::Choose { action: "choose_icon", entity: Some(Id::from_text("abacus".to_owned())) });
        assert!(matches!(&s.modal, Some(Modal::Alert(m)) if m == "Please select an icon colour first"));
        s.gesture(&PROFILE, Gesture::Choose { action: "remove_icon", entity: None });
        ok(&mut s);
        s.answer("/api/v1/config", Reply::Refused("bad".into()));
        assert!(matches!(&s.modal, Some(Modal::Alert(m)) if m == "bad"));
    }

    #[test]
    fn renders_rows_saved_highlight_and_swatches() {
        let mut s = ui();
        scene_profile_search(&mut s);
        let n = names(s);
        for want in ["Customise your Profile Icon", "remove your icon", "alien-outline, current icon", "Background colour #673ab7", "Choose background colour", "Search icons"] {
            assert!(n.iter().any(|l| l.contains(want)), "missing {want}: {n:?}");
        }
        let mut s = ui();
        scene_profile(&mut s);
        s.profile.search = TextEdit::new("zzzz");
        assert!(names(s).iter().any(|l| l == "No icons match your search."));
        let mut s = ui();
        scene_profile(&mut s);
        assert!(names(s).iter().any(|l| l == "A maximum of 100 icons are shown."));
    }

    #[test]
    fn clicking_the_colour_trigger_toggles_swatches() {
        let mut s = ui();
        scene_profile_search(&mut s);
        let mut rt = Runtime::new(s, crate::view, (1280.0, 800.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        let e = rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Choose background colour")).expect("swatch rendered");
        let [x, y, w, h] = e.rect;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(cx, cy);
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.last_action, Some(("ProfileClient", "toggle_swatches")));
        assert_eq!(rt.state.profile.picking, None, "the open grid closed");
    }
}
