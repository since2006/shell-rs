---
title: "Privacy"
description: "ShellRS never sends hosts, credentials, session content, commands, file names or paths, or any identifier that could identify this computer or you."
sidebar:
  order: 150
---

ShellRS never sends hosts, credentials, session content, commands, file names or paths, or any identifier that could identify this computer or you. ShellRS itself goes online for only these three things (besides connecting to your hosts, and when you use the AI assistant; see [“AI assistant”](right-sidebar.md#ai-assistant)):

- **Checking for updates**: sends only ShellRS’s version number, the operating system and the CPU architecture; see “Download and updates”.
- **Anonymous usage statistics**: sent to [Aptabase](https://aptabase.com) to learn how many installs there are, how many devices use ShellRS each day, how the versions are spread, and which features are used most. “Send anonymous usage statistics” in “Settings › About › Privacy” is on by default; turn it off and nothing more is sent, and the counts collected on this computer are cleared too.
- **Promotions on the start page**: while the start page shows, at most every 3 hours, ShellRS reads the promotions and their pictures from shellrs.com (the pictures are on shellrs.com too), sending only ShellRS’s version number, the operating system and the CPU architecture, as the update check does. There is no switch; when they can’t be read, none show.

## Sync

With Sync on, ShellRS writes your data, encrypted, to the folder you chose (the cloud drive’s own app uploads it) or uploads it to the WebDAV server or S3 bucket you entered; ShellRS connects to no sync server of its own. The files are encrypted whole, the device’s name (the computer’s), system and ShellRS version included; see “Sync”.

## Statistics events

Every statistics event carries ShellRS’s version number and the operating system’s name and version (such as macOS 15.1, Windows 10.0.22631, Ubuntu 24.04). There are only four events:

| Event | When it’s sent |
|---|---|
| `app_installed` | Once, on the first launch. The data folder records that it was reported; a different data folder, or deleting it, reports it again |
| `app_started` | Every launch |
| `app_active` | The first time each day (UTC) the window comes to the front; not again on the day ShellRS started. On macOS, a closed window with ShellRS left in the background doesn’t count |
| `usage` | How many times each feature was used: once 4 hours have passed since the first use, summed up into one event at the next launch, activation or use |

The first three carry these settings and counts, each with a fixed set of possible values: CPU architecture, how ShellRS was installed (setup program, portable, macOS app bundle, AppImage or other), appearance, interface language, light and dark themes (names of built-in themes), whether the interface matches the theme, whether highlighting, the external CLI and automatic updates are on, the update channel, whether any shortcut was changed, the SFTP icon style (monochrome or color), and how many hosts, credentials, port forwards and snippets are saved (only as a band: 0, 1-5, 6-20, 21-100, 100+).

`usage` has only counts, no content. It counts: SSH terminals connected (also counted separately for jump hosts, proxies, proxy commands, credentials, no password, quick connections and external connections), SFTP connected (also counted for quick connections and external connections), opening SFTP’s Find files, local terminals, serial terminals connected, Telnet terminals connected, port forwards started (local, remote, dynamic), upload and download batches, ZMODEM, XMODEM and YMODEM uploads and downloads in terminals, the editor opening local and remote files, previews of images and Markdown, opening files with the default app and editing them in the external editor, opening each of the thirteen right sidebar tools, messages sent to the AI assistant and the commands it ran (counted apart in the background and in the terminal), opening a new local terminal in Projects, snippets and history commands sent to the terminal, terminal find, notifications (program, bell, keyword), the external CLI’s `exec`, `exec --terminal`, `upload`, `download`, `sync`, `hosts` and `credentials` commands, turning highlighting and the external CLI on and off, and importing hosts from `~/.ssh/config`, `~/.ssh/known_hosts`, Tabby, Xshell, MobaXterm, SecureCRT or electerm, and exporting them as an SSH config (how often, not how many hosts).

## Storage and sending

- Counts are first kept in `analytics.json` in the data folder, so quitting doesn’t lose them, and they’re sent later. Being offline or on an intranet doesn’t get in the way: when sending fails, ShellRS waits 1 minute, then doubles the wait each time up to 6 hours, and retries only while you’re using ShellRS, sending no requests while it’s idle.
- Aptabase infers the country and region from the request’s IP address but doesn’t store the IP. It tells devices apart by a hash of the IP and User-Agent with a random salt that changes every day, so it can’t follow the same device across days.
- Development builds you compile yourself don’t send statistics, and neither does the external CLI (the `shellrs` command) itself.
