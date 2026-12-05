---
title: "ShellRS user manual"
description: "An SSH host manager built on GPUI Kit: saved hosts, shared credentials, terminals, WinSCP-style SFTP and port forwarding. The window, the sidebar and quitting."
sidebar:
  label: Overview
  order: 0
---

An SSH host manager built on GPUI Kit, with saved hosts and groups, login credentials that several hosts can share, local terminals, multiple SSH terminals, a WinSCP-style dual-pane SFTP browser and SSH port forwarding.

The three icons after “ShellRS” in the title bar switch what the left sidebar shows: the host list, the port forwarding list or the credential list, with the one showing highlighted. Click the highlighted one again to hide the sidebar, as ⌘B (Ctrl+Shift+B on Windows and Linux) does. While the sidebar is hidden, clicking one of them shows the sidebar with that list, and ⌘B shows it with the list it showed last. The left sidebar’s visibility is saved automatically and restored on the next launch; it is shown on the first launch. Drag the sidebar’s right edge to resize it: it’s 280 pixels wide by default and can go down to 180, and the next launch keeps the width (see General → Window). The terminal icon right of the three opens a new local terminal (as ⌘T does). At the right of the title bar, from left to right, are the magnifier (find a saved host and connect), the lightning bolt (connect without saving a host), the theme button (switch between light and dark) and Settings (the gear). These buttons show only icons; hover over one to see what it does.

Only one ShellRS runs at a time: opening it again while it’s running brings the existing window to the front, and the newly launched copy quits. Two copies would each load the hosts into memory and write them back to the same database, overwriting each other’s changes. (Copies pointed at different data folders with `SHELLRS_DATA_DIR` count as different and can run side by side; so do the installed and portable copies on Windows, and the AppImage and portable copy on Linux.) To see two terminals or SFTP tabs side by side, drag a tab into a split.

On macOS, the close button at the top left of the window only hides ShellRS: open connections, SFTP transfers, port forwards and the external CLI keep running. Click the Dock icon to bring the window back with all its tabs. To actually quit, press ⌘Q or right-click the Dock icon and choose Quit. The menu bar is the same as in other Mac apps: the ShellRS menu has About, Settings, Hide ShellRS (⌘H), Hide Others (⌥⌘H), Show All and Quit, and the Window menu has Minimize (⌘M) and Zoom. On Linux, closing the window quits.

Windows quits when the window is closed by default. Turn on “Minimize to tray on close” under “Settings → General → Window” to hide the window instead, keeping connections, transfers and port forwards running. Click the tray icon or choose “Show window” from its context menu to restore the window. Choose “Quit” to exit; unsaved editor changes still ask for confirmation. Starting ShellRS again or using the system-wide show shortcut also restores the window. This option is off by default and appears only on Windows. If the tray icon cannot be created, ShellRS reports the error and keeps the window open.

When you quit (⌘Q / Ctrl+Shift+Q, the tray’s “Quit”, or closing the window on Windows and Linux) with any tab open (more than the start page), ShellRS first asks “Quit ShellRS? All open sessions and tabs will close.” It quits only when you click “Quit”. To skip the question, turn off “Confirm before quitting” under “Settings → General → Window”; unsaved files are always asked about. On macOS, quitting from the Dock and logging out or shutting down don’t ask.
