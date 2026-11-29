//! Manage identities (YARA 1.x's identity manager, `electron/identity-manager.js`): pick the profile
//! the next start uses, or import an identity file or MeshChat folder into a new profile. Each
//! profile keeps its own identity, messages and settings; "Restart Now" applies the choice.

use crate::controllers::{IDENTITIES, choose, on, pick, text as field};
use crate::profiles;
use crate::rem::{self, Btn, tone};
use crate::Ui;
use digitalrust_client_core::controller::Action;
use rune::{El, col, row, text};
use rune_kit::{Dialog, Kit};

pub struct Row {
    pub id: String,
    pub address: String,
    pub backup: bool,
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub rows: Vec<Row>,
    /// The profile the next start uses (from the registry), and the one running now.
    pub next: String,
    pub running: String,
    pub error: Option<String>,
    /// An identity picked for import, waiting for "separate profile" or "replace".
    pub pending: Option<std::path::PathBuf>,
}

/// Reads the registry and each profile's LXMF address (the importer, read only).
fn load(s: &mut Ui) {
    let root = profiles::root();
    let st = &mut s.ids;
    st.error = None;
    match profiles::read(&root) {
        Ok(r) => {
            st.next = r.active;
            st.rows = r
                .profiles
                .into_iter()
                .map(|p| Row { address: profiles::address(&profiles::dir(&root, &p.id).join("identity")).unwrap_or_else(|_| "unavailable".into()), id: p.id, backup: p.backup })
                .collect();
        }
        Err(e) => {
            st.rows.clear();
            st.error = Some(e);
        }
    }
}

pub fn dispatch(s: &mut Ui, a: Action) {
    match a.name {
        "open" => {
            s.ids.open = true;
            s.ids.pending = None;
            load(s);
        }
        "close" => s.ids.open = false,
        "use_profile" => {
            let id = crate::controllers::entity(&a);
            match profiles::select(&profiles::root(), &id) {
                Ok(()) => load(s),
                Err(e) => s.ids.error = Some(e),
            }
        }
        "import" => {
            let folder = field(&a, "from") == "folder";
            let then = move |s: &mut Ui, picked: std::path::PathBuf| {
                let source = if folder { profiles::meshchat_identity(&picked) } else { Ok(picked) };
                match source {
                    Ok(p) => s.ids.pending = Some(p),
                    Err(e) => s.ids.error = Some(e),
                }
            };
            if folder {
                s.ask_folder("Choose MeshChat storage folder", then);
            } else {
                s.ask_open("Choose Reticulum private identity file", &[], false, move |s, paths| {
                    if let Some(p) = paths.into_iter().next() {
                        then(s, p);
                    }
                });
            }
        }
        "confirm_import" => {
            let Some(source) = s.ids.pending.take() else { return };
            let replace = field(&a, "as") == "replace";
            match profiles::import(&profiles::root(), &source, replace) {
                Ok(msg) => {
                    load(s);
                    s.alert(msg);
                }
                Err(e) => s.ids.error = Some(e),
            }
        }
        "cancel_import" => s.ids.pending = None,
        _ => {}
    }
}

fn profile_row(s: &Ui, i: usize, r: &Row) -> El {
    let mut tags = Vec::new();
    if r.id == s.ids.running {
        tags.push("running now");
    }
    if r.id == s.ids.next {
        tags.push("next start");
    }
    if r.backup {
        tags.push("backup");
    }
    let mut line = row().w_full().gap(10.0).center_y().px(12.0).py(8.0).child(
        col()
            .grow(1.0)
            .shrink()
            .gap(2.0)
            .child(text(format!("Profile {}", i + 1)).font(rem::ui(15.0, 700.0)).color(tone::strong()))
            .child(text(r.address.clone()).font(rem::mono(12.0)).color(tone::mono()).wrap())
            .child(rem::muted(tags.join(" · "))),
    );
    if r.id != s.ids.next {
        line = line.child(rem::btn("Use", Btn::Plain, true, on(&IDENTITIES, "use_profile", r.id.clone())));
    }
    line
}

pub fn overlay(s: &Ui, k: &Kit, layer: &mut Vec<El>) {
    if !s.ids.open {
        return;
    }
    let mut body = col().w_full().gap(12.0).padding(16.0).child(rem::muted("Each profile keeps its own identity, messages and settings."));
    if let Some(e) = &s.ids.error {
        body = body.child(rem::note(e.clone(), tone::alert()));
    }
    let mut list = rem::card("profiles", false).padding(0.0).w_full();
    for (i, r) in s.ids.rows.iter().enumerate() {
        if i > 0 {
            list = list.child(rem::divider());
        }
        list = list.child(profile_row(s, i, r));
    }
    body = body.child(list);
    if let Some(p) = &s.ids.pending {
        body = body.child(
            rem::card("import-choice", false)
                .w_full()
                .gap(8.0)
                .child(rem::strong("How do you want to use this identity?"))
                .child(text(p.display().to_string()).font(rem::mono(12.0)).color(tone::mono()).wrap())
                .child(rem::muted("A separate profile keeps each identity, messages and settings apart. Replacing makes the imported profile the one YARA starts with and keeps the current profile as a backup you can choose again. Close MeshChat first."))
                .child(
                    row()
                        .gap(8.0)
                        .child(rem::btn("Cancel", Btn::Plain, true, choose(&IDENTITIES, "cancel_import", None)))
                        .child(rem::btn("Use as separate profile", Btn::Cta, true, pick(&IDENTITIES, "confirm_import", "as", "separate")))
                        .child(rem::btn("Replace current profile", Btn::Danger, true, pick(&IDENTITIES, "confirm_import", "as", "replace"))),
                ),
        );
    } else {
        body = body.child(
            row()
                .gap(8.0)
                .child(rem::btn("Import identity file…", Btn::Plain, true, pick(&IDENTITIES, "import", "from", "file")))
                .child(rem::btn("Import MeshChat folder…", Btn::Plain, true, pick(&IDENTITIES, "import", "from", "folder"))),
        );
    }
    let changed = s.ids.next != s.ids.running;
    let mut foot = row().w_full().gap(8.0).center_y();
    if changed {
        foot = foot.child(text("Restart YARA to use the selected profile.").font(rem::body(13.5)).color(tone::warning()).grow(1.0).shrink().wrap());
        if s.managed {
            foot = foot.child(rem::btn("Restart Now", Btn::Cta, true, choose(&crate::controllers::SHELL, "restart", None)));
        }
    } else {
        foot = foot.child(col().grow(1.0));
    }
    body = body.child(foot.child(rem::btn("Close", Btn::Plain, true, choose(&IDENTITIES, "close", None))));
    Dialog::new("identities", "Manage identities").open(true).fit().width(640.0).on_close(choose(&IDENTITIES, "close", None)).child(body).build(k, layer);
}
