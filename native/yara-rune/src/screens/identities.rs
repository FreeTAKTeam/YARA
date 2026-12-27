//! Manage identities (YARA 1.x's identity manager, `electron/identity-manager.js`): pick the profile
//! the next start uses, or import an identity (a file or pasted text) or MeshChat folder into a new
//! profile. Each profile keeps its own identity, messages and settings; "Restart Now" applies the
//! choice. "Export all data" and "Import backup" move every profile to another YARA (`backup`).

use crate::controllers::{IDENTITIES, choose, on, pick, text as field};
use crate::profiles::{self, Exported};
use crate::{backup, columba, local};
use crate::rem::{self, Btn, tone};
use crate::Ui;
use digitalrust_client_core::controller::Action;
use rune::{El, col, row, text};
use rune_kit::{Dialog, Kit};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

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
    pub pending: Option<Pending>,
    /// A backup being written or read on its own thread.
    pub job: Option<Job>,
}

pub struct Pending {
    key: Vec<u8>,
    /// The file it came from (MeshChat's history is looked for beside it); None when pasted.
    file: Option<PathBuf>,
}

type Then = Box<dyn FnOnce(&mut Ui, Result<(), String>)>;

pub struct Job {
    pub what: &'static str,
    done: Receiver<Result<(), String>>,
    then: Then,
}

/// Runs `work` on its own thread, then `then` with its result on the UI thread.
pub fn run(s: &mut Ui, what: &'static str, work: impl FnOnce() -> Result<(), String> + Send + 'static, then: impl FnOnce(&mut Ui, Result<(), String>) + 'static) {
    let (tx, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(work()));
    s.ids.job = Some(Job { what, done, then: Box::new(then) });
}

pub fn tick(s: &mut Ui) {
    let r = match s.ids.job.as_ref().map(|j| j.done.try_recv()) {
        None | Some(Err(TryRecvError::Empty)) => return,
        Some(Ok(r)) => r,
        Some(Err(TryRecvError::Disconnected)) => Err("It stopped unexpectedly.".into()),
    };
    if let Some(j) = s.ids.job.take() {
        (j.then)(s, r);
    }
}

/// An identity read from a file or pasted: offered for import, after its password if it has one.
fn offer(s: &mut Ui, data: &[u8], file: Option<PathBuf>) {
    s.ids.error = None;
    match profiles::parse(data) {
        Ok(Exported::Key(key)) => s.ids.pending = Some(Pending { key, file }),
        Ok(Exported::Locked(blob)) => s.prompt_secret("Password of this Columba identity", move |s, password| match columba::unlock_identity(&blob, &password) {
            Ok(key) => s.ids.pending = Some(Pending { key, file: file.clone() }),
            Err(e) => s.ids.error = Some(e),
        }),
        Err(e) => s.ids.error = Some(e),
    }
}

/// The daemon is stopped while its database is copied, then started again.
fn export_all(s: &mut Ui) {
    if s.ids.next != s.ids.running {
        s.ids.error = Some("Restart YARA to use the selected profile before exporting.".into());
        return;
    }
    let Some(daemon) = local::bundled().filter(|_| s.managed) else {
        s.ids.error = Some("YARA can only export its data while it runs its own daemon. Close any other YARA or daemon, then start YARA again.".into());
        return;
    };
    s.ask_save("Export all YARA data", &format!("yara-backup-{}.zip", chrono::Local::now().format("%Y-%m-%d")), move |s, to| {
        local::stop();
        let file = to.clone();
        run(s, "Exporting. YARA is offline until it is done…", move || backup::export(&profiles::root(), &file), move |s, r| {
            let started = local::start(&daemon, &s.address, s.announce_started * 3600);
            s.managed = started.is_ok();
            s.alert(match (r, started) {
                (_, Err(e)) => format!("The daemon did not start again after the export: {e}"),
                (Err(e), _) => format!("The export failed: {e}"),
                (Ok(()), _) => format!("Saved to {}.\nThis file holds your private keys and messages, and it is not encrypted: keep it secret.", to.display()),
            });
        });
    });
}

fn import_all(s: &mut Ui) {
    s.ask_open("Import a YARA backup", &[("YARA backup", &["zip"])], false, |s, picked| {
        let Some(from) = picked.into_iter().next() else { return };
        s.ids.error = None;
        run(s, "Importing the backup…", move || backup::unpack(&profiles::root(), &from), |s, r| {
            let root = profiles::root();
            match r.and_then(|()| backup::adopt(&root)) {
                Ok(msg) => {
                    super::messages::config_changed(s);
                    s.topics.names.clear();
                    super::topics::config_changed(s);
                    load(s);
                    s.alert(msg);
                }
                Err(e) => s.ids.error = Some(e),
            }
        });
    });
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
            fn then(s: &mut Ui, source: Result<PathBuf, String>) {
                match source.and_then(|p| profiles::small_file(&p).map(|d| (d, p))) {
                    Ok((data, p)) => offer(s, &data, Some(p)),
                    Err(e) => s.ids.error = Some(e),
                }
            }
            match field(&a, "from") {
                "folder" => s.ask_folder("Choose MeshChat storage folder", |s, p| then(s, profiles::meshchat_identity(&p))),
                "text" => s.prompt_secret("Paste the identity key (Base32, Base64 or hex)", |s, t| offer(s, t.as_bytes(), None)),
                _ => s.ask_open("Choose Reticulum private identity file", &[], false, |s, paths| {
                    if let Some(p) = paths.into_iter().next() {
                        then(s, Ok(p));
                    }
                }),
            }
        }
        "confirm_import" => {
            let Some(p) = s.ids.pending.take() else { return };
            let replace = field(&a, "as") == "replace";
            match profiles::import(&profiles::root(), &p.key, p.file.as_deref(), replace) {
                Ok(msg) => {
                    load(s);
                    s.alert(msg);
                }
                Err(e) => s.ids.error = Some(e),
            }
        }
        "cancel_import" => s.ids.pending = None,
        "export_all" => export_all(s),
        "import_all" => import_all(s),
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
    // Not during an export: it starts the daemon again on the profile chosen here.
    if r.id != s.ids.next && s.ids.job.is_none() {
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
    if let Some(j) = &s.ids.job {
        body = body.child(rem::note(j.what, tone::warning()));
    } else if let Some(p) = &s.ids.pending {
        body = body.child(
            rem::card("import-choice", false)
                .w_full()
                .gap(8.0)
                .child(rem::strong("How do you want to use this identity?"))
                .child(text(p.file.as_ref().map_or("Pasted identity key".into(), |f| f.display().to_string())).font(rem::mono(12.0)).color(tone::mono()).wrap())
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
                .child(rem::btn("Paste identity key…", Btn::Plain, true, pick(&IDENTITIES, "import", "from", "text")))
                .child(rem::btn("Import MeshChat folder…", Btn::Plain, true, pick(&IDENTITIES, "import", "from", "folder"))),
        );
        body = body.child(
            rem::card("all-data", false)
                .w_full()
                .gap(8.0)
                .child(rem::strong("All YARA data"))
                .child(rem::muted("Every profile with its private key, messages and settings, and your contacts, in one file for another YARA. Importing adds the backup's profiles and keeps the ones here."))
                .child(
                    row()
                        .gap(8.0)
                        .child(rem::btn("Export all data…", Btn::Plain, true, choose(&IDENTITIES, "export_all", None)))
                        .child(rem::btn("Import backup…", Btn::Plain, true, choose(&IDENTITIES, "import_all", None))),
                ),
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
