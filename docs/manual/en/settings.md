---
title: "Settings"
description: "Adjust appearance, terminal and SFTP defaults, compare keyboard shortcuts by platform, and manage window behavior, proxies and the app lock."
sidebar:
  order: 60
---

Click the gear at the top right or press ⌘, (Ctrl+, on Windows and Linux) to open Settings or switch to its existing tab.

Search or select a category on the left and edit it on the right. Drag the divider to resize the list. Most changes apply immediately and persist in `settings.json` in the data folder. Some affect only new tabs or the next launch. See [AI assistant](right-sidebar.md#ai-assistant) and [Cloud sync](sync.md) for their settings.

## Appearance

**Interface**

| Option | Default | Choices and effects |
| --- | --- | --- |
| Language | System | Choose 简体中文, English or 日本語. System selects Simplified Chinese for Chinese, Japanese for Japanese and English otherwise. Window text, tabs, search hints and CLI output switch immediately. Existing terminal messages and notifications stay unchanged. |
| Appearance | System | Select Light, Dark or follow system changes. The title bar theme button updates this setting too. |
| Interface font size | 14 px on Windows, 16 px elsewhere | 12–20 px. Text and spacing scale together. Title bar and right toolbar buttons stay at 32 px with 16 px icons. Set terminal size under “Terminal › Font”. |
| Compact mode | Off | Reduces title bar height from 34 to 28 px, trims 6 px from the status bar and narrows the right toolbar. Both toolbars use 24 px buttons with 14 px icons. |

**Linux window title bar**

Enable “Use system title bar” on Linux if moving, resizing or snapping windows fails. Changes take effect immediately.

- By default, ShellRS draws the themed title bar, shadow and rounded corners. Button positions follow the desktop. Drag the bar to move, double-click to maximize or restore and drag edges or corners to resize.
- When enabled, the desktop draws the title bar and buttons in system colors. The ShellRS toolbar moves below it without window buttons.
- X11 without a compositor always uses desktop decorations. GNOME provides no system title bar, so enabling this has no effect there.

**Title bar buttons**

The title bar’s buttons sit in two rows, “In the title bar” and “Not shown”, in title bar order. Click an icon to move it to the other row; the title bar changes at once. “Restore defaults” in this group shows every button again.

- You can hide Hosts, Port forwarding, Credentials, System status, New local terminal, More local terminals (the ⌄ beside New local terminal), Find a host, Temporary connection and the light / dark switch. Settings always shows, and so does the update button when an update is ready.
- Hidden commands are still reachable: ⌘B (Ctrl+Shift+B on Windows and Linux) opens the left sidebar with the last list, ⌘T (Ctrl+Shift+T on Windows and Linux) opens a local terminal, ⌘P (Ctrl+Shift+P on Windows and Linux) opens Find a host, “Show on Status” in a host’s context menu opens the status page, and “Appearance” above switches between light and dark.
- Temporary connections and More local terminals open only from the title bar. With a list’s button hidden, you can’t switch to that list; show the button here again when you need it.

**Themes**

In “Appearance › Theme”, pick a theme for light mode on the left and dark mode on the right. Matching themes appear first, followed by “Dark themes” or “Light themes”. Paired variants share a row in the first lists. Each card previews the theme. A blue check marks the selection.

| Appearance | Default theme | Other built-in themes |
| --- | --- | --- |
| Light | ShellRS Light | Solarized Light, Tokyo Day, Catppuccin Latte, Flexoki Light, One Half Light, Gruvbox Light, Kanagawa Lotus, Rosé Pine Dawn, Everforest Light |
| Dark | ShellRS Dark | Solarized Dark, Tokyo Night, Catppuccin Mocha, Flexoki Dark, One Half Dark, Gruvbox Dark, Kanagawa Wave, Dracula, Nord |

Each mode has 10 themes. By default only terminals and the built-in editor use the theme, syntax highlighting included. The interface stays neutral gray or charcoal. “Match interface to theme” applies the background and text colors to sidebars, tabs and dialogs, plus green, yellow and red for success, warnings and errors.

When a light interface uses a dark theme or vice versa, only terminals and the built-in editor change colors even with this option enabled.

Changing appearance from the system or title bar switches themes. All terminals and font and highlighting previews update immediately. Programs like vim receive the current theme’s background color. Custom themes, imports and per-host themes aren’t available.

**Light and dark background images**

1. Under “Image” click “Choose image…” for the appropriate appearance. Selecting a PNG, JPEG, WebP, GIF or another supported image turns on “Enabled”.
2. Adjust “Transparency” from 0 to 100% (default 30%). Higher values reveal more of the image. Lower values improve text contrast. The preview uses the selected theme and reports unreadable images.
3. Switch off “Enabled” to hide the image temporarily. Click × to clear it.

Images switch with the appearance. The image appears only in terminals (each terminal, and each pane of a split, is covered on its own, scaled to fill and cropped), not in the sidebars, tab bar or settings. Where a program sets its own background color (tmux’s status bar, a vim color scheme’s background, reversed text), it covers the image as usual.

ShellRS copies each image into `backgrounds/` in the data folder. Moving or deleting the original is safe. Replacing or clearing the image removes the copy.

## Terminal

**Font**

| Option | Default | Range |
| --- | --- | --- |
| Font family | System monospace, Menlo on macOS | Installed monospaced fonts only. Missing fonts fall back to the default. |
| Font size | 13 px | 10–28 px |
| Line height | 1.54 times font size, about 20 px at the default size | 1.0–2.0 times font size |

Changes apply to all open terminals. The preview below lays out letters, digits, easily confused characters, symbols, Chinese, box drawing and a command line the way the terminal does. Box drawing (such as the borders between tmux panes) and block characters are drawn by ShellRS to fill their cells rather than taken from the font, so they join up in every direction at any font and line height.

**Interaction**

| Option | Default | Behavior |
| --- | --- | --- |
| Copy on select | Off | Release the mouse to copy a selection automatically. A click with no selection leaves the clipboard alone. |
| Right-click | Show menu | Also supports Paste (⌘V) or Do nothing. With either of the last two, the menu’s Copy, Paste, Select all, Find and Clear screen are still on their shortcuts, and Open SFTP and Reconnect are in the tab’s context menu. |
| Middle-click | Do nothing | Same options as right-click. Paste uses the clipboard even on Linux, independent of the current selection. |
| Cursor style | Block | Underline or Bar are also available. |
| Cursor blinking | On | Disable for a steady cursor. Software rendering always disables blinking. |
| Confirm before closing tabs | On | Prompts for terminals and SFTP. See [Tabs](tabs.md#confirm-before-closing-tabs) for exceptions. |

Changes apply immediately and persist. If tmux, vim or another program captures the mouse, hold Shift while right- or middle-clicking. Program-specific cursor settings override these preferences until the program restores defaults.

**Sidebar tools**

Remote tools appear in two rows, “In the sidebar” and “Not shown”. Hover for a description. GPU/NPU and Kubernetes start hidden. Unsupported tools stay hidden.

- Click an icon or drag it between rows to change visibility. Hiding the active tool collapses the sidebar. If all tools are hidden, return here to restore them.
- Drag an icon to the line before or after another icon to reorder it. Drop it in empty space on its own row to move it to the end.
- “Restore defaults” at the top right of this group restores only these tools, their order included, while the page’s reset button at the top right restores the whole page.

Local terminals keep Snippets, Projects and Files in that order. Projects appears only locally. See [Right sidebar](right-sidebar.md).

**Local terminal**

“Shell” applies to new and restarted terminals. Enter a path or command with optional arguments, such as `/bin/zsh -l` or `pwsh.exe -NoLogo`. Quote paths with spaces. Windows requires double quotes. Running terminals keep their current shell.

| System | When blank | Menu choices |
| --- | --- | --- |
| macOS, Linux | User’s login shell | Installed zsh, bash, sh, fish, nu and pwsh, including Homebrew installations. |
| Windows | PowerShell 7, Windows PowerShell, then cmd.exe | PowerShell 7 and Git Bash if installed, Windows PowerShell, cmd.exe and each WSL distribution. |

Use “Choose file…” for csh, ksh, dash or other unlisted programs. A shell without arguments, such as `/bin/bash` or `zsh`, starts as a login shell and reads files such as `~/.zprofile`. Programs and commands with arguments run as written.

To use another shell now and then, leave this setting alone and click the arrow beside the terminal icon in the title bar. Its menu lists the same shells and checks for them each time it opens. A terminal opened this way keeps its shell when restarted. The terminal icon, ⌘T and Projects still use the shell set here. WSL starts in the distribution’s home folder.

**Turning off “Keep terminal output” deletes all retained output.** It’s enabled by default. See [Projects](right-sidebar.md#projects).

## SFTP

**Transfers and local folder**

- “Transfers › Maximum concurrent transfers” allows 1–10 files per batch (default 3). Others wait in the queue. Each SFTP tab and Files sidebar has a separate limit. Changes apply starting with the next file.
- “Local folder › Default folder” affects new tabs only. Enter a path (`~` means home) or click “Choose folder…”. Blank, missing or inaccessible folders fall back to home. “Home folder” still goes home.

**Opening files**

There’s no external editor configured by default. **Every save in an external editor automatically uploads the remote file.** See [Opening files in other apps](sftp.md#opening-files-in-other-apps).

1. Enter a command such as `code` or `subl -n` under “External editor”. Quote paths containing spaces. “Choose program…” accepts an `.app` on macOS or an `.exe` on Windows.
2. Right-click a file and choose “Edit in external editor”. ShellRS appends the file path to the command, copying remote files locally first. Clearing the setting removes the menu item.

“Temporary folder” defaults to the system temp folder, usually `C:\Users\<name>\AppData\Local\Temp` on Windows. Enter a full path (`~` means home) or click “Choose folder…”. Missing folders are created. Opening a file reports errors if the folder is unusable. Changes affect only new copies.

Remote files opened in another app each get a folder under `ShellRS-open-…`. Closing the tab or terminal removes the copy. Leftovers are removed the first time you open a remote file after restarting. Other folders stay intact.

**Files sidebar and file lists**

| Option | Default | Effect |
| --- | --- | --- |
| Detect folder reporting | On | Files checks the remote shell when opened and offers to set up folder reporting. This also sets the initial “Follow” state on hosts where it hasn’t been changed. Disable to skip detection and prompts. You can still enable following in the status bar. |
| Pane order | Local on the left, remote on the right | “Remote on the left, local on the right” swaps both panes, including their toolbars, paths and status bars. Open tabs keep pane widths. The queue and Files sidebar stay unchanged. |
| Icon style | Color | Monochrome uses gray line icons like the rest of the interface. The preview below shows a few examples in the chosen style. Changes apply at once to the file lists of every SFTP tab and to the upload and download confirmations. |

With color icons, every folder has the same yellow icon. Files are sorted into scripts and programs, code, configuration, Docker files, archives and disk images, images, audio and video, documents, keys and certificates, databases, and everything else (logs, plain text and so on), with one icon for each. The type comes from the file’s name and extension, whatever their case. A link’s icon has a small arrow at its bottom left. Color icons are from [Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme) (MIT).

## Highlighting

Enable highlighting to edit expressions, colors and notifications with a live preview. See [Highlighting in the terminal](terminal.md#keyword-highlighting) for rule priority and notification intervals.

## Keyboard shortcuts

Shortcuts are grouped by General, Tabs, Terminal and Editor. Changes take effect immediately in menus and tooltips.

1. Click a binding and press a new combination at “Press a key combination”. Press Esc or click elsewhere to cancel.
2. If another shortcut in the same scope or a built-in action already uses the combination, check the conflict message and reassign or disable the other binding first.
3. Disable a shortcut at the end of its row. “None” appears until you click again. Restore an individual default or click “Reset All”.

Use ⌘, ⌥ or ⌃ (Ctrl or Alt on Windows and Linux), F1–F12, or Shift with Insert, Delete, Home, End, PageUp or PageDown. For “Switch to tab 1…9”, enter any modified digit to change all nine.

**Default shortcuts**

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| New host | ⌘N | Ctrl+Shift+N |
| New group | ⌘⇧N | Ctrl+Shift+G |
| Open settings | ⌘, | Ctrl+, |
| Toggle left sidebar | ⌘B | Ctrl+Shift+B |
| Toggle right sidebar | ⌘⌥B | Ctrl+Alt+B |
| Toggle Files | ⌘⌥F | Ctrl+Alt+F |
| Toggle compose pane | ⌘⇧E | Ctrl+Shift+E |
| Maximize, restore window | ⌃⌘↑, ⌃⌘↓ | Unassigned. Use Win+↑, Win+↓ |
| Show or hide ShellRS (system-wide) | Unassigned | Unassigned |
| Find a host | ⌘P | Ctrl+Shift+P |
| Increase, decrease, reset interface size | ⌘=, ⌘-, ⌘0 | Ctrl+=, Ctrl+-, Ctrl+0 |
| Quit | ⌘Q | Ctrl+Shift+Q |
| New local terminal | ⌘T | Ctrl+Shift+T |
| Duplicate session | ⌘⇧D | Ctrl+Shift+D |
| Open SFTP | ⌘⇧S | Ctrl+Shift+S |
| Reconnect | ⌘⇧R | Ctrl+Shift+R |
| Close tab | ⌘W | Ctrl+Shift+W |
| Next, previous tab | ⌘⇧], ⌘⇧[ | Ctrl+Tab, Ctrl+Shift+Tab |
| Switch to tab 1…9 | ⌘1…⌘9 | Alt+1…9 |
| Terminal copy, paste | ⌘C, ⌘V | Ctrl+Shift+C, Ctrl+Shift+V |
| Terminal select all, find | ⌘A, ⌘F | Ctrl+Shift+A, Ctrl+Shift+F |
| Find next, previous | ⌘G, ⌘⇧G | F3, Shift+F3 |
| Clear screen | ⌘K | Ctrl+Shift+K |
| Page up, down | Shift+PageUp, Shift+PageDown | Shift+PageUp, Shift+PageDown |
| Increase, decrease, reset terminal font size | ⌘=, ⌘-, ⌘0 | Ctrl+=, Ctrl+-, Ctrl+0 |
| Save in editor | ⌘S | Ctrl+S |

Tab navigation wraps within the active group. 9 always selects the last tab. Duplicate session, Open SFTP and toggling Files target the active remote terminal even with focus in the sidebar.

**Shortcut scope**

Terminal and editor bindings can reuse general shortcuts and take precedence there. ⌘=, ⌘- and ⌘0 (Ctrl on Windows and Linux) adjust or reset terminal size in 1 px steps or interface size elsewhere in 2 px steps. The ranges above apply, and changes persist.

In a terminal, Ctrl plus a single letter goes to the shell, including tmux’s Ctrl+B and bash’s Ctrl+W. General bindings of this kind apply only outside terminals and are marked in Settings. Defaults use Ctrl+Shift on Windows and Linux and ⌘ on macOS to avoid conflicts.

- Windows and Linux reserve Shift+Insert for paste and Ctrl+Insert for copy in terminals.
- On macOS, the menu bar reserves ⌘H for Hide ShellRS, ⌥⌘H for Hide Others and ⌘M for Minimize. You can’t reassign them here.
- [SFTP file list](sftp.md#shortcuts) and image preview shortcuts and fixed keys such as Enter, arrows, Tab and Esc can’t be changed here.

**System-wide shortcut**

“Show or hide ShellRS (system-wide)” is unassigned by default. It brings ShellRS forward from another app or hides it if active (minimizes on Windows and Linux).

**This combination takes effect in every app.** Avoid common keys such as ⌘Space and ⌃Space for input sources. A combination another app already uses is refused, though macOS can’t always tell. No Accessibility permission is needed.

Linux supports this shortcut only on X11. On Wayland, bind a desktop shortcut to launch ShellRS. Launching it again brings the existing window forward.

## External CLI

Enable access, install `shellrs` or update Agent Skills here. Review [permissions](external-cli.md#enabling-and-installing) before enabling it. For commands and error codes see [External CLI](external-cli.md).

## General

Under “General › Window”, “Remember window size” and “Remember window position” restore the size, maximized state, screen and position on the next launch. Both default to on. Full screen restores to the previous windowed size.

| Display change | Window behavior |
| --- | --- |
| Previous display disconnected | Center on the main display. |
| Resolution or scaling changed | Move the window back on screen and shrink it if needed. |
| Default size won’t fit on first launch or with size memory off | Open maximized and restore to a size that fits, for example on a 1920 × 1080 display at 150%. |

Closing the window or quitting saves its size and position in `window.json` in the data folder. After a crash or forced quit the last normal close determines placement.

Sidebar widths persist in `settings.json`. “Restore defaults” under “Sidebar widths” or resetting the page restores 280 px on the left, 320 px on the right and 420 px for the AI assistant.

“Confirm before quitting” defaults to on. “Minimize to tray on close” is Windows-only and off by default. See the [overview](index.md).

### Proxy

“General › Network › Proxy” controls update checks and downloads, WebDAV and S3 sync, the AI assistant, anonymous statistics and start page promotions. Changes apply immediately on this computer only. Configure each host’s proxy under [Connection](hosts.md#connection).

| Option | Behavior |
| --- | --- |
| System (default) | macOS and Windows use manually configured system HTTP and HTTPS proxies. Environment variables such as `HTTPS_PROXY` take precedence. Linux uses only environment variables. |
| No proxy | Always connect directly. |
| Manual | Enter proxy details if your system uses a PAC script or requires proxy credentials. |

Enter the proxy type (HTTP or SOCKS5), address and port. If authentication is required, enter a username and password. ShellRS saves the password in the system keychain. Click “Test” to check whether ShellRS can retrieve update information through the proxy.

The proxy looks up domain names. This computer and local network addresses (such as `127.0.0.1`, `192.168.1.10` and `nas.local`) don’t go through the proxy, so WebDAV on a NAS and model services on this computer are still reached directly.

## About

- In “Updates”, check the installed version, check for updates, change channels or manage automatic updates. See [Download and updates](download-and-updates.md).
- “Privacy” controls “Send anonymous usage statistics”, enabled by default. See [Statistics events](privacy.md#statistics-events).
- Click “Website” under “ShellRS” to open shellrs.com in your browser.

## App lock

**The app lock password can’t be recovered.** The lock controls local access. It doesn’t encrypt your database or files or sync across devices. Removing settings or moving the data folder won’t unlock the app.

1. In “Settings › General › App lock”, click “Enable…” and enter a password of at least 8 characters twice.
2. Set “Lock after inactivity” in minutes. The default, 0, disables automatic locking. The time is kept in this computer’s settings and still applies after a restart.
3. Click “Lock now” to hide the workspace. Connections, transfers and port forwards keep running. Unlock to return to the same tab.
4. “Change password…” and “Turn off…” both require the current app lock password.

Keyboard, mouse and scrolling activity or unlocking reset the timer. Background terminal output and transfer progress do not.

**Startup and unlocking**

Every launch starts at the unlock screen. Press Enter to submit. A wrong password leaves it locked. Escape and workspace shortcuts can’t bypass it. By default, hosts, local terminals, automatic connections and sync load only after verification.

**CLI access while locked**

By default the external CLI takes no new requests while ShellRS is locked. **Allowing access grants it to every program running under your account.** Background agents require both “Settings › External CLI › Enable external CLI” and “Allow external CLI access while locked” (off by default).

With both switches on, the background workspace and CLI are available before the first unlock after a restart. The interface stays locked. Authentication prompts and external connection links wait for unlock.

**When the keychain is unavailable**

The system keychain entry for service `shellrs` and account `app-lock` stores the enabled state, random salt and Argon2id verifier. It never stores the password itself. Turning the app lock off also writes an explicit “off” state to the keychain. If enabling, changing or turning off the app lock can’t be saved, its earlier settings stay as they were.

ShellRS reads the keychain in the background on launch. If access is denied, the keychain is unavailable or the entry is corrupt, both the UI and CLI stay locked. Restore access and click “Retry”.
