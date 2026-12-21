---
title: "ShellRS user manual"
description: "Save a host or connect once, open a terminal, transfer files and manage sidebars. Learn what closing the window does on each platform."
sidebar:
  label: Overview
  order: 0
---

ShellRS is an SSH host manager built on GPUI Kit. Open several terminals for one host, transfer files in a dual-pane SFTP browser or work in a local terminal.

Start by [installing ShellRS](download-and-updates.md). For a one-time login, click the lightning bolt at the top right for [Quick connect](quick-connect.md). To save a host for future use, follow these steps.

1. Click “+” above the host list on the left, or press ⌘N (Ctrl+Shift+N on Windows and Linux).
2. Select SSH and enter the address, port and [authentication details](hosts.md#authentication). If several hosts share a login, [create a credential](credentials.md#creating-a-credential) first.
3. Save the host, then double-click it to open a terminal. On the first connection, [verify the host key](terminal.md) before clicking “Trust and connect”.

**Common tasks**

| Task | Where to start |
| --- | --- |
| Find a saved host | Click the magnifier on the right of the title bar to [find a host](hosts.md#finding-hosts). |
| Switch lists | Use the [hosts](hosts.md), [port forwarding](port-forwarding.md) or [credentials](credentials.md) icon next to “ShellRS”. |
| Compare CPU, memory and disks across hosts | Click “System status” after the three list icons to open [Status](status.md). |
| Open a local terminal | Click the terminal icon next to “System status” or press ⌘T (Ctrl+Shift+T on Windows and Linux). Click the arrow beside the icon to [choose another shell](settings.md#terminal). |
| Work side by side | Drag a [tab](tabs.md) into a split or [open SFTP](sftp.md) to browse local and remote folders together. |
| Switch light and dark modes | Click the theme button on the right of the title bar. |
| Change preferences | Click the gear at the top right to open [Settings](settings.md). |

Hover over a title bar icon to see its purpose. Click the highlighted icon to hide the left sidebar or any list icon to show that list. ⌘B (Ctrl+Shift+B on Windows and Linux) toggles the last list you used. Hide buttons you don’t use under “Settings › Appearance › [Title bar buttons](settings.md#appearance)”.

The sidebar starts open at 280 pixels. Drag its right edge to resize it down to 180 pixels. Visibility and width carry over to the next launch. See “Settings › General › Window”.

**Opening ShellRS again**

Only one instance can use a data folder at a time. This prevents concurrent changes from overwriting each other. Launching ShellRS again brings the existing window forward and closes the new instance. Copies using different folders via `SHELLRS_DATA_DIR` can run together. Windows installed and portable copies and Linux AppImage and portable copies also use separate folders.

**Closing the window and quitting**

| System | Closing the window | Restore or quit |
| --- | --- | --- |
| macOS | Hides the window and keeps tabs, connections, SFTP transfers, forwards and the external CLI active. | Click the Dock icon to restore. Press ⌘Q or right-click the Dock icon and choose “Quit” to exit. |
| Windows | Quits by default. “Minimize to tray on close” keeps connections, transfers and forwards running. | Click the tray icon or choose “Show window” to restore. Choose “Quit” to exit. |
| Linux | Quits ShellRS. | Launch ShellRS again. |

The tray option appears only on Windows, under “Settings › General › Window”. When enabled, launching ShellRS again or using the global shortcut also restores the window. If the tray icon can’t be created, ShellRS reports the error and keeps the window open.

On macOS, the ShellRS menu also includes About, Settings, Hide ShellRS (⌘H), Hide Others (⌥⌘H) and Show All. The Window menu offers Minimize (⌘M) and Zoom.

With any tabs open, quitting via ⌘Q (Ctrl+Shift+Q on Windows and Linux), the tray or the window’s close button prompts “Quit ShellRS? All open sessions and tabs will close.” Click “Quit” to confirm. The start page alone doesn’t trigger this prompt.

Turn off “Confirm before quitting” under “Settings › General › Window” to skip this prompt. Unsaved files still require confirmation. On macOS, quitting from the Dock, logging out and shutting down skip confirmation.
