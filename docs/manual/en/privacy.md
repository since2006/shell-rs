---
title: "Privacy"
description: "See what ShellRS sends for updates, promotions, sync and anonymous statistics, and how to stop reporting and clear pending counts."
sidebar:
  order: 150
---

Requests for updates, anonymous statistics and start page promotions exclude hosts, credentials, session content, commands, file names, paths and identifiers for you or your computer. Connections you initiate, sync and the [AI assistant](right-sidebar.md#ai-assistant) have separate data flows.

**To stop reporting**, turn off “Send anonymous usage statistics” in “Settings › About › Privacy”. It’s on by default. Turning it off also clears pending local counts.

| Purpose | Data and timing |
| --- | --- |
| [Update checks](download-and-updates.md) | Only the ShellRS version, operating system and CPU architecture. |
| Anonymous usage statistics | The events below go to [Aptabase](https://aptabase.com) to measure installs, daily active devices, version distribution and feature use. |
| Start page promotions | While the start page is visible, ShellRS requests promotions and images from shellrs.com at most once every 3 hours. The fields match update checks. There’s no switch. Failed requests leave this area empty. |

## Sync

With [sync](sync.md) enabled, ShellRS encrypts each file locally, including the computer name, operating system and ShellRS version.

For folder sync, your cloud drive client uploads the files ShellRS writes to the selected folder. For WebDAV or S3, ShellRS uploads directly to your server or bucket. Neither uses a ShellRS sync server.

## Statistics events

Every event includes the ShellRS version and OS name and version, such as macOS 15.1, Windows 10.0.22631 or Ubuntu 24.04.

| Event | When it’s sent |
| --- | --- |
| `app_installed` | First launch. The data folder stores the flag. Deleting or switching folders triggers a new report. |
| `app_started` | Every launch. |
| `app_active` | First activation each UTC day, without a second report on launch day. A hidden macOS window doesn’t count. |
| `usage` | After 4 hours from first use, counts are combined at the next launch, activation or use. |

The first three events also include the following fixed choices and ranges.

- CPU architecture and installation type (installer, portable, macOS app bundle, AppImage or other).
- Appearance, language, built-in light and dark theme names, whether the interface follows the theme and SFTP icon style (monochrome, color or classic color).
- Keyword highlighting, external CLI and automatic update switches, update channel and whether shortcuts have changed.
- Counts of hosts, credentials, port forwards and snippets, each grouped as 0, 1–5, 6–20, 21–100 or 100+.

`usage` records counts only. It excludes the content of each action.

| Category | Actions counted |
| --- | --- |
| SSH and SFTP | Successful SSH terminal connections, with separate counts for jumps, proxies, proxy commands, credentials, no password, quick and external connections. Successful SFTP connections, also counted by quick and external connections. |
| Other terminals and forwards | Local terminals opened, successful serial and Telnet connections, local, remote and dynamic forwards started. |
| Files | Opening SFTP file search, upload and download batches, terminal uploads and downloads via ZMODEM, XMODEM or YMODEM. |
| Editing and preview | Local and remote files opened in the editor, image and Markdown previews, opening in the default app or an external editor. |
| Right sidebar | Opening the 13 tools, messages to the AI assistant, commands it runs (background and terminal separately), local terminals created in Projects. |
| Terminal | Sending snippets or history entries, finding text and notifications from programs, bells and keywords. |
| External CLI | `exec`, `exec --terminal`, `upload`, `download`, `sync`, `hosts`, `credentials` |
| Settings | Enabling or disabling keyword highlighting and the external CLI. |
| Import and export | Imports from `~/.ssh/config`, `~/.ssh/known_hosts`, Tabby, Xshell, MobaXterm, SecureCRT and electerm. Exports to SSH config. Each operation counts once regardless of host count. |

## Storage and sending

Counts persist in `analytics.json` in the data folder across restarts. Failures don’t interrupt offline or intranet use. ShellRS retries after 1 minute, doubling the delay up to 6 hours. Retries occur only while you’re using ShellRS.

Aptabase infers the country and region from the request’s IP address but doesn’t store the IP. It tells devices apart by a hash of the IP and User-Agent with a random salt that changes every day, so it can’t follow the same device across days.

Development builds you compile yourself don’t send statistics, and neither does the external CLI (the `shellrs` command) itself.
