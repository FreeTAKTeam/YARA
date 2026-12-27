//! The first start: one screen that has already looked where other clients keep an identity and chosen
//! the best match, so "Start YARA" is usually the only press. It shows only when the YARA folder holds
//! no identity yet; the daemon starts when it is done. Every source is only read.

use crate::controllers::{WELCOME, choose, entity, on};
use crate::profiles::{self, Exported};
use crate::rem::{self, Btn, tone};
use crate::{Ui, backup, columba, local};
use digitalrust_client_core::controller::Action;
use rune::{El, ScrollSpec, col, row, text};
use rune_kit::{Kit, RadioGroup, RadioItem};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    /// A backup from "Export all data".
    Backup(PathBuf),
    /// The YARA folder in the home folder, for a portable YARA with its own.
    Yara(PathBuf),
    /// An identity file, with MeshChat's history if it is beside it.
    File(PathBuf),
    Key(Vec<u8>),
    New,
}

pub struct Found {
    pub name: String,
    pub source: Source,
    pub brings: &'static str,
    /// The LXMF address, where it can be read.
    pub address: String,
}

pub struct State {
    pub found: Vec<Found>,
    pub chosen: usize,
    pub error: Option<String>,
}

const EVERYTHING: &str = "Identities, messages, contacts and settings";
const WITH_MESSAGES: &str = "Identity and messages";
const IDENTITY: &str = "Identity only";

/// The browser's download folder: the desktop's own setting on Linux, else `~/Downloads`.
fn downloads(home: &Path) -> PathBuf {
    let dirs = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    let set = dirs.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")).map(|v| v.trim_matches('"').to_owned());
    match set {
        Some(d) => d.strip_prefix("$HOME/").map_or_else(|| PathBuf::from(&d), |rest| home.join(rest)),
        None => home.join("Downloads"),
    }
}

/// The newest `yara-backup-*.zip` (the name "Export all data" gives) in `dirs`.
fn newest_backup(dirs: &[PathBuf]) -> Option<PathBuf> {
    let files = dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten();
    let backups = files.filter(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        n.starts_with("yara-backup-") && n.ends_with(".zip")
    });
    backups.filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).max().map(|(_, p)| p)
}

/// What this machine has to start from, best first; always ends with a new identity. `beside` is the
/// folder of a portable YARA.
pub fn found(home: &Path, root: &Path, beside: Option<&Path>) -> Vec<Found> {
    let mut list = Vec::new();
    let mut add = |name: String, source, brings| list.push(Found { name, source, brings, address: String::new() });
    let dirs: Vec<PathBuf> = beside.map(Path::to_owned).into_iter().chain([downloads(home)]).collect();
    if let Some(p) = newest_backup(&dirs) {
        add(format!("YARA backup {}", p.file_name().unwrap_or_default().to_string_lossy()), Source::Backup(p), EVERYTHING);
    }
    let mut keys = Vec::new();
    let yara = home.join(".yara");
    if yara != root
        && let Ok(r) = profiles::read(&yara)
        && let Ok(k) = profiles::key(&profiles::dir(&yara, &r.active).join("identity"))
    {
        keys.push(k);
        add("YARA on this computer".into(), Source::Yara(yara), EVERYTHING);
    }
    for (name, brings, files) in [
        ("MeshChat", WITH_MESSAGES, &[".reticulum-meshchat/identity", "storage/identity", ".reticulum/identity", ".reticulum/storage/identity"][..]),
        ("Sideband", IDENTITY, &[".config/sideband/app_storage/primary_identity"]),
        ("Nomad Network", IDENTITY, &[".nomadnetwork/storage/identity", ".config/nomadnetwork/storage/identity"]),
        ("lxmd", IDENTITY, &[".lxmd/identity", ".config/lxmd/identity"]),
    ] {
        for f in files {
            let p = home.join(f);
            // Not a key, or one already listed from a source that brings more.
            if let Ok(k) = profiles::key(&p)
                && !keys.contains(&k)
            {
                keys.push(k);
                add(name.into(), Source::File(p), brings);
            }
        }
    }
    add("Start new".into(), Source::New, "A new identity");
    list
}

/// Looks on this machine, for a first start.
pub fn open(s: &mut Ui) {
    let beside = std::env::var_os("YARA_PORTABLE_DIR").map(PathBuf::from);
    let mut found = found(&std::env::home_dir().unwrap_or_default(), &profiles::root(), beside.as_deref());
    for f in &mut found {
        f.address = match &f.source {
            Source::File(p) => profiles::address(p),
            Source::Yara(y) => profiles::read(y).and_then(|r| profiles::address(&profiles::dir(y, &r.active).join("identity"))),
            _ => continue,
        }
        .unwrap_or_default();
    }
    s.welcome = Some(State { found, chosen: 0, error: None });
}

/// Fills the empty YARA folder `root` from `source`; gives what to tell the person, if anything.
pub fn bring(root: &Path, source: &Source) -> Result<Option<String>, String> {
    // Messages or other profiles left without the first identity: they stay, and the backup's are added.
    let place = |()| if ["profiles", "reticulum.db"].iter().any(|n| root.join(n).exists()) { backup::adopt(root).map(drop) } else { backup::restore(root) };
    let restore = |zip: &Path| backup::unpack(root, zip).and_then(place);
    let (k, file) = match source {
        Source::New => return Ok(None),
        Source::Backup(zip) => return restore(zip).map(|()| None),
        Source::Yara(yara) => {
            std::fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
            profiles::private(root, 0o700);
            let zip = root.join(".installed.zip");
            let done = backup::export(yara, &zip).and_then(|()| restore(&zip));
            let _ = std::fs::remove_file(&zip);
            return done.map(|()| None);
        }
        Source::File(p) => (profiles::key(p)?, Some(p.as_path())),
        Source::Key(k) => (k.clone(), None),
    };
    let done = local::bring_identity(root, &k, file)?;
    let address = done["lxmf_address_hash"].as_str().unwrap_or_default();
    Ok(Some(match done["imported"].as_u64() {
        Some(n) if !done["database_path"].is_null() => format!("Your identity {address} is ready, with {n} messages. The original files are unchanged."),
        _ => format!("Your identity {address} is ready. The original files are unchanged."),
    }))
}

fn start(s: &mut Ui) {
    let Some(w) = &mut s.welcome else { return };
    w.error = None;
    let source = w.found[w.chosen].source.clone();
    // Its database is copied as it is, so its daemon must not be writing to it.
    if matches!(source, Source::Yara(_)) && local::up(crate::DEFAULT_DAEMON) {
        w.error = Some("The YARA on this computer is running. Close it, then try again.".into());
        return;
    }
    let everything = matches!(source, Source::Backup(_) | Source::Yara(_));
    let notice = Arc::new(OnceLock::new());
    let told = notice.clone();
    let work = move || bring(&profiles::root(), &source).map(|n| drop(told.set(n)));
    super::identities::run(s, "Bringing in your data…", work, move |s, r| {
        if let Err(e) = r {
            if let Some(w) = &mut s.welcome {
                w.error = Some(e);
            }
            return;
        }
        if everything {
            // Its style, contacts and other settings are read at start.
            s.restart = true;
            return;
        }
        s.welcome = None;
        let started = local::bundled().ok_or_else(|| "YARA's daemon is missing. Install YARA again.".to_owned()).and_then(|d| local::start(&d, &s.address, s.announce_started * 3600));
        s.managed = started.is_ok();
        match (started, notice.get().cloned().flatten()) {
            (Err(e), _) | (Ok(Some(e)), None) => s.alert(e),
            (Ok(_), Some(n)) => s.alert(n),
            (Ok(None), None) => {}
        }
    });
}

/// Adds what the person chose themselves, selected.
fn add(s: &mut Ui, name: String, source: Source, brings: &'static str) {
    if let Some(w) = &mut s.welcome {
        w.error = None;
        w.found.insert(0, Found { name, source, brings, address: String::new() });
        w.chosen = 0;
    }
}

fn offer(s: &mut Ui, data: &[u8], file: Option<PathBuf>) {
    let name = file.as_ref().map_or("Pasted identity key".into(), |f| f.display().to_string());
    match profiles::parse(data) {
        // A raw key file may have MeshChat's history beside it; text is only the key.
        Ok(Exported::Key(k)) => match file.filter(|p| profiles::key(p).is_ok()) {
            Some(p) => add(s, name, Source::File(p), "Identity, and MeshChat's messages if they are beside it"),
            None => add(s, name, Source::Key(k), IDENTITY),
        },
        Ok(Exported::Locked(blob)) => s.prompt_secret("Password of this Columba identity", move |s, password| match columba::unlock_identity(&blob, &password) {
            Ok(k) => add(s, name.clone(), Source::Key(k), IDENTITY),
            Err(e) => fail(s, e),
        }),
        Err(e) => fail(s, e),
    }
}

fn fail(s: &mut Ui, e: String) {
    if let Some(w) = &mut s.welcome {
        w.error = Some(e);
    }
}

pub fn dispatch(s: &mut Ui, a: Action) {
    // Nothing changes while the data comes in.
    if s.ids.job.is_some() {
        return;
    }
    match a.name {
        "choose_source" => {
            if let (Some(w), Ok(i)) = (&mut s.welcome, entity(&a).parse::<usize>())
                && i < w.found.len()
            {
                w.chosen = i;
            }
        }
        "other_file" => s.ask_open("Choose a YARA backup or identity file", &[], false, |s, picked| {
            let Some(p) = picked.into_iter().next() else { return };
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
                return add(s, p.display().to_string(), Source::Backup(p), EVERYTHING);
            }
            match profiles::small_file(&p) {
                Ok(data) => offer(s, &data, Some(p)),
                Err(e) => fail(s, e),
            }
        }),
        "paste_key" => s.prompt_secret("Paste the identity key (Base32, Base64 or hex)", |s, t| offer(s, t.as_bytes(), None)),
        "start" => start(s),
        _ => {}
    }
}

pub fn view(s: &Ui, k: &Kit) -> El {
    let Some(w) = &s.welcome else { return col() };
    let busy = s.ids.job.is_some();
    let chosen = &w.found[w.chosen];
    let intro = if w.found.len() > 1 { "YARA found what you already use. Continue with it, or choose something else." } else { "Ready to chat over Reticulum. YARA makes your identity when it starts." };
    let mut group = RadioGroup::new().label("Start with").disabled(busy);
    for (i, f) in w.found.iter().enumerate() {
        let detail = if f.address.is_empty() { f.brings.into() } else { format!("{} · {}", f.brings, f.address) };
        group = group.item(RadioItem::new(&f.name, i == w.chosen).description(detail).on_select(on(&WELCOME, "choose_source", i.to_string())));
    }
    let mut body = rem::panel("welcome")
        .w(620.0)
        .padding(24.0)
        .gap(18.0)
        .child(row().gap(16.0).center_y().child(rem::logo(64.0)).child(col().gap(2.0).shrink().child(text("Welcome to YARA").font(rem::ui(28.0, 700.0)).color(tone::strong()).role("heading")).child(rem::muted(intro))))
        .child(col().w_full().max_h(260.0).scroll(ScrollSpec { stick_bottom: false }).child(group.build(k).pb(4.0)))
        .child(
            row()
                .gap(8.0)
                .child(rem::btn("Use another file…", Btn::Plain, !busy, choose(&WELCOME, "other_file", None)))
                .child(rem::btn("Paste identity key…", Btn::Plain, !busy, choose(&WELCOME, "paste_key", None))),
        );
    if chosen.source != Source::New {
        body = body.child(rem::muted("Close the other app first, and don't keep using the same identity in two apps at once. Its files are only read."));
    }
    if let Some(e) = &w.error {
        body = body.child(rem::note(e.clone(), tone::alert()));
    }
    if let Some(j) = &s.ids.job {
        body = body.child(rem::note(j.what, tone::warning()));
    }
    body = body.child(row().w_full().child(col().grow(1.0)).child(rem::btn("Start YARA", Btn::Cta, !busy, choose(&WELCOME, "start", None))));
    rem::backdrop(col().w_full().h_full().items_center().justify_center().child(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("yara-welcome-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn put(p: PathBuf, data: &[u8]) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }

    fn names(home: &Path, root: &Path) -> Vec<String> {
        found(home, root, None).into_iter().map(|f| f.name).collect()
    }

    #[test]
    fn finds_what_is_here_best_first() {
        let home = temp("find");
        let root = home.join(".yara");
        assert_eq!(names(&home, &root), ["Start new"]);
        put(home.join(".lxmd/identity"), &[4; 64]);
        put(home.join(".nomadnetwork/storage/identity"), &[3; 64]);
        put(home.join(".config/sideband/app_storage/primary_identity"), &[2; 64]);
        assert_eq!(names(&home, &root), ["Sideband", "Nomad Network", "lxmd", "Start new"]);
        put(home.join(".reticulum-meshchat/identity"), &[2; 64]);
        assert_eq!(names(&home, &root), ["MeshChat", "Nomad Network", "lxmd", "Start new"], "one identity is listed once, where it brings the most");
        put(home.join("storage/identity"), &[5; 64]);
        put(home.join(".lxmd/identity"), b"not a key");
        assert_eq!(names(&home, &root), ["MeshChat", "MeshChat", "Nomad Network", "Start new"], "several MeshChat profiles are choices");
        put(home.join("Downloads/yara-backup-2026-12-01.zip"), b"PK");
        put(home.join("Downloads/other.zip"), b"PK");
        assert_eq!(names(&home, &root)[0], "YARA backup yara-backup-2026-12-01.zip");
        // Another folder in use (a portable YARA): the one in the home folder is a source.
        put(root.join("identity"), &[2; 64]);
        assert_eq!(names(&home, &home.join("usb"))[1..], ["YARA on this computer", "MeshChat", "Nomad Network", "Start new"]);
        put(home.join(".config/user-dirs.dirs"), b"XDG_DOWNLOAD_DIR=\"$HOME/Scaricati\"\n");
        assert_eq!(downloads(&home), home.join("Scaricati"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_backup_or_installed_yara_fills_an_empty_folder() {
        let home = temp("restore");
        let (old, id) = (home.join("old"), "11111111-2222-4333-8444-555555555555");
        put(old.join("identity"), &[1; 64]);
        put(old.join("yara-2-contacts.json"), b"{}");
        put(old.join("profiles").join(id).join("identity"), &[2; 64]);
        put(old.join("identity-profiles.json"), format!(r#"{{"version":1,"active":"{id}","profiles":[{{"id":"default","backup":false}},{{"id":"{id}","backup":false}}]}}"#).as_bytes());
        let zip = home.join("yara-backup-1.zip");
        backup::export(&old, &zip).unwrap();
        for (n, source) in [Source::Backup(zip), Source::Yara(old.clone())].iter().enumerate() {
            let root = home.join(format!("new{n}"));
            bring(&root, source).unwrap();
            let r = profiles::read(&root).unwrap();
            assert_eq!((r.active.as_str(), r.profiles.len()), (id, 2));
            assert_eq!(std::fs::read(root.join("identity")).unwrap(), [1; 64]);
            assert!(root.join("yara-2-contacts.json").is_file());
            let mut left: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
            left.sort();
            assert_eq!(left, ["identity", "identity-profiles.json", "profiles", "yara-2-contacts.json"]);
        }
        // A folder that lost its identity keeps its messages.
        let kept = home.join("kept");
        put(kept.join("reticulum.db"), b"mine");
        bring(&kept, &Source::Yara(old)).unwrap();
        let active = profiles::read(&kept).unwrap().active;
        assert_eq!(std::fs::read(kept.join("reticulum.db")).unwrap(), b"mine");
        assert_eq!(std::fs::read(profiles::dir(&kept, &active).join("identity")).unwrap(), [2; 64]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_failed_import_leaves_nothing_behind() {
        let home = temp("fail");
        let root = home.join("yara");
        put(home.join("bad.zip"), b"not a zip");
        bring(&root, &Source::Backup(home.join("bad.zip"))).unwrap_err();
        // The importer is not beside the test program, so bringing a key in fails after it was written.
        bring(&root, &Source::Key(vec![7; 64])).unwrap_err();
        assert!(!root.join("identity").exists() && std::fs::read_dir(&root).map_or(0, |d| d.count()) == 0);
        let _ = std::fs::remove_dir_all(&home);
    }
}
