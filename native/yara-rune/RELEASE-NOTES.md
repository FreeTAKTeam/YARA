YARA v2.0.2 is a small update: the built-in Reticulum daemon moves to Fabric v0.23.0, which sends a message again when the recipient's connection dropped at the wrong moment. The app itself is the same as 2.0.1.

**It runs on Linux x64, Raspberry Pi OS 64-bit, Windows x64 and macOS (Apple Silicon and Intel).**

## What YARA 2 is

A superfast, lightweight Reticulum chat client: one native window and one bundled daemon, with no browser engine, Python or Node.js.

- **Chat:** conversations, announces and contacts, with files, images and voice messages.
- **Topics:** subscribe to the topics of a Reticulum Community Hub (RCH) and chat in them from Messages.
- **Mesh view:** press the Mesh tile to see your interfaces and the peers your node has a path to.
- **Your MeshChat or YARA 1.x identity and history** carry over.

## What's new since 2.0.1

- **Fabric v0.23.0:** the built-in daemon moves from v0.21.0 to v0.23.0.
- **Messages no longer get stuck on a dropped connection:** a link can look active for a while after the connection under it is lost. A message sent in that time stayed at sending for good, even after the peer came back. Now it goes out on the next link.
- **Only if you turned the daemon into a propagation node** in its `config.toml`: without a `stamp_cost`, it now accepts messages without proof of work. Set `stamp_cost = 22.5` to keep the cost of 2.0.1.

Quit YARA before you install 2.0.2. A message that is stuck in 2.0.1 goes back into the queue when YARA starts again.

## What came with 2.0.1

- **Installers:** a setup program for Windows, a `.deb` for Debian, Ubuntu and Raspberry Pi OS, and a disk image for macOS.
- **Portable:** one file for Windows and one for Linux. Nothing to extract.
- **First start:** YARA looks for a YARA backup, MeshChat, Sideband, Nomad Network and lxmd on this computer, picks the best match, and starts with one press. It also takes any identity file, a pasted key, or Columba's password-protected identity.
- **Identities (Manage identities):** import a Reticulum key as a file or as Base32, Base64 or hex text, and Columba's password-protected identity. An imported identity now gets default network settings; without them YARA refused to start on it.
- **Backup (Manage identities):** **Export all data** writes every identity with its messages, contacts and settings to one ZIP file. **Import backup** adds them beside what is already here. The ZIP holds your private keys and is not encrypted, so keep it safe.
- **Contacts:** export them, and import them from REM or a Columba backup.

## Which file to download

| Platform | Install | Portable, one file |
|---|---|---|
| Windows 10/11 x64 | `YARA-2.0.2-windows-x64-setup.exe` | `YARA-2.0.2-windows-x64-portable.exe` |
| Debian, Ubuntu, ChromeOS (x64) | `YARA-2.0.2-linux-x64.deb` | `YARA-2.0.2-linux-x64.AppImage` |
| Raspberry Pi OS 64-bit (Pi 4/5) | `YARA-2.0.2-linux-arm64.deb` | `YARA-2.0.2-linux-arm64.AppImage` |
| Other Linux (Fedora, Arch) | `YARA-2.0.2-linux-x64.tar.gz`, then `./install-linux.sh` | `YARA-2.0.2-linux-x64.AppImage` |
| macOS 11+, Apple Silicon | `YARA-2.0.2-macos-arm64.dmg` | the same app, from any folder |
| macOS 11+, Intel | `YARA-2.0.2-macos-x64.dmg` | the same app, from any folder |

**Installing:**
- **Windows:** run the setup. It installs for your user, without administrator rights, and adds YARA 2 to the Start menu. Remove it in **Settings → Apps**.
- **Linux `.deb`:** `sudo apt install ./YARA-2.0.2-linux-x64.deb`. Remove it with `sudo apt remove yara-2`.
- **macOS:** open the disk image and drag **YARA 2** to Applications. The app is not notarized: the first time, Control-click it and choose **Open**. On macOS 15 and later, allow it in **System Settings → Privacy & Security** instead.
- **Chromebook:** follow the [ChromeOS installation walkthrough](https://github.com/FreeTAKTeam/YARA/blob/main/docs/chromeos.md).

Installing, updating and removing YARA never touch your identity, messages or settings.

**If you installed an earlier YARA 2 with `install-linux.sh`,** remove that copy before installing the `.deb`, or it keeps opening instead: `~/.local/opt/yara-2/install-linux.sh --uninstall`. Your profile stays.

**Portable:**
- **Linux:** make the file executable (`chmod +x`), then open it.
- **Windows:** the first start unpacks the app into your local application data, which takes a moment. Later starts reuse it.
- **Your data on a stick:** make a folder named `YARA-data` beside the file and YARA keeps everything in it. Without that folder it uses the same profile as an installed YARA.
- With `YARA-data`, YARA runs separately from an installed YARA, so both can be open. Don't use the same identity in both at once.
- USB sticks formatted as exFAT or FAT can't restrict who reads your private key. Anyone with the stick has your identity.

## First start

If this computer has no YARA profile yet, YARA asks what to start with, with the best match already chosen:

| Found | Brings |
|---|---|
| The newest `yara-backup-*.zip` in Downloads, or beside a portable YARA | everything |
| The YARA profile of this user, for a portable YARA with its own `YARA-data` | everything |
| MeshChat | identity and messages |
| Sideband, Nomad Network, lxmd | identity |

Close the other app first, and don't keep using one identity in two apps at once. The other app's files are only read. A new identity is always offered too. Either way YARA connects to the R3AKT backbone server by default, unless what you brought has its own network settings.

**With an existing YARA profile** (`~/.yara`, or `%USERPROFILE%\.yara` on Windows), nothing is asked: YARA 2 opens on it. If YARA 1.x is running, YARA 2 opens on its daemon.

`YARA_MESHCHAT_IDENTITY` names a MeshChat identity file to import without asking, and `YARA_IMPORT_MESHCHAT=0` starts with a new identity without asking. `RUST_POC_STATE_DIR` and `RUST_POC_BIND` choose another profile folder and port.

**Needs:**
- **Linux:** glibc 2.35 or newer (Debian 12, Raspberry Pi OS Bookworm, Ubuntu 22.04 or newer), ALSA's `libasound.so.2` and a Vulkan driver (Mesa), on Wayland or X11. The `.deb` installs what is missing.
- **Windows:** Windows 10 or 11 with a Direct3D 12 or Vulkan graphics driver.
- **macOS:** macOS 11 Big Sur or newer (Metal).

## Known limits

- **Unsigned:** the builds are not signed by a developer certificate, so Windows SmartScreen and macOS Gatekeeper will warn. An antivirus may also be wary of the portable Windows file, because it unpacks itself.
- **No automatic updates:** About has **Check for Updates**.
- **macOS has no `YARA-data` folder:** the app always uses the profile in your home folder.
- **Sideband and Nomad Network messages** can't be imported, only the identity.
- **Images:** Low/Medium/High images are sent as JPEG instead of WebP.
- **Voice:** Codec2 700C, 450 and 450PWB clips can be saved but not played.
- **The mesh view on YARA 1.x's daemon:** when YARA 2 opens on an older daemon without the path table, the view shows interfaces only and says so; without announce aspects, every peer is a plain Peer.
- **Outside YARA's scope:** voice calls and NomadNet pages.

## What is checked

**Tested on Linux x64:**
- 104 automated tests of the client, and three tests against the Fabric v0.23.0 daemon with YARA's patches: every screen loads, two peers exchange a message that arrives once, and an imported identity and a restored backup start with their data.
- Fabric's own tests of the patched daemon, including the message that goes out on the next link. The 11 tests that need IPv6 could not run on the test machine.

**Tested with 2.0.1, not repeated** (the app and its installers have not changed):
- The first start in the packaged app: with nothing found, with a MeshChat profile (address and messages arrive, MeshChat's files unchanged), with a YARA backup, and with an existing profile (nothing asked).
- The `.deb` in clean Debian 12 and Ubuntu 22.04: it installs, starts on an existing profile without changing its identity, and leaves the profile when removed.
- The AppImage, including a restart from inside it and a `YARA-data` folder beside it. On an exFAT disk image, the data folder was tested with the app from the `.tar.gz`, not with the AppImage.
- Installing on Windows with the setup program.

**Not checked:**
- **A dropped connection between two real devices:** the fix is tested in Fabric's automated tests only.
- **Windows:** beyond installing 2.0.1 with the setup, nothing has been confirmed yet. The portable file has been built, not run.
- **macOS:** the disk images come from GitHub's macOS runners, which check the app's signature. Nobody has opened them by hand.
- **Raspberry Pi:** the packages have been built, not run.
- **Sideband, Nomad Network and lxmd:** their identities are found where those projects' source code puts them; not tried with real installations. Sideband's place on Windows and macOS is not confirmed.
- **Screen reader and physical radios,** goTenna included.

The bundled daemon is Fabric v0.23.0 (`de0d7cf7`), with YARA's contact-name, voice-send, path-wait and hub-command patches; its tag and commit are in `FABRIC_VERSION` in each download.

Coming from a build before 2.0.0, back up `~/.yara` first: the daemon may convert its database, and older YARA builds should not open a converted one.
