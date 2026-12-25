# Install YARA 2 on a Chromebook

This walkthrough uses the native Rune client and its bundled Reticulum daemon inside ChromeOS Linux (Crostini). You can try the app before installing it. You do not need Developer Mode, a separate daemon, or an SD card.

## 1. Enable Linux

In ChromeOS, select the time, then **Settings → About ChromeOS → Developers → Linux development environment → Set up**. Follow the prompts. Setup opens a Debian terminal. If the option is missing, check [Google’s setup guide](https://support.google.com/chromebook/answer/9145439?hl=en). A school or employer may restrict Linux.

Run these commands in the **Linux Terminal**.

```bash
uname -m
getconf GNU_LIBC_VERSION
```

Use the first result to choose the download. The [Linux bundle requirements](../native/yara-rune/README.md) specify glibc 2.35 or later. For example, `x86_64` and `glibc 2.36` meet the architecture and library requirements for Linux x64.

| First result | YARA 2 release asset suffix |
| --- | --- |
| `x86_64` | `-linux-x64.tar.gz` |
| `aarch64` | `-linux-arm64.tar.gz` (built for Raspberry Pi OS, unverified on ARM Chromebooks) |

If neither matches, stop here. These bundles require 64-bit Linux.

## 2. Prepare graphics and audio

```bash
sudo apt update
sudo apt install libvulkan1 mesa-vulkan-drivers vulkan-tools
vulkaninfo --summary | grep deviceName
```

A device named `llvmpipe` means Mesa offers CPU rendering. Try launching YARA even if this is the only device. An Intel GPU listed under OpenGL can coexist with software Vulkan. The [Linux launcher](../native/yara-rune/yara-2.sh) requires Vulkan, so forcing OpenGL will not help.

## 3. Download and unpack

1. Open [YARA releases](https://github.com/FreeTAKTeam/YARA/releases) in Chrome. Expand **Assets** on a YARA 2 release and download the archive matching the table. If the release lacks that archive, choose a YARA 2 release that includes it.
2. In **Files → Downloads**, rename the downloaded archive to `yara.tar.gz` and copy it directly into **Linux files**. This puts it in your Linux home directory.
3. In Terminal, run the block below. It creates a fresh folder and checks the extracted bundle.

```bash
work=$(mktemp -d "$HOME/yara-test.XXXXXX") &&
tar -xzf "$HOME/yara.tar.gz" -C "$work" --strip-components=1 &&
cd "$work" &&
./yara-2 --check-deps
```

Wait for **YARA 2: all dependencies found.** If ALSA is missing, run `sudo apt install libasound2` on Debian 12 or `sudo apt install libasound2t64` on Debian 13. Repeat `./yara-2 --check-deps`. This checks libraries and driver files. Launching the app tests whether the window actually renders.

## 4. Try YARA and install it

In the same terminal, run the launcher as your regular user.

```bash
./yara-2
```

Check that the window renders and responds. Open **Interfaces** to inspect the TCP connection. In **Messages → Announces**, look for peers. An empty list alone does not indicate an installation failure.

Quit YARA, then run the [per-user installer](../native/yara-rune/install-linux.sh) from the same directory.

```bash
./install-linux.sh
```

Search for **YARA 2** in the ChromeOS launcher. If the icon has not appeared, start the installed copy directly.

```bash
~/.local/bin/yara-2
```

For voice messages, enable **Allow Linux to access your microphone** in ChromeOS Linux settings.

## Troubleshooting

- **Archive missing or “Is a directory”** — Run `ls -ld ~/yara.tar.gz`. The path must point to the downloaded file. Check the spelling and extension in **Linux files**.
- **No Vulkan device or a blank window** — Run `vulkaninfo --summary` without the filter and launch YARA from Terminal to see errors. When reporting a problem, include the Chromebook model, YARA version, architecture, glibc version and Vulkan device or error.
- **Slow rendering with llvmpipe** — Set **Appearance → Glass effect** to **Off** if enabled. This may reduce CPU load.

To uninstall, quit YARA and run `~/.local/opt/yara-2/install-linux.sh --uninstall`. The installer preserves your profile in `~/.yara`. Removing the entire ChromeOS Linux environment also removes local Linux files, so back up your profile before doing that.
