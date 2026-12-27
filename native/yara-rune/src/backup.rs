//! "Export all data" and "Import backup" (Manage identities): one ZIP of the YARA folder, every
//! profile's identity, messages and settings, with contacts, topic names and preferences. An import
//! adds the backup's profiles beside the ones here, so nothing already on this machine is lost.
//! The file holds private keys and is not encrypted.

use crate::profiles;
use serde_json::{Value as Json, json};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// The network state the daemon learns again by itself: large, and wrong at another place in the mesh.
const RELEARNED: [&str; 5] = ["cache", "destination_table", "tunnels", "packet_hashlist", "packet_hashlist.raw"];
const CONTACTS: &str = "yara-2-contacts.json";
const TOPICS: &str = "yara-2-topics.json";
/// Where an import is unpacked, inside the YARA folder; a leftover one is removed by the next import.
const STAGING: &str = ".restore";

fn at(p: &Path) -> impl Fn(io::Error) -> String + '_ {
    move |e| format!("{}: {e}", p.display())
}

/// The regular files under `dir` to back up: no sockets, links, hidden files or `RELEARNED` state.
fn files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for e in fs::read_dir(dir).map_err(at(dir))? {
        let e = e.map_err(at(dir))?;
        let name = e.file_name();
        let name = name.to_string_lossy();
        let t = e.file_type().map_err(at(dir))?;
        if name.starts_with('.') || RELEARNED.contains(&&*name) {
            continue;
        }
        if t.is_dir() {
            files(&e.path(), out)?;
        } else if t.is_file() {
            out.push(e.path());
        }
    }
    Ok(())
}

/// Writes the backup of `root` to `to`. The daemon must be stopped: its database is copied as it is.
pub fn export(root: &Path, to: &Path) -> Result<(), String> {
    let mut list = Vec::new();
    files(root, &mut list)?;
    // Written beside the target and renamed when whole, so a failure never costs an older backup.
    let part = PathBuf::from(format!("{}.part", to.display()));
    let _ = fs::remove_file(&part);
    let done = (|| {
        let mut z = zip::ZipWriter::new(File::create_new(&part).map_err(at(&part))?);
        profiles::private(&part, 0o600);
        for f in &list {
            let rel = f.strip_prefix(root).map_err(|e| e.to_string())?;
            let name: Vec<_> = rel.iter().map(|c| c.to_string_lossy()).collect();
            let mut from = File::open(f).map_err(at(f))?;
            let big = from.metadata().map_err(at(f))?.len() >= u64::from(u32::MAX);
            let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(big);
            z.start_file(name.join("/"), options).map_err(|e| e.to_string())?;
            io::copy(&mut from, &mut z).map_err(at(f))?;
        }
        let mut file = z.finish().map_err(|e| e.to_string())?;
        file.flush().and_then(|()| file.sync_all()).map_err(at(&part))?;
        fs::rename(&part, to).map_err(at(to))
    })();
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

/// Unpacks a backup into `root`'s staging folder, for `adopt`.
pub fn unpack(root: &Path, from: &Path) -> Result<(), String> {
    let staging = root.join(STAGING);
    let _ = fs::remove_dir_all(&staging);
    let done = (|| {
        let mut z = zip::ZipArchive::new(File::open(from).map_err(at(from))?).map_err(|e| format!("{} is not a YARA backup: {e}", from.display()))?;
        fs::create_dir_all(&staging).map_err(at(&staging))?;
        profiles::private(&staging, 0o700);
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            // `enclosed_name` refuses paths that would leave the staging folder.
            let rel = f.enclosed_name().ok_or("The backup holds an unsafe path.")?;
            if f.is_dir() {
                continue;
            }
            let to = staging.join(rel);
            let dir = to.parent().unwrap_or(&staging);
            fs::create_dir_all(dir).map_err(at(dir))?;
            io::copy(&mut f, &mut File::create_new(&to).map_err(at(&to))?).map_err(at(&to))?;
            profiles::private(&to, 0o600);
        }
        if profiles::read(&staging)?.profiles.iter().any(|p| profiles::key(&profiles::dir(&staging, &p.id).join("identity")).is_ok()) {
            Ok(())
        } else {
            Err("This is not a YARA backup: it holds no identity.".to_owned())
        }
    })();
    if done.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    done
}

/// Moves an unpacked backup's profiles in as new ones, the backup's own choice being the next
/// start's, and merges its contacts, topic names and preferences. A profile here with the same
/// identity is kept, marked as a backup.
pub fn adopt(root: &Path) -> Result<String, String> {
    let staging = root.join(STAGING);
    let done = profiles::adopt(root, &staging).and_then(|n| {
        merge(root, &staging)?;
        Ok(format!("Imported {n} {} from the backup, with messages, settings and contacts. The profiles you already had are kept.", if n == 1 { "profile" } else { "profiles" }))
    });
    let _ = fs::remove_dir_all(&staging);
    done
}

/// Makes an unpacked backup the YARA folder itself, for a first start. The identity goes last: until
/// it is there, the next start is still a first start.
pub fn restore(root: &Path) -> Result<(), String> {
    let staging = root.join(STAGING);
    let done = (|| {
        let mut names: Vec<_> = fs::read_dir(&staging).map_err(at(&staging))?.map(|e| e.map(|e| e.file_name())).collect::<Result<_, _>>().map_err(at(&staging))?;
        names.sort_by_key(|n| n == "identity");
        names.iter().try_for_each(|n| fs::rename(staging.join(n), root.join(n)).map_err(at(&root.join(n))))
    })();
    let _ = fs::remove_dir_all(&staging);
    done
}

fn read_json(p: &Path) -> Json {
    let mut t = String::new();
    let read = File::open(p).and_then(|mut f| f.read_to_string(&mut t));
    read.ok().and_then(|_| serde_json::from_str(&t).ok()).filter(Json::is_object).unwrap_or_else(|| json!({}))
}

/// Entries already here win; the backup adds the missing ones.
fn merge(root: &Path, staging: &Path) -> Result<(), String> {
    for name in [CONTACTS, TOPICS] {
        let mut here = read_json(&root.join(name));
        for (k, theirs) in read_json(&staging.join(name)).as_object().into_iter().flatten() {
            if here[k].is_null() {
                here[k] = theirs.clone();
            } else if let (Some(ours), Some(theirs)) = (here[k].as_array_mut(), theirs.as_array()) {
                let new: Vec<Json> = theirs.iter().filter(|c| !ours.iter().any(|o| o["destination_hash"] == c["destination_hash"])).cloned().collect();
                ours.extend(new);
            }
        }
        if here.as_object().is_some_and(|m| !m.is_empty()) {
            fs::write(root.join(name), here.to_string()).map_err(at(&root.join(name)))?;
        }
    }
    for name in ["yara-2-style", "yara-2-glass", "yara-2-announce"] {
        if staging.join(name).is_file() && !root.join(name).exists() {
            fs::rename(staging.join(name), root.join(name)).map_err(at(&root.join(name)))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("yara-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, files: &[(&str, &[u8])]) {
        for (f, b) in files {
            fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
            fs::write(root.join(f), b).unwrap();
        }
    }

    const ID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

    #[test]
    fn a_backup_moves_every_profile_to_another_yara_and_loses_nothing_there() {
        let (from, to) = (temp("from"), temp("to"));
        let registry = json!({"version": 1, "active": ID, "profiles": [{"id": "default", "backup": false}, {"id": ID, "backup": false}]}).to_string();
        put(&from, &[
            ("identity", &[1; 64]), ("reticulum.db", b"one"), ("reticulum.db-wal", b"wal"), ("cache/announces/x", b"big"), ("identity-profiles.json", registry.as_bytes()),
            (&format!("profiles/{ID}/identity"), &[2; 64]), (&format!("profiles/{ID}/reticulum.db"), b"two"),
            (CONTACTS, br#"{"me":[{"destination_hash":"b","name":"Theirs"},{"destination_hash":"c","name":"C"}],"other":[]}"#), ("yara-2-style", b"outdoor"), ("yara-2-glass", b"on"),
        ]);
        // The other YARA already has the first identity, a contact and a glass choice of its own.
        put(&to, &[("identity", &[1; 64]), ("reticulum.db", b"mine"), (CONTACTS, br#"{"me":[{"destination_hash":"b","name":"Mine"}]}"#), ("yara-2-glass", b"off")]);
        let zip = from.join("out.zip");
        export(&from, &zip).unwrap();
        unpack(&to, &zip).unwrap();
        let staging = to.join(STAGING);
        assert!(!staging.join("cache").exists(), "relearned network state stays out");
        adopt(&to).unwrap();
        assert!(!staging.exists());

        let r = profiles::read(&to).unwrap();
        assert_eq!(r.profiles.len(), 3);
        assert!(r.profiles[0].backup && fs::read(to.join("reticulum.db")).unwrap() == b"mine", "the same identity's profile here is kept as a backup");
        let db = |i: usize| fs::read(profiles::dir(&to, &r.profiles[i].id).join("reticulum.db")).unwrap();
        assert_eq!((db(1), db(2)), (b"one".to_vec(), b"two".to_vec()));
        assert_eq!(fs::read(profiles::dir(&to, &r.profiles[1].id).join("reticulum.db-wal")).unwrap(), b"wal");
        assert_eq!(r.active, r.profiles[2].id, "the backup's active profile starts next");
        assert_eq!(read_json(&to.join(CONTACTS)), json!({"me": [{"destination_hash": "b", "name": "Mine"}, {"destination_hash": "c", "name": "C"}], "other": []}));
        assert_eq!((fs::read(to.join("yara-2-style")).unwrap(), fs::read(to.join("yara-2-glass")).unwrap()), (b"outdoor".to_vec(), b"off".to_vec()));
    }

    #[test]
    fn files_that_are_no_backup_change_nothing() {
        let (from, to) = (temp("bad-from"), temp("bad-to"));
        put(&from, &[("notes.txt", b"hello")]);
        let zip = from.join("out.zip");
        export(&from, &zip).unwrap();
        assert!(unpack(&to, &zip).unwrap_err().contains("no identity"));
        assert!(unpack(&to, &from.join("notes.txt")).unwrap_err().contains("not a YARA backup"));
        let mut z = zip::ZipWriter::new(File::create(&zip).unwrap());
        z.start_file("../identity", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&[1; 64]).unwrap();
        z.finish().unwrap();
        assert!(unpack(&to, &zip).unwrap_err().contains("unsafe path"));
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
    }
}
