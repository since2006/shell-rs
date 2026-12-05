---
title: "Download and updates"
description: "ShellRS checks for a new version 30 seconds after it starts, then every 6 hours."
sidebar:
  order: 140
---

Packages are on [GitHub Releases](https://github.com/since2006/shell-rs/releases):

| System | First install | Automatic updates |
|---|---|---|
| macOS (a package each for Apple Silicon and Intel) | DMG; drag ShellRS into Applications | Yes |
| Windows x64 | Setup program, which installs for the current user into `%LOCALAPPDATA%\Programs\ShellRS`, with no administrator rights needed | Yes |
| Windows x64 portable | Zip; unzip it into any folder you can write to and run it, with its data in the `data` folder beside it (see “Windows portable” below) | Yes |
| Linux x64 | AppImage | Yes |
| Linux ARM64 (aarch64) | AppImage | Yes |
| Linux portable (one each for x64 and ARM64) | tar.gz; unpack it into any folder you can write to and run the `shellrs` inside, with its data in the `data` folder beside it (see “Linux portable” below) | Yes |

The Linux AppImages and portable copies need glibc 2.31 or newer (Ubuntu 20.04, Debian 11 and later), on x64 and ARM64 alike.

ShellRS checks for a new version 30 seconds after it starts, then every 6 hours. When there is one, it downloads and verifies it in the background, and then a green update button appears at the top right of the title bar. Click it: “What’s new” opens the changelog on the website, and “Restart to update” switches to the new version and reopens. Restarting closes open connections and stops transfers (keeping their progress for resuming) and port forwards; the dialog lists exactly which.

“Updates” in “Settings › About” has just three rows:

- **Current version**: below it, the current state (up to date, downloading, downloaded and so on); at the right, the version number and a button, normally “Check for updates”, which becomes “Restart to update…” once an update is downloaded. The build number and platform are in the version number’s tooltip.
- **Update channel**: Stable is for everyday use; Beta gets test versions early, and stable releases too when they come out. After you switch, ShellRS checks the new channel right away (with automatic updates off, it waits until you check by hand).
- **Automatic updates**: when this is off, ShellRS goes online only when you check by hand, and when it finds a new version, you decide whether to download it.

- **Verification**: the update manifest is signed with ShellRS’s release key, and the package is checked against the size and SHA-256 in the manifest; if any step doesn’t match, nothing is installed. On macOS, the new version’s developer signature is checked as well.
- **Privacy**: checking for updates sends only ShellRS’s version number, the operating system and the CPU architecture, nothing that could identify this computer or you. For anonymous usage statistics, see “Privacy”.
- **When automatic updates aren’t possible**: when ShellRS runs straight from the DMG or outside the Applications folder, you can’t write to where it’s installed, on Linux it’s neither run as the AppImage nor portable, on Windows it’s neither installed by the setup program nor portable, or it’s a development build you compiled yourself. The About page then says why, and offers “Open download page” when a new version is out.
- **Going back to an older version**: before the database is upgraded to a new schema, it’s backed up as `shellrs.db.v<old version>.bak`. An older version refuses to open a database with a newer schema, so as not to mess up data a newer version saved; to go back, rename the backup to `shellrs.db`.

## Windows portable

The portable copy is a zip (`ShellRS-<version>-windows-x86_64-portable.zip`) holding `shellrs.exe`, `shellrs-cli.exe`, `conpty.dll` and `OpenConsole.exe` (for local terminals) and an empty `data` folder: unzip it and run `shellrs.exe`, nothing to install. A `shellrs.exe` with a `data` folder beside it is portable: hosts, credentials, settings, `known_hosts`, pasted and generated private keys, the window’s place and update downloads all live in `data`, and nothing goes to `%APPDATA%`. The version number’s tooltip on the About page says “portable”.

- Unzip first: a `shellrs.exe` opened inside the zip has no `data` beside it, so it runs as an ordinary copy and keeps its data in `%APPDATA%\shellrs`.
- Keep it in a folder you can write to, such as `D:\Tools\ShellRS` or a USB stick, not in `Program Files` and not in a folder OneDrive or the like syncs. When the folder can’t be written to, it can’t update itself, and “Open download page” gives the portable zip.
- Don’t rename `shellrs.exe` (updates replace the file by that name) and don’t delete `data` (without it, the copy is no longer portable). A `data` folder in the installed copy’s folder doesn’t make that copy portable (uninstalling deletes the whole folder).
- Automatic updates download and verify in the background as for the installed copy; “Restart to update”, or quitting, swaps the files the zip holds (`shellrs.exe`, `shellrs-cli.exe` and the rest) and leaves `data` and `bin` alone. The old files are renamed to hidden names like `.shellrs.exe.old-…` and deleted once the new version has started.
- Use one portable folder from one Windows account at a time. It can run beside the installed copy, each with its own data and its own taskbar button.
- **Moving over from the installed copy**: quit both, then copy the files in `%APPDATA%\shellrs` into the portable copy’s `data`. Pasted and generated private keys switch to the copies in `data\keys` by themselves; on the same computer, saved passwords keep working.
- **What stays on the computer**:
  - Passwords and private key passphrases still go to Windows Credential Manager and don’t travel with the folder: on another computer you enter them again, and passwords saved on someone else’s computer stay there; leave the password empty (asked at each connection) to avoid that. The installed copy shares them: deleting a host or credential in one, or changing its address or username, can remove a password the other still uses, which that one then asks for again.
  - The PATH entry added when you install the external CLI, and Agent Skills (in your user folder).
  - The notification identity Windows records in the registry the first time ShellRS shows a system notification (`HKCU\Software\Classes\AppUserModelId\com.shellrs.ShellRS.Portable`).

## Linux portable

The portable copy is a tar.gz (`ShellRS-<version>-linux-x86_64-portable.tar.gz` for x64, `ShellRS-<version>-linux-aarch64-portable.tar.gz` for ARM64) that runs once unpacked, without the FUSE an AppImage needs, for systems that can’t run AppImages. It unpacks to a `ShellRS` folder holding the program `shellrs` and an empty `data` folder:

```sh
tar -xzf ShellRS-<version>-linux-x86_64-portable.tar.gz
./ShellRS/shellrs
```

A `shellrs` with a `data` folder beside it is portable: hosts, credentials, settings, `known_hosts`, pasted and generated private keys, the window’s place and update downloads all live in `data`, and nothing goes to `~/.local/share/shellrs`. The version number’s tooltip on the About page says “portable”. Like the AppImage, it carries only ShellRS itself and uses the system’s graphics drivers and fonts, so it needs the same system.

- Keep it in a folder you can write to, such as `~/Apps/ShellRS` or a USB stick. When the folder can’t be written to, it can’t update itself, and “Open download page” gives the portable tar.gz.
- Don’t rename `shellrs` (updates replace the file by that name) and don’t delete `data` (without it, the copy is no longer portable).
- Automatic updates download and verify in the background as for the AppImage; “Restart to update”, or quitting, swaps `shellrs` and leaves `data` alone. The old program is renamed to a hidden name like `.shellrs.old-…` and deleted once the new version has started.
- Use one portable folder from one user account at a time. It can run beside the AppImage, each with its own data.
- **Moving over from the AppImage**: quit both, then copy the files in `~/.local/share/shellrs` into the portable copy’s `data`. Pasted and generated private keys switch to the copies in `data/keys` by themselves; on the same computer, saved passwords keep working.
- **What stays on the computer**:
  - Passwords and private key passphrases still go to the system keyring (Secret Service) and don’t travel with the folder: on another computer you enter them again, and passwords saved on someone else’s computer stay there; leave the password empty (asked at each connection) to avoid that. The AppImage shares them: deleting a host or credential in one, or changing its address or username, can remove a password the other still uses, which that one then asks for again.
  - The link `~/.local/bin/shellrs` made when you install the external CLI (it points to this portable copy’s `shellrs`; install it again after moving the folder), and Agent Skills (in your user folder).
