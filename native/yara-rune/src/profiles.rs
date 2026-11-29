//! YARA's identity profiles, in the same `identity-profiles.json` YARA 1.x's launcher keeps
//! (`electron/identity-profiles.js`): list them, choose the one the next start uses, and import an
//! identity file or a MeshChat folder into a new profile. `local` reads the choice and
//! runs the daemon on it, so a change takes effect on the next start ("Restart Now").

use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};
use std::process::Command;

const REGISTRY: &str = "identity-profiles.json";

pub struct Profile {
    pub id: String,
    pub backup: bool,
}

pub struct Registry {
    pub active: String,
    pub profiles: Vec<Profile>,
}

/// The profile folder YARA 1.x and `local` use: `RUST_POC_STATE_DIR`, else `~/.yara`.
pub fn root() -> PathBuf {
    std::env::var_os("RUST_POC_STATE_DIR").map(PathBuf::from).unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".yara"))
}

fn valid_id(id: &str) -> bool {
    let hex = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let p: Vec<&str> = id.split('-').collect();
    id == "default"
        || (p.len() == 5 && hex(p[0], 8) && hex(p[1], 4) && hex(p[2], 4) && p[2].starts_with('4') && hex(p[3], 4) && p[3].starts_with(['8', '9', 'a', 'b']) && hex(p[4], 12))
}

pub fn dir(root: &Path, id: &str) -> PathBuf {
    if id == "default" { root.to_owned() } else { root.join("profiles").join(id) }
}

/// The registry, checked as YARA 1.x checks it; no file means the one `default` profile.
pub fn read(root: &Path) -> Result<Registry, String> {
    let invalid = || "YARA's identity profile list is invalid. Restore it from a backup before starting.".to_owned();
    let text = match std::fs::read_to_string(root.join(REGISTRY)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Registry { active: "default".into(), profiles: vec![Profile { id: "default".into(), backup: false }] }),
        Err(e) => return Err(format!("{}: {e}", root.join(REGISTRY).display())),
    };
    let j: Json = serde_json::from_str(&text).map_err(|_| invalid())?;
    let profiles: Vec<Profile> = j["profiles"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .map(|p| match (p["id"].as_str(), p["backup"].as_bool()) {
            (Some(id), Some(backup)) if valid_id(id) => Ok(Profile { id: id.into(), backup }),
            _ => Err(invalid()),
        })
        .collect::<Result<_, _>>()?;
    let active = j["active"].as_str().unwrap_or_default().to_owned();
    let mut ids: Vec<&str> = profiles.iter().map(|p| p.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    if j["version"] != 1 || ids.len() != profiles.len() || !ids.contains(&"default") || !ids.contains(&active.as_str()) {
        return Err(invalid());
    }
    Ok(Registry { active, profiles })
}

/// Written whole to a temporary file, then renamed over the old one.
fn write(root: &Path, r: &Registry) -> Result<(), String> {
    let body = json!({"version": 1, "active": r.active, "profiles": r.profiles.iter().map(|p| json!({"id": p.id, "backup": p.backup})).collect::<Vec<_>>()});
    let temp = root.join(format!(".{REGISTRY}-{}.tmp", uuid::Uuid::new_v4()));
    let res = std::fs::write(&temp, serde_json::to_string_pretty(&body).unwrap_or_default() + "\n").and_then(|()| {
        private(&temp, 0o600);
        std::fs::rename(&temp, root.join(REGISTRY))
    });
    let _ = std::fs::remove_file(&temp);
    res.map_err(|e| format!("Could not save the identity profile list: {e}"))
}

#[cfg(unix)]
pub(crate) fn private(p: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode));
}
#[cfg(not(unix))]
pub(crate) fn private(_: &Path, _: u32) {}

pub(crate) fn key(path: &Path) -> Result<Vec<u8>, String> {
    let k = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if k.len() != 64 {
        return Err(format!("Invalid identity: {}. Expected a 64-byte private identity file.", path.display()));
    }
    Ok(k)
}

/// Makes profile `id` the one the next start uses.
pub fn select(root: &Path, id: &str) -> Result<(), String> {
    let mut r = read(root)?;
    if !r.profiles.iter().any(|p| p.id == id) || key(&dir(root, id).join("identity")).is_err() {
        return Err("The selected identity profile is missing or invalid.".into());
    }
    r.active = id.into();
    write(root, &r)
}

/// `meshchat-import`, installed beside this program.
fn importer() -> PathBuf {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_owned)).unwrap_or_default();
    exe.join(if cfg!(windows) { "meshchat-import.exe" } else { "meshchat-import" })
}

/// Runs the importer and reads its JSON summary.
pub(crate) fn run_importer(args: &[&std::ffi::OsStr]) -> Result<Json, String> {
    let mut c = Command::new(importer());
    c.args(args);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // no console window
    let out = c.output().map_err(|e| format!("meshchat-import could not run: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    let j: Json = serde_json::from_slice(&out.stdout).map_err(|_| "meshchat-import gave an invalid summary.".to_owned())?;
    if j["lxmf_address_hash"].as_str().is_none_or(|h| h.len() != 32) {
        return Err("meshchat-import gave an invalid summary.".into());
    }
    Ok(j)
}

/// The LXMF address of an identity file (read only).
pub fn address(identity: &Path) -> Result<String, String> {
    run_importer(&["--source-identity".as_ref(), identity.as_os_str()]).map(|j| j["lxmf_address_hash"].as_str().unwrap_or_default().to_owned())
}

/// The one MeshChat identity in `folder` or its usual subfolders.
pub fn meshchat_identity(folder: &Path) -> Result<PathBuf, String> {
    let found: Vec<PathBuf> = [folder.to_owned(), folder.join(".reticulum-meshchat"), folder.join("storage"), folder.join(".reticulum"), folder.join(".reticulum").join("storage")]
        .into_iter()
        .map(|d| d.join("identity"))
        .filter(|f| f.is_file())
        .collect();
    match found.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err("Choose the specific MeshChat storage folder containing one identity file.".into()),
    }
}

/// Imports `source` (and its MeshChat history, if any) into a new profile that the next start uses.
/// `replace` keeps the current profile as a recoverable backup, as YARA 1.x's "Replace current profile".
pub fn import(root: &Path, source: &Path, replace: bool) -> Result<String, String> {
    let mut r = read(root)?;
    let k = key(source)?;
    if let Some(i) = r.profiles.iter().position(|p| key(&dir(root, &p.id).join("identity")).is_ok_and(|x| x == k)) {
        return Err(format!("This identity is already Profile {}. Choose it in the list instead.", i + 1));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let target = dir(root, &id);
    std::fs::create_dir_all(target.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
    std::fs::create_dir(&target).map_err(|e| e.to_string())?;
    private(&target, 0o700);
    let done = (|| {
        let identity = target.join("identity");
        std::fs::write(&identity, &k).map_err(|e| e.to_string())?;
        private(&identity, 0o600);
        // Close MeshChat first: its files are only read; history already present is skipped.
        let db = target.join("reticulum.db");
        let summary = run_importer(&["--source-identity".as_ref(), source.as_os_str(), "--identity".as_ref(), identity.as_os_str(), "--db".as_ref(), db.as_os_str()])?;
        let marker = json!({"status": "imported", "source": source.display().to_string(), "imported": summary["imported"], "skipped": summary["skipped"]});
        std::fs::write(target.join("meshchat-import.json"), marker.to_string() + "\n").map_err(|e| e.to_string())?;
        if replace && let Some(p) = r.profiles.iter_mut().find(|p| p.id == r.active) {
            p.backup = true;
        }
        r.profiles.push(Profile { id: id.clone(), backup: false });
        r.active = id.clone();
        write(root, &r)?;
        Ok::<_, String>(summary)
    })();
    match done {
        Ok(s) => Ok(format!(
            "Imported as Profile {}, with LXMF address {}.\n{} messages imported; {} already present.{}\nThe source files are unchanged.",
            r.profiles.len(),
            s["lxmf_address_hash"].as_str().unwrap_or_default(),
            s["imported"].as_u64().unwrap_or(0),
            s["skipped"].as_u64().unwrap_or(0),
            if s["database_path"].is_null() { "\nNo MeshChat message database was found; only the identity was copied." } else { "" },
        )),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&target);
            Err(format!("The import failed: {e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("yara-profiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn no_registry_is_the_default_profile_and_select_writes_one() {
        let root = temp("select");
        let r = read(&root).unwrap();
        assert_eq!((r.active.as_str(), r.profiles.len()), ("default", 1));
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        std::fs::create_dir_all(dir(&root, id)).unwrap();
        std::fs::write(dir(&root, id).join("identity"), [7u8; 64]).unwrap();
        assert!(select(&root, id).is_err(), "not in the list yet");
        let mut r = read(&root).unwrap();
        r.profiles.push(Profile { id: id.into(), backup: false });
        write(&root, &r).unwrap();
        select(&root, id).unwrap();
        assert_eq!(read(&root).unwrap().active, id);
    }

    #[test]
    fn invalid_registries_are_refused() {
        let root = temp("invalid");
        for bad in [r#"{"version":1,"active":"x","profiles":[{"id":"default","backup":false}]}"#, r#"{"version":1,"active":"default","profiles":[{"id":"../etc","backup":false},{"id":"default","backup":false}]}"#, "{"] {
            std::fs::write(root.join(REGISTRY), bad).unwrap();
            assert!(read(&root).is_err(), "{bad}");
        }
    }

    /// Needs meshchat-import beside the test binary (`ln -s …/meshchat-import target/debug/deps/`); skipped otherwise.
    #[test]
    fn import_makes_a_new_active_profile_and_replace_keeps_a_backup() {
        if !importer().exists() {
            return eprintln!("skipped: no {}", importer().display());
        }
        let root = temp("import");
        let src = root.join("meshchat/identity");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&src, (0u8..64).collect::<Vec<_>>()).unwrap();
        let msg = import(&root, &src, true).unwrap();
        assert!(msg.starts_with("Imported as Profile 2"), "{msg}");
        let r = read(&root).unwrap();
        assert_eq!(r.profiles.len(), 2);
        assert!(r.profiles[0].backup, "the replaced profile is kept as a backup");
        assert_eq!(std::fs::read(dir(&root, &r.active).join("identity")).unwrap(), std::fs::read(&src).unwrap());
        assert_eq!(address(&dir(&root, &r.active).join("identity")).unwrap().len(), 32);
        assert!(import(&root, &src, false).unwrap_err().contains("already Profile 2"));
        select(&root, "default").unwrap_err(); // no default identity file in this test root
    }

    #[test]
    fn meshchat_folders_must_hold_one_identity() {
        let root = temp("folder");
        assert!(meshchat_identity(&root).is_err());
        std::fs::create_dir_all(root.join("storage")).unwrap();
        std::fs::write(root.join("storage/identity"), [1u8; 64]).unwrap();
        assert_eq!(meshchat_identity(&root).unwrap(), root.join("storage/identity"));
        std::fs::write(root.join("identity"), [2u8; 64]).unwrap();
        assert!(meshchat_identity(&root).is_err());
    }
}
