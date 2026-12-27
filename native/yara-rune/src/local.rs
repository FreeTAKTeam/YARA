//! The bundled daemon, run by this window as its own child process: one app, one lifetime. It is
//! started on the identity profile chosen in "Manage identities" and stopped when YARA quits or
//! restarts ("Restart Now"). On Linux it also stops if YARA itself is killed or crashes.
//! A daemon already answering on the address (YARA 1.x running) is used as it is and left alone.
//!
//! First start (no profile yet): `screens::welcome` asks what to start from, then starts the daemon,
//! which makes a new identity if none was brought in.
//! The new profile connects to YARA's default R3AKT backbone server. An existing profile is never changed.
//! YARA_MESHCHAT_IDENTITY names a MeshChat identity file to import without asking; YARA_IMPORT_MESHCHAT=0
//! starts with a new identity without asking.

use crate::profiles;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The daemon this process started, until it is stopped or found stopped.
static CHILD: Mutex<Option<Child>> = Mutex::new(None);

fn child() -> std::sync::MutexGuard<'static, Option<Child>> {
    CHILD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether something answers on `address`.
pub fn up(address: &str) -> bool {
    address.to_socket_addrs().ok().and_then(|mut a| a.next()).is_some_and(|a| TcpStream::connect_timeout(&a, Duration::from_millis(300)).is_ok())
}

/// The folder holding this program, the daemon and the importer (a macOS app's Contents/MacOS).
fn here() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_owned)).unwrap_or_default()
}

/// The bundled daemon, if this is an installed YARA (a source build has none beside it).
pub fn bundled() -> Option<PathBuf> {
    Some(here().join(format!("reticulumd{}", std::env::consts::EXE_SUFFIX))).filter(|p| p.is_file())
}

/// A command with no console window on Windows.
pub fn quiet(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// Prepares the selected profile and starts the daemon on `address`, announcing every
/// `announce_secs` (0 = only when asked). `Ok` carries a first-start notice to show; `Err` the
/// reason it could not start.
pub fn start(daemon: &Path, address: &str, announce_secs: u64) -> Result<Option<String>, String> {
    let root = profiles::root();
    let active = profiles::read(&root)?.active;
    let profile = profiles::dir(&root, &active);
    // An imported profile has no managed-config.toml yet: `first_start` gives it the default one.
    if active != "default" && !profile.join("identity").is_file() {
        return Err(format!("The selected YARA profile in {} is missing identity. Restore it, or choose another identity.", profile.display()));
    }
    let import = if profile.join("identity").is_file() { None } else { meshchat_source() };
    let notice = first_start(&profile, import.as_deref())?;
    let assets = [here().join("public"), here().join("../Resources/public")].into_iter().find(|p| p.is_dir()).unwrap_or_else(|| here().join("public"));
    // Linux: the daemon gets SIGTERM if this process dies without stopping it (a crash, a kill).
    // pdeathsig follows the spawning thread, so this runs on the UI thread, which lives as long as the app.
    let setpriv = Path::new("/usr/bin/setpriv");
    let mut c = if cfg!(target_os = "linux") && setpriv.is_file() {
        let mut c = Command::new(setpriv);
        c.args(["--pdeathsig", "TERM", "--"]).arg(daemon);
        c
    } else {
        quiet(daemon)
    };
    // The daemon's defaults are one worker per core and huge pages for its allocator: 47 MB at idle
    // against 13 MB with these (LXMF-rs #709). A value already in the environment wins.
    for (k, v) in [("TOKIO_WORKER_THREADS", "2"), ("MIMALLOC_ALLOW_THP", "0")] {
        if std::env::var_os(k).is_none() {
            c.env(k, v);
        }
    }
    c.arg("--db").arg(profile.join("reticulum.db")).arg("--identity").arg(profile.join("identity")).arg("--config").arg(profile.join("managed-config.toml"));
    // Unix: the RPC socket in the YARA folder, as YARA 1.x; Windows has no Unix sockets.
    if cfg!(unix) {
        c.arg("--rpc-unix").arg(rpc_socket(&root, std::env::var_os("RUST_POC_STATE_DIR").and(std::env::var_os("XDG_RUNTIME_DIR"))));
    } else {
        c.args(["--rpc", "127.0.0.1:0"]);
    }
    c.arg("--announce-interval-secs").arg(announce_secs.to_string());
    let spawned = c.args(["--meshchat-bind", address, "--meshchat-assets"]).arg(assets).spawn().map_err(|e| format!("The daemon could not start ({}): {e}", daemon.display()))?;
    *child() = Some(spawned);
    Ok(notice)
}

/// The daemon's RPC socket: in the YARA folder, unless that was chosen by hand or is a portable
/// YARA's. A USB stick's exFAT holds no sockets, and a socket's path must stay short.
fn rpc_socket(root: &Path, runtime: Option<std::ffi::OsString>) -> PathBuf {
    use std::hash::{Hash, Hasher};
    match runtime.map(PathBuf::from).filter(|d| d.is_dir()) {
        Some(d) => {
            let mut h = std::hash::DefaultHasher::new();
            root.hash(&mut h);
            d.join(format!("yara-{:016x}.sock", h.finish()))
        }
        None => root.join("rpc.sock"),
    }
}

/// Whether there is no identity yet and nothing in the environment says what to start from.
pub fn first_run() -> bool {
    let root = profiles::root();
    ["YARA_IMPORT_MESHCHAT", "YARA_MESHCHAT_IDENTITY"].iter().all(|k| std::env::var_os(k).is_none())
        && profiles::read(&root).is_ok_and(|r| r.active == "default" && !root.join("identity").is_file())
}

/// The MeshChat identity file the environment names (none when YARA_IMPORT_MESHCHAT=0).
fn meshchat_source() -> Option<PathBuf> {
    if std::env::var("YARA_IMPORT_MESHCHAT").as_deref() == Ok("0") {
        return None;
    }
    std::env::var_os("YARA_MESHCHAT_IDENTITY").map(PathBuf::from)
}

/// Gives `profile` the identity `k`, and the MeshChat history beside its file `source`, if any; gives
/// the importer's summary. Close MeshChat first: its files are only read. A failure leaves nothing.
pub fn bring_identity(profile: &Path, k: &[u8], source: Option<&Path>) -> Result<serde_json::Value, String> {
    std::fs::create_dir_all(profile).map_err(|e| format!("{}: {e}", profile.display()))?;
    profiles::private(profile, 0o700);
    let (identity, db) = (profile.join("identity"), profile.join("reticulum.db"));
    let had_db = db.exists();
    let done = std::fs::write(&identity, k).map_err(|e| format!("{}: {e}", identity.display())).and_then(|()| {
        profiles::private(&identity, 0o600);
        let from = source.unwrap_or(&identity);
        profiles::run_importer(&["--source-identity".as_ref(), from.as_os_str(), "--identity".as_ref(), identity.as_os_str(), "--db".as_ref(), db.as_os_str()])
    });
    match &done {
        Ok(summary) => {
            let marker = serde_json::json!({"status": "imported", "source": source.map(|p| p.display().to_string()), "summary": summary});
            let _ = std::fs::write(profile.join("meshchat-import.json"), marker.to_string() + "\n");
        }
        Err(_) => {
            let _ = std::fs::remove_file(&identity);
            for f in ["reticulum.db", "reticulum.db-wal", "reticulum.db-shm"].iter().filter(|_| !had_db) {
                let _ = std::fs::remove_file(profile.join(f));
            }
        }
    }
    done
}

/// The MeshChat import (`import`) and default settings a new profile gets; the notice says what was done.
fn first_start(profile: &Path, import: Option<&Path>) -> Result<Option<String>, String> {
    let identity = profile.join("identity");
    let mut notice = None;
    let mkdir = || {
        std::fs::create_dir_all(profile).map_err(|e| format!("{}: {e}", profile.display()))?;
        profiles::private(profile, 0o700);
        Ok::<_, String>(())
    };
    if !identity.is_file()
        && let Some(src) = import
    {
        let k = profiles::key(src).map_err(|_| format!("Invalid MeshChat identity: {}. Expected a 64-byte private identity file.", src.display()))?;
        let summary = bring_identity(profile, &k, Some(src)).map_err(|e| format!("Importing the MeshChat profile from {} failed: {e}", src.display()))?;
        let n = summary["imported"].as_u64().map_or_else(|| "its".into(), |n| n.to_string());
        notice = Some(format!("Imported your MeshChat identity from {} with {n} messages. MeshChat's files are unchanged.", src.display()));
    }
    let config = profile.join("managed-config.toml");
    if !config.is_file() {
        mkdir()?;
        let toml = "display_name = \"YARA\"\n\n[[interfaces]]\ntype = \"BackboneClientInterface\"\nenabled = true\nname = \"R3AKT Server\"\ntarget_host = \"134.122.46.48\"\ntarget_port = 37428\n";
        std::fs::write(&config, toml).map_err(|e| format!("{}: {e}", config.display()))?;
        profiles::private(&config, 0o600);
        if !identity.is_file() {
            notice = Some(format!("Created your YARA profile with a new identity in {}.", profile.display()));
        }
    }
    Ok(notice)
}

/// The daemon's exit status, once, if it stopped on its own.
pub fn exited() -> Option<String> {
    let mut c = child();
    let status = c.as_mut()?.try_wait().ok()??;
    *c = None;
    Some(status.to_string())
}

/// Stops the daemon this process started, and waits for it: politely first (it saves and closes
/// its database on SIGTERM), then for good.
pub fn stop() {
    let Some(mut c) = child().take() else { return };
    #[cfg(unix)]
    let _ = Command::new("kill").arg(c.id().to_string()).status();
    let until = Instant::now() + Duration::from_secs(5);
    while cfg!(unix) && Instant::now() < until {
        if !matches!(c.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = c.kill();
    let _ = c.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in daemon (`sleep`) is stopped and reaped; stopping twice is harmless.
    #[cfg(unix)]
    #[test]
    fn stop_ends_the_child() {
        *child() = Some(Command::new("sleep").arg("30").spawn().unwrap());
        assert_eq!(exited(), None);
        let t = Instant::now();
        stop();
        assert!(child().is_none() && t.elapsed() < Duration::from_secs(4));
        stop();
    }

    #[test]
    fn a_chosen_folder_keeps_no_socket() {
        let (root, run) = (Path::new("/media/stick/YARA-data"), std::env::temp_dir());
        assert_eq!(rpc_socket(root, None), root.join("rpc.sock"));
        let a = rpc_socket(root, Some(run.clone().into()));
        assert!(a.starts_with(&run) && a != rpc_socket(Path::new("/other"), Some(run.into())), "one socket for each folder");
    }

    #[test]
    fn a_new_profile_gets_the_default_network_settings() {
        let p = std::env::temp_dir().join(format!("yara-local-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        let notice = first_start(&p, None).unwrap().unwrap();
        assert!(notice.starts_with("Created your YARA profile"), "{notice}");
        assert!(std::fs::read_to_string(p.join("managed-config.toml")).unwrap().contains("R3AKT Server"));
        assert_eq!(first_start(&p, None).unwrap(), None, "an existing profile is left as it is");
        // An imported identity starts with its key only.
        std::fs::write(p.join("identity"), [1u8; 64]).unwrap();
        std::fs::remove_file(p.join("managed-config.toml")).unwrap();
        assert_eq!(first_start(&p, None).unwrap(), None);
        assert!(p.join("managed-config.toml").is_file(), "it gets the default settings, so it can start");
        let _ = std::fs::remove_dir_all(&p);
    }
}
