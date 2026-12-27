# Install YARA 2 on a Chromebook

This walkthrough uses the native Rune client and its bundled Reticulum daemon inside ChromeOS Linux (Crostini). You do not need Developer Mode, a separate daemon, or an SD card.

## 1. Enable Linux

In ChromeOS, select the time, then **Settings → About ChromeOS → Developers → Linux development environment → Set up**. Follow the prompts. Setup opens a Debian terminal. If the option is missing, check [Google’s setup guide](https://support.google.com/chromebook/answer/9145439?hl=en). A school or employer may restrict Linux.

Run these commands in the **Linux Terminal**.

```bash
uname -m
getconf GNU_LIBC_VERSION
```

Use the first result to choose the download. The [Linux requirements](../native/yara-rune/README.md) specify glibc 2.35 or later. For example, `x86_64` and `glibc 2.36` meet the architecture and library requirements for Linux x64.

| First result | YARA 2 release asset suffix |
| --- | --- |
| `x86_64` | `-linux-x64.deb` |
| `aarch64` | `-linux-arm64.deb` (built for Raspberry Pi OS, unverified on ARM Chromebooks) |

If neither matches, stop here. YARA 2 requires 64-bit Linux.

## 2. Download and install

1. Open [YARA releases](https://github.com/FreeTAKTeam/YARA/releases) in Chrome. Expand **Assets** on a YARA 2 release and download the `.deb` matching the table. Releases before 2.0.1 have no `.deb`.
2. In **Files → Downloads**, rename the download to `yara.deb` and copy it directly into **Linux files**. This puts it in your Linux home directory.
3. In Terminal, run:

```bash
sudo apt update
```

```bash
sudo apt install ~/yara.deb
```

This also installs the graphics (Vulkan) and audio libraries YARA needs.

## 3. Start YARA

Search for **YARA 2** in the ChromeOS launcher. If the icon has not appeared, start it from the Terminal.

```bash
yara-2
```

On the first start, YARA asks what to start with. Press **Start YARA** to accept its choice. Then check that the window renders and responds, open **Interfaces** to inspect the TCP connection, and look for peers in **Messages → Announces**. An empty list alone does not indicate an installation failure.

For voice messages, enable **Allow Linux to access your microphone** in ChromeOS Linux settings.

## Troubleshooting

- **“Unsupported file” from apt** — Run `ls -l ~/yara.deb`. The path must point to the downloaded file. Check the spelling and extension in **Linux files**.
- **No Vulkan device or a blank window** — Run `sudo apt install vulkan-tools` and `vulkaninfo --summary`, and launch YARA from Terminal to see errors. A device named `llvmpipe` means Mesa offers CPU rendering, which is enough. When reporting a problem, include the Chromebook model, YARA version, architecture, glibc version and Vulkan device or error.
- **Slow rendering with llvmpipe** — Set **Appearance → Glass effect** to **Off** if enabled. This may reduce CPU load.

To uninstall, quit YARA and run `sudo apt remove yara-2`. Your profile stays in `~/.yara`. If you installed an earlier YARA 2 with `install-linux.sh`, remove that copy with `~/.local/opt/yara-2/install-linux.sh --uninstall`, or it keeps opening instead. Removing the entire ChromeOS Linux environment also removes local Linux files, so back up first with **Manage identities → Export all data**.
