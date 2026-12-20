---
title: "Terminal"
description: "Troubleshoot SSH connections, search or record output, configure keyword alerts and transfer files over SSH, Telnet or a serial connection."
sidebar:
  order: 100
---

Each remote terminal and SFTP tab shows its own connection state. A colored icon means connected. The icon and tab name turn gray when connecting or disconnected. Hover over the icon to see the state in words (such as “Ubuntu · Not connected”).

**Verify the host key on the first connection.** “Trust and connect” saves the key in ShellRS’s own `known_hosts`. There’s no further prompt while the key matches.

A different fingerprint can mean a reinstall, a key change or an impersonator. Choose “Cancel” if unsure. After verifying the new fingerprint, use “Update and connect” to replace the old keys. “Test connection”, the external CLI and automatic port forward retries report the mismatch without prompting. Connect in ShellRS to review it first.

**Disconnecting and reconnecting**

| Situation | Action or result |
| --- | --- |
| Failed connection, exit, disconnect or canceled login | At “Press Enter to reconnect or Space to close the tab”, focus the terminal. Press Enter alone to reuse the original settings or Space to close without confirmation. Held keys, pasted input, search fields and authentication fields do not trigger either. |
| Reconnect now | Choose “Reconnect” or press ⌘⇧R (Ctrl+Shift+R on Windows and Linux). This disconnects an active terminal first, for example to reload a server profile. Local terminals use Restart. |
| Unexpected disconnect | When the connection drops while the shell runs, the terminal says “Connection lost” and why (such as “The server stopped responding”), with no exit code. Through a short network outage (a VPN or Wi-Fi hiccup), a connection waits about two minutes for the server before giving up, on Windows too, where the system on its own gives up after about 20 seconds. |
| Disconnect only this tab | Choose “Disconnect” to leave the tab open for reconnection. Other terminals and SFTP tabs for this host stay connected. Closing a tab tells the server first. The server records `ShellRS closed the terminal`. |

New output follows the old screen and scrollback. For a full-screen program such as vim or top, ShellRS preserves only what was underneath its screen.

**Terminal context menu**

Right-click the terminal to copy, paste, select all, find, clear the screen or toggle the [compose pane](tabs.md#compose-pane). Depending on the protocol, remote terminals also offer “Copy IP” or “Copy hostname”, “Copy ID”, “Open SFTP”, “Reconnect” and “Disconnect”.

Settings › Terminal › Interaction can make right-click paste or do nothing instead, and can turn on “Copy on select”. If tmux, vim or another program captures the mouse, hold Shift while right-clicking.

## Login banner and connection log

SSH banners can contain bastion host terms or a Tailscale SSH sign-in link. ShellRS includes jump host banners and strips color and control codes.

- The terminal displays banners before shell output. Hold ⌘ (Ctrl on Windows and Linux) and click an `http://` or `https://` link to open it.
- While an SFTP tab connects, the banner shows on the remote side below “Connecting to SFTP…”, and a click on a link opens it.

**Keep the tab open if the connection fails.** Closing it clears the log. Telnet and serial terminals don’t have connection logs.

1. Right-click the SSH or SFTP tab and select “Connection log”, also available from “…” on the tab bar.
2. Review the proxy or proxy command, jumps, destination address, server version, negotiated algorithms, key fingerprint and trust status, banner, accepted authentication methods, attempts, responses and reason for failure or disconnection in time order.
3. Click “Copy” to keep the entire log. Like `ssh -v` it includes addresses. Check it before sharing. Passwords, passphrases and verification codes are omitted.

The log updates live, with new connections appended below.

## Scrollback and find

Each terminal keeps the latest 10,000 lines. Scroll with the wheel or trackpad, drag the scrollbar or click its track to jump. The bar follows your system’s scrollbar visibility setting.

| Action | Shortcut and behavior |
| --- | --- |
| Page up or down | Shift+PageUp or Shift+PageDown. On Mac laptops use fn+Shift+↑ or fn+Shift+↓. |
| Select all | ⌘A (Ctrl+Shift+A on Windows and Linux) selects the screen and scrollback, excluding leading and trailing blank lines. Copy with ⌘C (Ctrl+Shift+C) or enable “Copy on select”. |
| Find | ⌘F (Ctrl+Shift+F on Windows and Linux) opens the bar at the top right with any selected text as the query. |
| Next match | Enter, ⌘G or F3 for newer output. |
| Previous match | Shift+Enter, ⌘⇧G or Shift+F3 for earlier output. |
| Close search | Esc. F3 and Shift+F3 then go to the running program, such as View in mc. |
| Clear screen | ⌘K (Ctrl+Shift+K on Windows and Linux) clears the display and scrollback except the prompt and unsubmitted line. It sends nothing to the server. |

Search matches literal text on screen and in scrollback. Including an uppercase letter makes it case-sensitive. All matches are highlighted, the current one darker, and the find bar shows “current/total”. Navigation wraps at both ends.

Full-screen programs such as vim, less and top have no scrollback or scrollbar. They receive paging keys directly. Select all covers only the current screen, and clearing is unavailable.

## Recording

**Recordings are plain text and include echoed input, prompts and commands.** They omit unechoed passwords, color and control codes and full-screen programs such as vim or top. Local and remote terminals each record on their own.

1. Right-click a terminal and select “Start recording…”.
2. Choose a destination. Names default to a timestamp such as `ShellRS-20261123-174322.log`. The dialog starts in Downloads, then remembers your last folder.
3. Check for “Recording” and a red dot at the top right. Hover for the path. The dot blinks unless reduced motion is enabled.
4. Choose “Stop recording” in the same menu. The cursor line is written last, then a notification shows the path.

Recording starts when you select the destination. ShellRS writes each line as it appears, continues across reconnects and saves when the tab closes.

## Links, mouse and function keys

**Opening links**

`http://` and `https://` addresses in the output, and links that programs mark explicitly (such as `ls --hyperlink` and gcc’s error messages), are shown in blue and underlined. Hover to check the destination, which may differ from the displayed text. Hold ⌘ (Ctrl on Windows and Linux) and click to open it in your browser. A plain click selects text.

A trailing period, comma or unmatched closing parenthesis isn’t part of the address, and a long address wrapped over two lines is still one link. Other schemes (such as `file://`) aren’t treated as links.

**Mouse actions and text selection**

When programs such as vim (`:set mouse=a`), htop, tmux (`set -g mouse on`) and mc ask for the mouse, clicks, drags and the scroll wheel all go to the program. This includes right and middle clicks. Programs such as tmux and herdr show their own menus. Control-click on macOS acts as a right-click.

| Action | Normally | When the program captures the mouse |
| --- | --- | --- |
| Select text | Drag | Shift+drag |
| Extend the selection | Shift+click | Shift+click |
| Select a rectangle | Option+drag (Alt+drag on Windows and Linux) | Shift+Option+drag (Shift+Alt+drag on Windows and Linux) |
| View scrollback | Scroll | Shift+scroll |
| Use “Right-click” or “Middle-click” preferences | Click the relevant button | Hold Shift and click |

To copy a long stretch of a log, select its first few characters, scroll to the end, then hold Shift and click there: everything in between is selected. A single click at the start works too. Don’t type in between, as typing clears the selection. When a program captures the mouse, Shift+click extends the selection and Shift+drag starts a new one.

Use a rectangle to copy a column such as container IDs from `docker ps`, one pane of tmux or vim, or text without line numbers and timestamps. Each row becomes a line with trailing spaces removed. Some Linux desktops reserve Alt+drag for moving windows.

When mouse reporting stops, ShellRS turns off modes 1000, 1002 and 1003 together, like xterm. Older tmux (2.4–3.1, including Ubuntu 20.04’s 3.0a) may turn off only two when detaching from Claude Code or other programs tracking every movement. You can still select text at the shell.

Windows local terminals use the bundled ConPTY (`conpty.dll` and `OpenConsole.exe` beside `shellrs.exe`, from Microsoft’s Windows Terminal). This avoids older console hosts converting wheel movements to arrow keys in full-screen tools such as Pi.

**Function keys**

ShellRS sends F1–F12, Insert, Delete, PageUp and PageDown with Shift, Ctrl or Alt in xterm format. In mc, Shift+F5 copies and Shift+F6 renames. In vim, Ctrl+PageUp switches tabs. Shift+PageUp and Shift+PageDown scroll history except in full-screen applications.

Windows and Linux also have two fixed shortcuts.

- Shift+Insert pastes like Ctrl+Shift+V. The program doesn’t receive it.
- Ctrl+Insert copies and preserves selected text like Ctrl+Shift+C. Without a selection, it goes to the program. Selection tools, such as the ones in Feishu and Yuanbao, press Ctrl+Insert to take the selected text.

## Notifications

Programs request notifications via OSC 9 or OSC 777 (`notify;title;body`). Append `; printf '\e]9;Done\a'` or `; tput bel` to a command to get an alert on completion. Tools such as Claude Code also use these alerts.

| Source | When shown | Limit per terminal |
| --- | --- | --- |
| Program | Even if the terminal is visible. | Once every 2 seconds |
| Bell | Only if the terminal is hidden. Visible split panes count as visible, so Tab completion won’t trigger a notification there. | Once every 10 seconds |

The title identifies the tab. When ShellRS is in the background, it sends a system notification (macOS asks permission the first time). In the foreground, it shows a notice at the top right. Click to return to the terminal. Manage each type under “Settings › Terminal › Notifications”.

## Dropping files and folders

**Dropping files on a remote terminal uploads them immediately.** Check the target tab first.

| Drop target | Result |
| --- | --- |
| Local terminal | Pastes full paths at the cursor, separated and followed by a space. Focus moves to the terminal without pressing Enter. |
| Remote terminal | Uploads files using [ZMODEM](#zmodem-transfers), skipping folders. |
| ShellRS Dock icon on macOS | Opens a local terminal in the dropped folder and brings it forward. Files are ignored. |

Local paths escape spaces and special characters with backslashes. Windows wraps such paths in double quotes. Tools such as Claude Code recognize a pasted image path, so dropping an image attaches it (shown as `[Image #1]`), and other files come in as paths.

On macOS, choose “Open with ShellRS” in the Finder context menu extension or run `open -a ShellRS folder`. As with ⌘T, the new terminal stays outside Projects. ShellRS starts if needed. If the app is locked, the terminal opens after you unlock it. Only folders are supported. Double-clicking a folder still opens it in Finder.

## Keyword highlighting

Highlighting is off by default. Rules color matches across terminals and scrollback, including words wrapped after resizing. They leave server output and copied text unchanged. Full-screen tools such as vim, less, top and tmux disable highlighting and alerts.

1. In “Settings › Highlighting”, enable “Highlight keywords”. Turning it off disables all rules.
2. Set “On”, “Regular expression”, “Note”, color and “Notify” for each row. Start a case-sensitive expression with `(?i)` to ignore case. A mistake in a regular expression is pointed out below the field, and the rule doesn’t apply until it’s fixed.
3. Click the swatch or enter `#rrggbb`. “Preview” shows sample output in the current terminal’s font and colors, and rule changes show up at once in the preview and in open terminals.
4. The first overlapping rule wins. Drag the row handle to reorder or click the trash icon to delete.

**Preset rules**

The 11 presets come from a user’s configuration for logs and network devices. They work on light and dark themes and start enabled with notifications off. You can edit or delete them.

| Color | Examples |
| --- | --- |
| Red | Errors, failures and links down (`ERROR`, `FAILED`, `DOWN`) |
| Green | Success, healthy states and links up (`OK`, `UP`, `ESTABLISHED`) |
| Olive | Warnings, transitions and standby (`WARN`, `TIMEOUT`, `STANDBY`) |
| Cyan | IPv4, IPv6, MAC addresses, `unspec` and sizes like `(39.4 KB)` |
| Amber | Dates and times |
| Blue | Standalone numbers, excluding digits inside words such as `T113` |

Upgrading replaces the old examples (`ERROR`, `WARN` and IPv4) only if you never edited, added or removed rules.

**Match notifications**

Enable “Notify” for a rule to get alerts when the terminal is hidden. Alerts use system notifications in the background or a top-right notice in the foreground. The title is “tab name: note” (the regular expression when the note is empty), and the body is the matching line.

ShellRS checks new lines only after a line break. Each terminal alerts at most once in 10 seconds, and repeated redraws of one line at most once in 5 minutes. Per-host rules, bold styling and keyboard reordering are unavailable.

## Clipboard and Shift+Enter

**Copying from remote programs**

What remote programs copy with OSC 52 (such as tmux with `set -g set-clipboard on`, or vim’s OSC 52 plugins) goes straight to this computer’s clipboard. Remote programs can’t read this computer’s clipboard.

After you copy or paste text in a terminal, the status bar shows “Copied N characters” or “Pasted N characters” on the left for 3 seconds, so you can tell that a password pasted at a prompt that doesn’t echo (such as `sudo`) went in. Only the number of characters is shown (line breaks aren’t counted), never the text. With “Copy on select” on, selecting text shows “Copied” too.

**Pasting images**

With only an image on the clipboard, Paste or ⌘V (Ctrl+Shift+V on Windows and Linux) sends Ctrl+V so tools like Claude Code and Codex can read it. In a shell, Ctrl+V means “take the next key as it is”. With text on the clipboard, pasting pastes the text as usual.

**Multiline input**

Tools like Claude Code use the kitty keyboard protocol to distinguish keys. Shift+Enter and Option+Enter (Alt+Enter on Windows and Linux) insert a line break locally or remotely in supported tools. In a plain shell, Shift+Enter is still Enter.

## Local terminal tab names

Manually named terminals in Projects keep that name. Otherwise ShellRS uses the shell or program title, such as “✳ Claude Code”. Until it sets one, a terminal kept in Projects shows its last title or its name there, and others a name such as “Local terminal 1”.

For a local zsh or bash title like “user@host:folder” longer than 30 characters, the tab shows only the folder name, such as `go-dock`. A shorter title, or one from another machine you ssh to from it, shows as it is. A tab name that’s too long ends in “…”.

## ZMODEM transfers

The remote host needs lrzsz, for example via `apt install lrzsz` or `yum install lrzsz`. ShellRS automatically detects `rz` and `sz`. It works in SSH, Telnet and serial terminals, on a bastion host that gives you only a shell, and in a local terminal where you ssh on to another machine.

**The maximum file size is 4 GB.** It doesn’t work inside tmux or screen, which change the data on its way. Over Telnet, the server has to handle carriage returns the way Telnet says (most do). Use [SFTP](sftp.md#uploading-and-downloading) for folders.

| Action | Method | Name conflicts |
| --- | --- | --- |
| Upload | `rz` opens a picker for the files to upload (you can choose several). | Skipped by default (“Skipped”). Use `rz -y` only to overwrite. |
| Drag to upload | Drop files from Finder or Explorer on a remote terminal. ShellRS enters `rz` and presses Enter without prompting. Folders are skipped. | Same as `rz`. |
| Download | Run `sz file…` and pick a destination folder each time. | Saves as “name (1)” without overwriting. |

Cancelling the picker stops `rz` or `sz` on the other end. During a transfer, a line in the terminal shows the progress (file name, percentage, size, speed), and each file leaves a line when it’s done. Press Ctrl+C to cancel. Other keys are ignored. Incomplete downloads are deleted.

After cancellation `sz` may keep sending briefly. ShellRS hides those bytes until the prompt returns. Press Ctrl+C again to stop waiting.

When you run `rz` over a nested SSH connection, ShellRS escapes line feeds to prevent ssh from interpreting `~.` or `~?` in file content, so `ssh -e none` isn’t needed. Use `rz -e` to escape all control characters through programs like telnet. When the other end keeps getting the same data wrong, ShellRS cancels the transfer and says why.

## XMODEM and YMODEM transfers

Use XMODEM or YMODEM with U-Boot (`loadx`, `loady`), microcontroller boot loaders and lrzsz’s `sx`, `rx`, `sb` or `rb`. SSH, Telnet, serial and local terminals support both protocols.

**Neither protocol escapes control characters.** XON/XOFF serial flow control and programs like tmux, screen and telnet clients can prevent transfers. Turn off software flow control, leave the interfering program or use ZMODEM where supported.

1. Start the send or receive command on the other end first. ShellRS cannot detect the start automatically.
2. Right-click the terminal, choose “Transfer files” and select an action below. These items are unavailable during another transfer or a command from the CLI or AI assistant.
3. Watch progress and results in the terminal. Ctrl+C cancels, all other keys are ignored and incomplete files are deleted.

| Menu item | Action and result |
| --- | --- |
| “Send with XMODEM…” | Select one file. |
| “Send with YMODEM…” | Select one or more files. |
| “Receive with YMODEM…” | Choose a folder. The sender supplies names, sizes and modification times. A file with the same name is saved as “name (1)”, never overwritten. |
| “Receive with XMODEM…” | Name the file in the save dialog, initially in Downloads. XMODEM omits names and sizes and pads to 128-byte blocks with `0x1A`. Use YMODEM to get files at their exact size. |

Transmission starts when the receiver sends `C` or NAK. You can still see the receiver’s startup messages. If it isn’t ready within a minute, ShellRS stops and says why.

## Without a graphics card

In a virtual machine without 3D acceleration, the processor draws the interface (the version number’s tooltip on the About page says “software rendering”), and every frame costs processor time.

With software rendering, output refreshes at most every 50 ms. The first update after a pause is immediate, so typing stays responsive. The cursor doesn’t blink and animations are off. Enable 3D acceleration if available.
