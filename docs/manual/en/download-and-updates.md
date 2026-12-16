---
title: "Download and updates"
description: "Pick an installer for your OS and processor, check for updates and move data to a portable copy on Windows or Linux."
sidebar:
  order: 140
---

Download the package for your system and processor from [GitHub Releases](https://github.com/since2006/shell-rs/releases). The Linux AppImages and portable copies need glibc 2.31 or newer (Ubuntu 20.04, Debian 11 and later), on x64 and ARM64 alike.

| System | First installation | Automatic updates |
| --- | --- | --- |
| macOS | Open the DMG for Apple Silicon or Intel. Drag ShellRS to Applications. | Yes |
| Windows x64 | Run the installer. It installs in `%LOCALAPPDATA%\Programs\ShellRS` for the current user without administrator rights. | Yes |
| Windows x64 [portable](#windows-portable) | Extract the zip to a writable folder and run it. Data goes in the adjacent `data` folder. | Yes |
| Linux x64 | AppImage | Yes |
| Linux ARM64 (aarch64) | AppImage | Yes |
| Linux [portable](#linux-portable) (x64, ARM64) | Extract the tar.gz to a writable folder and run `shellrs`. Data goes in `data` next to it. | Yes |

**Checking for and installing updates**

ShellRS checks for a new version 30 seconds after it starts, then every 6 hours. When there is one, it downloads and verifies it in the background, and then a green update button appears at the top right of the title bar.

**Restarting closes connections and stops transfers and port forwards.** Resume progress is preserved. Check the affected items in the dialog before confirming.

1. Click the green update button. Select “What’s new” to read the changelog.
2. Choose “Restart to update”. After confirmation ShellRS installs the new version and reopens.

Use “Settings › About” to check manually or change how updates work.

| Option | Purpose |
| --- | --- |
| Current version | Check the status and version. “Check for updates” changes to “Restart to update…” once the download finishes. The build number and platform are in the version number’s tooltip. |
| Update channel | Stable is for everyday use. Beta includes preview and stable releases. After you switch, ShellRS checks the new channel right away (with automatic updates off, it waits until you check by hand). |
| Automatic updates | When off, the updater connects only on request. You decide whether to download a new version. |

ShellRS verifies the manifest signature with its release key and checks the package size and SHA-256 against the manifest. macOS also checks the developer signature. If any check fails, installation stops.

Update checks send only the ShellRS version, OS and CPU architecture, with no user or device identifiers. See [Privacy](privacy.md) for anonymous statistics.

**When automatic updates are unavailable**

Check About for the reason. Use “Open download page” when an update is available in any of these cases.

- On macOS, you’re running directly from the DMG or outside Applications.
- You’re using a build other than the Windows installer, Linux AppImage or a portable package on either system.
- The installation folder isn’t writable or you compiled a development build.

**Keep a separate copy of your current database before downgrading.** Before the database is upgraded to a new schema, it’s backed up as `shellrs.db.v<old version>.bak`. Older versions refuse to open newer schemas. Quit ShellRS and rename the matching backup to `shellrs.db`. Only data present at backup time will be available.

## Windows portable

Download `ShellRS-<version>-windows-x86_64-portable.zip`. It includes `shellrs.exe`, `shellrs-cli.exe`, `conpty.dll` and `OpenConsole.exe` for local terminals, plus an empty `data` folder.

**Extract the entire archive first.** Running `shellrs.exe` inside the zip hides the adjacent `data` folder from ShellRS. It writes to `%APPDATA%\shellrs` instead.

1. Keep it in a folder you can write to, such as `D:\Tools\ShellRS` or a USB stick, not in `Program Files` and not in a folder OneDrive or the like syncs.
2. Keep `data` and the original program name. Run `shellrs.exe`. The version number’s tooltip on the About page says “portable”.

The portable copy keeps hosts, credentials, settings, `known_hosts`, pasted and generated keys, window position and update downloads in `data`, outside `%APPDATA%`. Deleting `data` disables portable mode. A `data` folder in the installed copy’s folder doesn’t make that copy portable (uninstalling deletes the whole folder).

**Migrating from the installed copy**

Use one portable folder from one Windows account at a time. It can run beside the installed copy, each with its own data and its own taskbar button.

1. Quit both copies of ShellRS.
2. Copy the files from `%APPDATA%\shellrs` to the portable `data` folder. Managed keys point to `data\keys` automatically. Saved passwords still work on the same computer.

**What stays on this computer**

- Passwords and passphrases remain in Windows Credential Manager. Enter them again on another computer. To avoid leaving a password on someone else’s computer, leave it blank and enter it at each login.
- Both copies share Credential Manager. Deleting a host or credential or changing an address or username in either copy may remove a password the other uses. Enter it again when prompted.
- The PATH entry added when you install the external CLI, and Agent Skills (in your user folder).
- The notification identity Windows records in the registry the first time ShellRS shows a system notification (`HKCU\Software\Classes\AppUserModelId\com.shellrs.ShellRS.Portable`).

**Updating the portable copy**

Keep the name `shellrs.exe` so updates can replace it. After background download and verification, “Restart to update” or quitting replaces the packaged files, including `shellrs.exe` and `shellrs-cli.exe`. The `data` and `bin` folders stay intact. The old files are renamed to hidden names like `.shellrs.exe.old-…` and deleted once the new version has started.

When the folder can’t be written to, it can’t update itself, and “Open download page” gives the portable zip.

## Linux portable

If FUSE is unavailable, use the portable archive instead of an AppImage. Choose `ShellRS-<version>-linux-x86_64-portable.tar.gz` for x64 or `ShellRS-<version>-linux-aarch64-portable.tar.gz` for ARM64. Like the AppImage, it carries only ShellRS itself and uses the system’s graphics drivers and fonts, so it needs the same system.

Extract to a writable folder such as `~/Apps/ShellRS` or a USB drive. Replace `<version>` in this x64 example with the release number.

```sh
tar -xzf ShellRS-<version>-linux-x86_64-portable.tar.gz
./ShellRS/shellrs
```

The resulting `ShellRS` folder contains `shellrs` and an empty `data` folder. The version number’s tooltip on the About page says “portable”.

Don’t rename `shellrs` (updates replace the file by that name) and don’t delete `data` (without it, the copy is no longer portable). Hosts, credentials, settings, `known_hosts`, pasted and generated keys, window position and update downloads stay in `data`, outside `~/.local/share/shellrs`.

**Migrating from the AppImage**

Use one portable folder from one user account at a time. It can run beside the AppImage, each with its own data.

1. Quit the AppImage and portable copies.
2. Copy the contents of `~/.local/share/shellrs` into the portable `data` folder. Keys automatically use the copies in `data/keys`. Saved passwords work on the same computer.

**What stays on this computer**

- Passwords and passphrases stay in the system keyring (Secret Service). Reenter them on another computer. On a borrowed computer, leave the password empty to be prompted each time.
- Both copies share the keyring. Deleting hosts or credentials or changing addresses or usernames may remove a password the other copy needs. The next connection will prompt for it.
- Agent Skills stay in the user folder. The CLI link `~/.local/bin/shellrs` points to the portable `shellrs`. Reinstall the CLI after moving that folder.

**Updating the portable copy**

ShellRS downloads and verifies updates in the background. “Restart to update” or quitting replaces `shellrs` and leaves `data` intact. The old program is renamed to a hidden name like `.shellrs.old-…` and deleted once the new version has started. When the folder can’t be written to, it can’t update itself, and “Open download page” gives the portable tar.gz.
