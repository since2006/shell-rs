# Changelog

[简体中文](CHANGELOG.zh.md)

One section per version, titled `## [version]`, optionally followed by a date. Each section is written in English here and in Chinese in [CHANGELOG.zh.md](CHANGELOG.zh.md), in the same change. The release workflow (`.github/workflows/release.yml`) takes the section with the tag’s version, as it is, for the GitHub release. The website’s changelog shows this file in English and Japanese and CHANGELOG.zh.md in Chinese (ShellRS’s update dialog opens it with What’s new). Written in Markdown, for users.

## [0.1.26]

### Added

- “Enable X11 forwarding” in an SSH host’s Advanced settings: graphical programs run in the terminal, such as `xclock` or `virt-manager`, show their windows on this computer, and the status bar shows how many are being forwarded. You need XQuartz on macOS, and VcXsrv or Xming on Windows; Linux desktops have what it takes. As with `ssh -Y`, programs on the server get full use of your X server, so turn it on only for servers you trust. Off by default. ([#110](https://github.com/since2006/shell-rs/issues/110), [#235](https://github.com/since2006/shell-rs/pull/235))
- Settings › Appearance › Title bar buttons hides the title bar buttons you don’t use. ([#228](https://github.com/since2006/shell-rs/issues/228))
- “Download and delete…” and “Upload and delete…” in SFTP remove the source once it has been transferred: choose them from the button’s drop-down or the context menu, or check the option in the confirmation. Files on the server are deleted permanently; local files move to the Trash or Recycle Bin. Files that were skipped, failed or changed during the transfer stay. ([#238](https://github.com/since2006/shell-rs/pull/238))
- SFTP reads and writes file names in the host’s “Encoding”: if an older system names its files in GBK, Big5, Shift_JIS or EUC-JP, choose it in the host’s Advanced settings and reopen SFTP, and those files can be opened, transferred, renamed and deleted as usual. Before, they could only be viewed. ([#117](https://github.com/since2006/shell-rs/issues/117))

### Improved

- The built-in editor’s background, text and syntax highlighting follow the terminal’s theme. ([#231](https://github.com/since2006/shell-rs/issues/231))
- tmux in the right sidebar follows the terminal’s current user: after switching users in the terminal with `sudo -i` or `su`, click the refresh button to list that user’s sessions, where before only the login user’s showed. This requires logging in as root or passwordless sudo. Otherwise, a message says you aren’t allowed to see them.

### Fixed

- Docker in the right sidebar no longer reports a failure when a container is slow to stop or restart: it waits 30 seconds plus 10 for each container, up from 10 in all, and if that isn’t enough, says the operation may still be in progress.
- On Alpine and other hosts that use BusyBox, tmux in the right sidebar now recognizes the session the terminal is in.

## [0.1.26-beta.1]

### Added

- “Enable X11 forwarding” in an SSH host’s Advanced settings: graphical programs run in the terminal, such as `xclock` or `virt-manager`, show their windows on this computer, and the status bar shows how many are being forwarded. You need XQuartz on macOS, and VcXsrv or Xming on Windows; Linux desktops have what it takes. As with `ssh -Y`, programs on the server get full use of your X server, so turn it on only for servers you trust. Off by default. ([#110](https://github.com/since2006/shell-rs/issues/110), [#235](https://github.com/since2006/shell-rs/pull/235))
- Settings › Appearance › Title bar buttons hides the title bar buttons you don’t use. ([#228](https://github.com/since2006/shell-rs/issues/228))

### Improved

- The built-in editor’s background, text and syntax highlighting follow the terminal’s theme. ([#231](https://github.com/since2006/shell-rs/issues/231))
- tmux in the right sidebar follows the terminal’s current user: after switching users in the terminal with `sudo -i` or `su`, click the refresh button to list that user’s sessions, where before only the login user’s showed. This requires logging in as root or passwordless sudo. Otherwise, a message says you aren’t allowed to see them.

### Fixed

- Docker in the right sidebar no longer reports a failure when a container is slow to stop or restart: it waits 30 seconds plus 10 for each container, up from 10 in all, and if that isn’t enough, says the operation may still be in progress.
- On Alpine and other hosts that use BusyBox, tmux in the right sidebar now recognizes the session the terminal is in.

## [0.1.25]

### Added

- “Idle keepalive” in a host’s Advanced settings, for bastion hosts that go by what is typed, such as JumpServer, and servers that set `TMOUT`: once nothing has been typed in the terminal for 1, 5, 10, 20 or 30 minutes, ShellRS sends something, then again after each interval until you type. Choose Enter, a null character (NUL), `uptime` or a command of your own. It’s sent only at an empty prompt, so it never runs a half-typed command or answers a question for you. bash’s `TMOUT` goes only by Enter and commands. For SSH, Telnet and serial hosts; off by default. ([#128](https://github.com/since2006/shell-rs/issues/128))
- An arrow beside “New local terminal” in the title bar lists the shells on this computer and opens a terminal with the one you choose, without changing the setting: on Windows, PowerShell, Command Prompt, Git Bash and each WSL distribution. The icon itself and ⌘T (Ctrl+Shift+T on Windows and Linux) still use the shell in Settings, whose list now has Git Bash and WSL too. ([#82](https://github.com/since2006/shell-rs/issues/82), [#203](https://github.com/since2006/shell-rs/issues/203), [#232](https://github.com/since2006/shell-rs/issues/232))
- Status has three views: Compact, as before; Group, with a section for each top-level group; and Table, with one row per host, for viewing and comparing many hosts. Click a column title to sort. ([#229](https://github.com/since2006/shell-rs/issues/229))
- Shift+click in a terminal extends the selection to where you click. To copy a long stretch of a log, select its first few characters, scroll to the end and Shift+click there. ([#233](https://github.com/since2006/shell-rs/issues/233))
- Local terminal tabs can be renamed: right-click the tab and choose “Rename tab…”. ([#230](https://github.com/since2006/shell-rs/pull/230))
- On macOS, Look Up works on the text in terminals: tap a word with three fingers or force click it to see its definition beside it. ([#230](https://github.com/since2006/shell-rs/pull/230))

### Improved

- The color icons in file lists are simpler, so folders and files are easy to tell apart: every folder has the same yellow icon, and files are told apart only by kind (scripts and programs, code, configuration, Docker files, archives, images and so on), not by each language and tool. ([#227](https://github.com/since2006/shell-rs/issues/227))
- The descriptions shown when creating or editing a host are shorter, with the details in the manual.
- “Rename tab” opens with the current title selected, so you can type over it. ([#230](https://github.com/since2006/shell-rs/pull/230))

## [0.1.24]

### Added

- Status, a new tab, shows the Linux hosts you choose side by side, a card for each: CPU, memory and disk in rings, network and load, and on hosts that have them, GPUs and NPUs (`nvidia-smi`, `npu-smi`) and Docker containers; usage of 90% or more and GPUs in trouble show in red. Open it with “System status” in the title bar, right of the host, port forwarding and credential icons, or right-click hosts and choose “Show on Status”; tabs above the cards show one group at a time. Click a card for the host’s details (each core, memory, network, disks, processes, GPUs, containers and failed services), and press ← → for the previous or next host. Each host is read over a connection of its own, and only while Status is showing. ([#220](https://github.com/since2006/shell-rs/issues/220))
- Send and receive files with XMODEM and YMODEM, for devices without ZMODEM such as U-Boot (`loadx`, `loady`): run the receiving or sending command on the other end first, then right-click the terminal and choose from “Transfer files”. The external CLI’s `exec --terminal` now works on serial hosts too. ([#108](https://github.com/since2006/shell-rs/issues/108))
- New commands in file lists: “Copy name”; “Open in new terminal” in SFTP tabs, like WinSCP’s “Open in PuTTY”, which opens a terminal in that folder; and in Files in the right sidebar, “Open in terminal” and “Insert path”, which hand a folder or paths to the terminal beside it. ([#198](https://github.com/since2006/shell-rs/issues/198))
- On the remote side, “New › Symbolic link…”, “Go to link target” and “Move to…”; “Properties” can change the owner and group, of the files and subfolders inside too. ([#198](https://github.com/since2006/shell-rs/issues/198))
- Remote files in Files in the right sidebar can be opened with the default app or the external editor too, as in SFTP tabs, and each save is uploaded. Settings › SFTP › Opening files › Temporary folder chooses where the copies go. ([#218](https://github.com/since2006/shell-rs/issues/218))

### Improved

- On Linux, ShellRS draws its own window frame: the title bar follows the theme, and the window has rounded corners and a shadow and resizes from its edges. Before, desktops such as KDE and Kylin put their own title bar above ShellRS’s. If the window looks or moves wrong on your desktop, turn on “Use system title bar” in Appearance › Interface. ([#196](https://github.com/since2006/shell-rs/issues/196))
- In the transfer queue, each file being transferred at the same time has its own progress bar (a batch transfers up to 3 at once by default), in SFTP tabs and in Files in the right sidebar. The narrow queue in Files is laid out again, with what’s transferring and its status, where it goes, and the total progress with speed and time left on lines of their own. The queue keeps the height you drag it to, one for SFTP tabs and one for Files, and keeps it when the window is resized. ([#209](https://github.com/since2006/shell-rs/issues/209))
- A light interface can have a dark terminal, and a dark one a light terminal: both columns in Settings › Appearance › Theme now offer every theme, their own first and the other appearance’s below. A theme chosen this way colors only terminals, even with “Match interface to theme” on. ([#223](https://github.com/since2006/shell-rs/issues/223))
- The “Broadcast input” button at the left end of the tab bar is larger, so it’s easier to find.
- In Settings, the descriptions of “Confirm before quitting” and “Confirm before closing tabs” each tell where to find the other.

### Fixed

- Transfers in Files in the right sidebar no longer stop when the server ends the shell (an idle logout set by `TMOUT`, or `exit`): the connection stays until they finish, and the queue says so. ([#209](https://github.com/since2006/shell-rs/issues/209))
- On Linux with X11, typing Chinese with fcitx 4 (the input method framework of Kylin V10, UOS and similar systems) no longer crashes ShellRS. ([#207](https://github.com/since2006/shell-rs/issues/207))
- Monitor in the right sidebar no longer lists files mounted under `/etc` (such as `/etc/hosts` on a host that is a container) as disks.

## [0.1.24-beta.2]

### Added

- Status, a new tab, shows the Linux hosts you choose side by side, a card for each: CPU, memory and disk in rings, network and load, and on hosts that have them, GPUs and NPUs (`nvidia-smi`, `npu-smi`) and Docker containers; usage of 90% or more and GPUs in trouble show in red. Open it with “System status” in the title bar, right of the host, port forwarding and credential icons, or right-click hosts and choose “Show on Status”; tabs above the cards show one group at a time. Click a card for the host’s details (each core, memory, network, disks, processes, GPUs, containers and failed services), and press ← → for the previous or next host. Each host is read over a connection of its own, and only while Status is showing. ([#220](https://github.com/since2006/shell-rs/issues/220))
- Send and receive files with XMODEM and YMODEM, for devices without ZMODEM such as U-Boot (`loadx`, `loady`): run the receiving or sending command on the other end first, then right-click the terminal and choose from “Transfer files”. The external CLI’s `exec --terminal` now works on serial hosts too. ([#108](https://github.com/since2006/shell-rs/issues/108))
- New commands in file lists: “Copy name”; “Open in new terminal” in SFTP tabs, like WinSCP’s “Open in PuTTY”, which opens a terminal in that folder; and in Files in the right sidebar, “Open in terminal” and “Insert path”, which hand a folder or paths to the terminal beside it. ([#198](https://github.com/since2006/shell-rs/issues/198))
- On the remote side, “New › Symbolic link…”, “Go to link target” and “Move to…”; “Properties” can change the owner and group, of the files and subfolders inside too. ([#198](https://github.com/since2006/shell-rs/issues/198))
- Remote files in Files in the right sidebar can be opened with the default app or the external editor too, as in SFTP tabs, and each save is uploaded. Settings › SFTP › Opening files › Temporary folder chooses where the copies go. ([#218](https://github.com/since2006/shell-rs/issues/218))

### Improved

- The “Broadcast input” button at the left end of the tab bar is larger, so it’s easier to find.
- In Settings, the descriptions of “Confirm before quitting” and “Confirm before closing tabs” each tell where to find the other.

### Fixed

- Monitor in the right sidebar no longer lists files mounted under `/etc` (such as `/etc/hosts` on a host that is a container) as disks.

## [0.1.24-beta.1]

### Improved

- On Linux, ShellRS draws its own window frame: the title bar follows the theme, and the window has rounded corners and a shadow and resizes from its edges. Before, desktops such as KDE and Kylin put their own title bar above ShellRS’s. If the window looks or moves wrong on your desktop, turn on “Use system title bar” in Appearance › Interface. ([#196](https://github.com/since2006/shell-rs/issues/196))
- In the transfer queue, each file being transferred at the same time has its own progress bar (a batch transfers up to 3 at once by default), in SFTP tabs and in Files in the right sidebar. The narrow queue in Files is laid out again, with what’s transferring and its status, where it goes, and the total progress with speed and time left on lines of their own. The queue keeps the height you drag it to, one for SFTP tabs and one for Files, and keeps it when the window is resized. ([#209](https://github.com/since2006/shell-rs/issues/209))

### Fixed

- Transfers in Files in the right sidebar no longer stop when the server ends the shell (an idle logout set by `TMOUT`, or `exit`): the connection stays until they finish, and the queue says so. ([#209](https://github.com/since2006/shell-rs/issues/209))
- On Linux with X11, typing Chinese with fcitx 4 (the input method framework of Kylin V10, UOS and similar systems) no longer crashes ShellRS. ([#207](https://github.com/since2006/shell-rs/issues/207))

## [0.1.23]

### Added

- Select several hosts in the host list: ⌘-click (Ctrl-click on Windows and Linux) adds or removes one, and Shift-click selects every host between. Right-click one of them to connect to them all (each in its own tab; more than 10 asks first), copy their addresses or IDs one per line, or delete them with a single confirmation; Enter connects them all. ([#201](https://github.com/since2006/shell-rs/issues/201))
- The login banner a server sends (an SSH banner, such as a bastion host’s terms of use, or the sign-in link Tailscale SSH gives when it requires an additional check) now shows in the terminal before the shell’s output, as with OpenSSH, and below “Connecting to SFTP…” while an SFTP tab connects. Its links can be clicked. ([#212](https://github.com/since2006/shell-rs/issues/212))
- “Connection log” in the menu of an SSH terminal tab or an SFTP tab lists each step of the tab’s connections, much like `ssh -v`: the proxy or jump hosts on the way, the address reached, the server version, the algorithms, the host key, each authentication method tried with the server’s answer, and why a connection failed. “Copy” copies it to paste into an issue; passwords and other secrets are never logged. ([#212](https://github.com/since2006/shell-rs/issues/212))
- Hosts have an “Encoding” setting under “Advanced”: UTF-8 (the default), GBK, Big5, Shift_JIS or EUC-JP. On older servers and devices whose system isn’t in UTF-8, text in the terminal no longer comes out garbled, and what you type reaches them correctly. SSH, Telnet and serial hosts all have it. ([#117](https://github.com/since2006/shell-rs/issues/117))
- Settings › General › Network › Proxy, for ShellRS’s own requests (update checks and downloads, WebDAV and S3 sync, the AI assistant, usage statistics): System (the default, as before), No proxy, or Manual, an HTTP or SOCKS5 proxy with an optional username and password, the password kept in the system keychain. Connections to hosts aren’t affected, and addresses on this computer and the local network are reached directly. ([#204](https://github.com/since2006/shell-rs/issues/204))
- “Confirm before closing tabs” in Settings › Terminal › Interaction, on by default: closing a terminal or SFTP tab asks first, so a stray click on × no longer ends a session. Closing several tabs at once asks once, and Space in a disconnected terminal still closes it right away. ([#205](https://github.com/since2006/shell-rs/issues/205))
- When the tabs don’t all fit, a ⌄ button at the right of the tab bar lists the ones not fully in view; click one to switch to it. ([#210](https://github.com/since2006/shell-rs/issues/210))
- Settings › SFTP › Local folder › Default folder sets where the local side of a new SFTP tab opens, and the download dialog remembers the folder you last chose in it. ([#199](https://github.com/since2006/shell-rs/issues/199))
- Import hosts from electerm, from the file “Export” saves in its sync settings: as with the other imports, groups come along and passwords aren’t read. ([#215](https://github.com/since2006/shell-rs/pull/215))
- Drag the icons in Settings › Terminal › Sidebar tools to put the right sidebar’s tools beside remote terminals in the order you like. ([#208](https://github.com/since2006/shell-rs/pull/208))
- After you paste into a terminal or copy from it, the status bar shows “Pasted 12 characters” or “Copied 12 characters” for a few seconds: a paste into a password prompt that doesn’t echo, such as `sudo`’s, now shows that it went in. ([#214](https://github.com/since2006/shell-rs/pull/214))

### Improved

- Remote terminal and SFTP tab menus have “Copy ID” after “Copy IP”.
- The tab bar no longer has its own “SFTP”, “Reconnect” and “Restart” buttons, leaving more room for tabs; they’re in the tab’s menu, the terminal’s context menu and the tab bar’s “…” menu. ([#210](https://github.com/since2006/shell-rs/issues/210))
- The new and edit host dialogs are a little wider, with the username beside the password or credential.

### Fixed

- An SFTP folder holding an item whose name isn’t UTF-8 (such as a Chinese name an old bastion host gave in GBK) couldn’t be opened at all. The other items now list as usual, and those items show too, but for now they can only be seen. ([#117](https://github.com/since2006/shell-rs/issues/117))

## [0.1.23-beta.1]

### Added

- Hosts have an “Encoding” setting under “Advanced”: UTF-8 (the default), GBK, Big5, Shift_JIS or EUC-JP. On older servers and devices whose system isn’t in UTF-8, text in the terminal no longer comes out garbled, and what you type reaches them correctly. SSH, Telnet and serial hosts all have it. ([#117](https://github.com/since2006/shell-rs/issues/117))

### Improved

- The new and edit host dialogs are a little wider, with the username beside the password or credential.

### Fixed

- An SFTP folder holding an item whose name isn’t UTF-8 (such as a Chinese name an old bastion host gave in GBK) couldn’t be opened at all. The other items now list as usual, and those items show too, but for now they can only be seen. ([#117](https://github.com/since2006/shell-rs/issues/117))

## [0.1.22]

### Added

- Japanese: Appearance › Interface › Language has 日本語, and System picks it on a Japanese system. The user manual is in Japanese too ([shellrs.com/ja/docs](https://shellrs.com/ja/docs)), the AI assistant answers in Japanese when the interface is, and the Windows installer speaks Japanese on a Japanese Windows.
- Import hosts from Tabby, Xshell, MobaXterm and SecureCRT, from the host list’s “…” menu (or right-click in its empty space): as with importing from `~/.ssh`, you preview the hosts first and nothing existing changes. SSH and Telnet sessions are read, and they keep their folders or groups; passwords aren’t read, so enter them in ShellRS again. ([#117](https://github.com/since2006/shell-rs/issues/117))
- Export as SSH config: “Export as SSH config…” in the host list’s “…” menu and in the context menus of its empty space and of a group writes the SSH hosts as an OpenSSH config file, for `ssh`, VS Code’s Remote-SSH and the like. Usernames, private keys, proxy commands and jump hosts go in, groups become comments that ShellRS reads back on import, and passwords are left out. ([#197](https://github.com/since2006/shell-rs/issues/197))
- Linux ARM64 (aarch64) builds: `ShellRS-<version>-linux-aarch64.AppImage`, which updates itself like the x64 one. ([#195](https://github.com/since2006/shell-rs/issues/195))
- A portable version for Linux, a tar.gz each for x64 and ARM64, for systems that can’t run AppImages (it needs no FUSE): unpack it and run `ShellRS/shellrs`. As with the Windows portable version, its data stays in the `data` folder beside the program, and it updates itself. ([#195](https://github.com/since2006/shell-rs/issues/195))
- In SFTP, right-click a file for “Open with default app” (the program the system uses for that kind of file) or “Edit in external editor” (the program set in Settings › SFTP › Opening files › External editor). A remote file is copied to this computer and opened there, and each save goes back to the server by itself; if the file changed on the server meanwhile, ShellRS asks before overwriting it. Double-clicking a file the built-in editor can’t open (one that isn’t text) opens it with the default app. ([#168](https://github.com/since2006/shell-rs/issues/168), [#187](https://github.com/since2006/shell-rs/issues/187))
- Block selection: drag with Alt (Option on a Mac) held in a terminal to select the same columns on every line, as in PuTTY and Windows Terminal, for copying one column of a table (the container IDs of `docker ps`, say) or one pane of a split. When a program uses the mouse (tmux, vim), drag with Shift+Alt. ([#186](https://github.com/since2006/shell-rs/issues/186))
- Line delay and character delay (in milliseconds) in a host’s Advanced settings, as in Xshell and SecureCRT, for devices that drop characters from a paste (a switch on a serial line, say): pastes, the compose pane, snippets and history commands go line by line and character by character. With both at 0 (the default), everything goes at once, as before; pressing a key such as Ctrl+C meanwhile stops the rest. SSH, Telnet and serial hosts have them. ([#55](https://github.com/since2006/shell-rs/pull/55))
- Telnet hosts have “Commands after login” too: under Advanced, rules as in SecureCRT and Xshell, each sending its line once the output shows the text it waits for, for turning on `enable` once logged in (`super` on Huawei and H3C), turning off paging and the like. With Password checked, what a rule sends is kept only in the system keychain, so it can answer the enable password prompt. ([#188](https://github.com/since2006/shell-rs/issues/188), [#102](https://github.com/since2006/shell-rs/issues/102))
- An SSH host’s Advanced has “Network device / restricted shell”, for switches, routers, firewalls and the like: the connection opens only the terminal, the system isn’t detected, and the right sidebar runs no commands on the device, for devices that hang or hang up when another channel opens. ([#102](https://github.com/since2006/shell-rs/issues/102))
- Advanced in the host dialog has “Backspace sends”: DEL (the default) or Ctrl+H, for switches on which Backspace doesn’t delete. SSH, Telnet and serial hosts all have it. ([#102](https://github.com/since2006/shell-rs/issues/102))
- “Allow old algorithms” in a host’s Advanced settings, for old servers and bastion hosts that support only old ciphers such as aes128-cbc, or SHA-1 key exchanges. Connecting to such a server says so, and “Allow and reconnect” gets you in; an external connection from a bastion host is remembered by its address and connects directly next time. Servers with newer algorithms still use them. ([#4](https://github.com/since2006/shell-rs/issues/4))
- Bastion hosts such as NSFOCUS OSMS can launch ShellRS with an Xshell session file (`ShellRS -newtab tab-name C:\…\session.xsh`), and the way they launch WinSCP (an address without `sftp://`, the password in `/rawsettings PasswordPlain=…`), opening a terminal and an SFTP tab respectively. ([#3](https://github.com/since2006/shell-rs/issues/3))
- Dropping files from the Finder (File Explorer) on a local terminal types their full paths at the cursor, as the system’s own terminal does: spaces and special characters are escaped, several files are separated by spaces, and nothing runs. In Claude Code, a dropped image is attached. Dropped on a remote terminal, files are still uploaded with ZMODEM. ([#181](https://github.com/since2006/shell-rs/issues/181))
- A jump host can be reached through its own proxy: when the first jump host has an HTTP or SOCKS5 proxy or a proxy command, ShellRS connects to it that way, as when connecting to it on its own. ([#175](https://github.com/since2006/shell-rs/issues/175), [#178](https://github.com/since2006/shell-rs/pull/178))
- Appearance › Interface has “Compact mode”: shorter title and status bars, a narrower tool switch and smaller buttons and icons, leaving more room for the terminal. Off by default. ([#182](https://github.com/since2006/shell-rs/pull/182))
- Settings › Terminal › Interaction has “Middle-click”: what pressing the middle mouse button (the wheel) in a terminal does, with the same choices as “Right-click”: Do nothing (the default), Paste the clipboard or Show menu. ([#180](https://github.com/since2006/shell-rs/pull/180))

### Improved

- History in the right sidebar now reads zsh (oh-my-zsh included) and fish history as well as bash’s. It reads the login shell’s history file; when a host has more than one, click the file name above the list to read another, and the host remembers your choice (on your other devices too, with sync on). ([#194](https://github.com/since2006/shell-rs/issues/194))
- When a host has no saved password, the password (or private key passphrase) you type when connecting is remembered by that tab until you close it: reconnecting, “Duplicate session” and opening SFTP from it no longer ask again. It’s kept in memory only, never in the keychain. ([#156](https://github.com/since2006/shell-rs/issues/156))
- When sync can’t connect, it says why: a server certificate that isn’t trusted (such as the self-signed one a Synology or other NAS comes with), doesn’t match the name or has expired is reported as such, with what to do about it; a WebDAV server’s refusal names the request, the path and what the server said, where only an HTTP status code showed before. ([#120](https://github.com/since2006/shell-rs/issues/120))
- Password logins use keyboard-interactive authentication first when the server supports it as well as password authentication, as OpenSSH and PuTTY do. Bastion hosts such as NSFOCUS OSMS take the password only that way and rejected even the right password before; now they log in directly. ([#4](https://github.com/since2006/shell-rs/issues/4))
- Old servers whose only MAC is hmac-sha1 now connect by default, as with OpenSSH.
- A program that uses the mouse (herdr, or tmux and vim with the mouse on) now gets right-clicks: right-clicking herdr’s tabs opens herdr’s own menu, as in xterm, Ghostty and Windows Terminal. Hold Shift as you right-click for ShellRS’s menu. The middle button works the same way. ([#89](https://github.com/since2006/shell-rs/issues/89))
- Everything in an AI assistant conversation can be selected: your own messages and expanded commands with their output too, copied with ⌘C / Ctrl+C. The conversation has a context menu with Copy, plus Copy message on a message and Copy command on a command. ([#177](https://github.com/since2006/shell-rs/issues/177))
- With only an image on the clipboard (a screenshot, or Copy image), pasting in a terminal (⌘V, Ctrl+Shift+V on Windows and Linux) presses Ctrl+V for you, so tools such as Claude Code and Codex read the image from the clipboard; before, nothing happened. ([#181](https://github.com/since2006/shell-rs/issues/181))
- When the AI assistant can’t read an API key from the system keychain (the keychain is locked, its unlock prompt was dismissed and the like), the conversation says why. The request used to go out anyway and come back as “The API key was rejected”. ([#190](https://github.com/since2006/shell-rs/issues/190))
- On Windows, the title bar’s and the tool switch’s buttons and icons are as large as on macOS (32-pixel buttons with 16-pixel icons) and no longer follow the interface font size; Compact mode makes them smaller. The tool switch is a little narrower too. ([#182](https://github.com/since2006/shell-rs/pull/182))
- The SSH library, russh, is now 0.65.4 and stricter with malicious servers: host keys and signatures must be of the negotiated type, as OpenSSH requires, and a server can no longer flood the connection with extension info.
- The UI toolkit is now gpui-kit 0.12: in Settings, a group of choices is one Tab stop and the arrow keys move between them, as with system radio buttons; in AI assistant answers, a line break between Chinese characters no longer adds a space.

### Fixed

- On Windows, the mouse wheel didn’t scroll full-screen programs such as Pi in a local terminal (Git Bash, PowerShell) and went to them as the Up and Down keys instead. The installer and the portable version now come with Microsoft’s ConPTY (the console host Windows Terminal uses), and local terminals no longer run on the older one built into Windows. ([#189](https://github.com/since2006/shell-rs/issues/189))
- Uploading with `rz` after you ssh on to another machine from the server, the ssh in between took a `~` after a line break in the file for its escape and ate it, so the upload stopped at some percentage. It now works without `ssh -e none`, and `rz -e` works too; use it when telnet is in between. When the same data keeps arriving wrong, ShellRS cancels the transfer and says why instead of waiting forever. ([#193](https://github.com/since2006/shell-rs/issues/193))
- On Linux, when logging in doesn’t unlock the keychain (with automatic login, say) on Fedora 45 and other distributions whose system keychain is oo7, the AI assistant’s API keys, host passwords and other saved secrets seemed to be gone after every restart. ShellRS now asks the system to unlock the keychain when one isn’t found, so its unlock prompt comes up once, the first time one is needed after logging in. ([#190](https://github.com/since2006/shell-rs/issues/190))
- Devices with an ecdsa-sha2-nistp521 host key, such as Huawei devices running VRP, couldn’t be connected to: “SshKey: mpint encoding invalid” came up before the password was asked for. ([#183](https://github.com/since2006/shell-rs/issues/183))
- On a device that doesn’t answer the second channel the system detection opens (such as an H3C switch with every VTY line taken), an SSH terminal showed nothing but its cursor once connected. It now shows as usual, and the system just isn’t detected. ([#102](https://github.com/since2006/shell-rs/issues/102))
- While a connection waited more than 30 seconds for a password or for a host key to be confirmed, ShellRS kept one CPU core busy until you logged in or cancelled.
- On Linux X11 desktops, the input method sometimes didn’t work at all: when ShellRS’s window got focus before it had finished connecting to the input method (fcitx5 and others), switching input methods did nothing for the rest of the run. And while typing Chinese, the candidate window often showed somewhere else in the window instead of beside the cursor. ([#72](https://github.com/since2006/shell-rs/issues/72))
- On Linux desktops where windows draw their own title bar, such as GNOME, closing the window with the title bar’s close button didn’t keep its size and place, and didn’t ask before quitting. ([#172](https://github.com/since2006/shell-rs/issues/172))

## [0.1.22-beta.8]

### Added

- Linux ARM64 (aarch64) builds: `ShellRS-<version>-linux-aarch64.AppImage`, which updates itself like the x64 one. ([#195](https://github.com/since2006/shell-rs/issues/195))
- A portable version for Linux, a tar.gz each for x64 and ARM64, for systems that can’t run AppImages (it needs no FUSE): unpack it and run `ShellRS/shellrs`. As with the Windows portable version, its data stays in the `data` folder beside the program, and it updates itself. ([#195](https://github.com/since2006/shell-rs/issues/195))
- In SFTP, right-click a file for “Open with default app” (the program the system uses for that kind of file) or “Edit in external editor” (the program set in Settings › SFTP › Opening files › External editor). A remote file is copied to this computer and opened there, and each save goes back to the server by itself; if the file changed on the server meanwhile, ShellRS asks before overwriting it. Double-clicking a file the built-in editor can’t open (one that isn’t text) opens it with the default app. ([#168](https://github.com/since2006/shell-rs/issues/168), [#187](https://github.com/since2006/shell-rs/issues/187))

### Improved

- History in the right sidebar now reads zsh (oh-my-zsh included) and fish history as well as bash’s. It reads the login shell’s history file; when a host has more than one, click the file name above the list to read another, and the host remembers your choice (on your other devices too, with sync on). ([#194](https://github.com/since2006/shell-rs/issues/194))
- When a host has no saved password, the password (or private key passphrase) you type when connecting is remembered by that tab until you close it: reconnecting, “Duplicate session” and opening SFTP from it no longer ask again. It’s kept in memory only, never in the keychain. ([#156](https://github.com/since2006/shell-rs/issues/156))

## [0.1.22-beta.7]

### Added

- Line delay and character delay (in milliseconds) in a host’s Advanced settings, as in Xshell and SecureCRT, for devices that drop characters from a paste (a switch on a serial line, say): pastes, the compose pane, snippets and history commands go line by line and character by character, waiting the line delay after each line’s Enter and the character delay between the characters of a line. With both at 0 (the default), everything goes at once, as before; pressing a key such as Ctrl+C meanwhile stops the rest. SSH, Telnet and serial hosts have them. ([#55](https://github.com/since2006/shell-rs/pull/55))

### Fixed

- On Windows, the mouse wheel didn’t scroll full-screen programs such as Pi in a local terminal (Git Bash, PowerShell) and went to them as the Up and Down keys instead. The installer and the portable version now come with Microsoft’s ConPTY (the console host Windows Terminal uses), and local terminals no longer run on the older one built into Windows. ([#189](https://github.com/since2006/shell-rs/issues/189))
- Uploading with `rz` after you ssh on to another machine from the server, the ssh in between took a `~` after a line break in the file for its escape and ate it, so the upload stopped at some percentage, and after cancelling, some of the data could land in the shell. It now works without `ssh -e none`. `rz -e` (every control character escaped) used to fail for almost any file and now works too; use it when telnet is in between. When the same data keeps arriving wrong, ShellRS cancels the transfer and says why instead of waiting forever. ([#193](https://github.com/since2006/shell-rs/issues/193))

## [0.1.22-beta.6]

### Improved

- The tool switch is a little narrower: 2 pixels of space beside its buttons instead of 4, as in Compact mode. The buttons keep their size.
- When the AI assistant can’t read an API key from the system keychain (the keychain is locked, its unlock prompt was dismissed and the like), the conversation says why. The request used to go out anyway and come back as “The API key was rejected”. ([#190](https://github.com/since2006/shell-rs/issues/190))

### Fixed

- On Linux, when logging in doesn’t unlock the keychain (with automatic login, say) on Fedora 45 and other distributions whose system keychain is oo7, the AI assistant’s API keys, host passwords and other saved secrets seemed to be gone after every restart and had to be entered again. ShellRS now asks the system to unlock the keychain when one isn’t found, so its unlock prompt comes up once, the first time one is needed after logging in. ([#190](https://github.com/since2006/shell-rs/issues/190))

## [0.1.22-beta.5]

### Added

- Settings › Terminal › Interaction has “Middle-click”: what pressing the middle mouse button (the wheel) in a terminal does, with the same choices as “Right-click”: Do nothing (the default), Paste the clipboard or Show menu. ([#180](https://github.com/since2006/shell-rs/pull/180))
- Telnet hosts have “Commands after login” too: under Advanced, rules as in SecureCRT and Xshell, each sending its line once the output shows the text it waits for, for turning on `enable` once logged in (`super` on Huawei and H3C), turning off paging and the like. With Password checked, what a rule sends is kept only in the system keychain, so it can answer the enable password prompt. ([#188](https://github.com/since2006/shell-rs/issues/188), [#102](https://github.com/since2006/shell-rs/issues/102))
- Appearance › Interface has “Compact mode”: shorter title and status bars, a narrower tool switch and smaller buttons and icons, leaving more room for the terminal. Off by default. ([#182](https://github.com/since2006/shell-rs/pull/182))
- Advanced in the host dialog has “Backspace sends”: DEL (the default) or Ctrl+H, for switches on which Backspace doesn’t delete. SSH, Telnet and serial hosts all have it. ([#102](https://github.com/since2006/shell-rs/issues/102))
- An SSH host’s Advanced has “Network device / restricted shell”, for switches, routers, firewalls and the like: the connection opens only the terminal, the system isn’t detected, and the right sidebar runs no commands on the device, for devices that hang or hang up when another channel opens. ([#102](https://github.com/since2006/shell-rs/issues/102))

### Improved

- On Windows, the title bar’s and the tool switch’s buttons and icons are as large as on macOS (32-pixel buttons with 16-pixel icons) and no longer follow the interface font size; Compact mode makes them smaller. ([#182](https://github.com/since2006/shell-rs/pull/182))
- A program that uses the mouse (herdr, or tmux and vim with the mouse on) now gets right-clicks: right-clicking herdr’s tabs opens herdr’s own menu, as in xterm, Ghostty and Windows Terminal, where ShellRS’s menu always opened before. Hold Shift as you right-click for ShellRS’s menu. The middle button works the same way. ([#89](https://github.com/since2006/shell-rs/issues/89))
- The SSH library, russh, is now 0.65.4 and stricter with malicious servers: host keys and signatures must be of the negotiated type, as OpenSSH requires, and a server can no longer flood the connection with extension info.

### Fixed

- Devices with an ecdsa-sha2-nistp521 host key, such as Huawei devices running VRP, couldn’t be connected to: “SshKey: mpint encoding invalid” came up before the password was asked for. ([#183](https://github.com/since2006/shell-rs/issues/183))
- While a connection waited more than 30 seconds for a password or for a host key to be confirmed, ShellRS kept one CPU core busy until you logged in or cancelled.
- On a device that doesn’t answer the second channel the system detection opens (such as an H3C switch with every VTY line taken), an SSH terminal showed nothing but its cursor once connected. It now shows as usual, and the system just isn’t detected. ([#102](https://github.com/since2006/shell-rs/issues/102))

## [0.1.22-beta.4]

### Added

- Dropping files from the Finder (File Explorer) on a local terminal types their full paths at the cursor, as the system’s own terminal does: spaces and special characters are escaped, several files are separated by spaces, and nothing runs. In Claude Code, a dropped image is attached. Dropped on a remote terminal, files are still uploaded with ZMODEM. ([#181](https://github.com/since2006/shell-rs/issues/181))
- A jump host can be reached through its own proxy: when the first jump host has an HTTP or SOCKS5 proxy or a proxy command, ShellRS connects to it that way, as when connecting to it on its own. ([#175](https://github.com/since2006/shell-rs/issues/175), [#178](https://github.com/since2006/shell-rs/pull/178))

### Improved

- Everything in an AI assistant conversation can be selected: your own messages and expanded commands with their output too, copied with ⌘C / Ctrl+C. The conversation has a context menu with Copy, plus Copy message on a message and Copy command on a command. ([#177](https://github.com/since2006/shell-rs/issues/177))
- With only an image on the clipboard (a screenshot, or Copy image), pasting in a terminal (⌘V, Ctrl+Shift+V on Windows and Linux) presses Ctrl+V for you, so tools such as Claude Code and Codex read the image from the clipboard; before, nothing happened. ([#181](https://github.com/since2006/shell-rs/issues/181))
- The UI toolkit is now gpui-kit 0.12: in Settings, a group of choices is one Tab stop and the arrow keys move between them, as with system radio buttons; in AI assistant answers, a line break between Chinese characters no longer adds a space.

### Fixed

- On Linux X11 desktops (such as Linux Mint with fcitx5), the input method’s candidate window often showed somewhere else in the window instead of beside the terminal’s cursor while typing Chinese. ([#72](https://github.com/since2006/shell-rs/issues/72))

## [0.1.22-beta.3]

### Added

- Bastion hosts such as NSFOCUS OSMS can launch ShellRS the way they launch WinSCP: an address without `sftp://` (`user@address:port`) and the password in `/rawsettings PasswordPlain=…`. ShellRS opens an SFTP tab to it. ([#3](https://github.com/since2006/shell-rs/issues/3))

### Improved

- Password logins use keyboard-interactive authentication first when the server supports it as well as password authentication, as OpenSSH and PuTTY do. Bastion hosts such as NSFOCUS OSMS take the password only that way: launched with a session file, ShellRS said the saved password was rejected, and even the right password typed in didn’t get in. Now it logs in directly. ([#4](https://github.com/since2006/shell-rs/issues/4))

## [0.1.22-beta.2]

### Added

- Bastion hosts such as NSFOCUS OSMS can launch ShellRS with an Xshell session file (`ShellRS -newtab tab-name C:\…\session.xsh`): ShellRS reads the address, port, username and password from the session and opens a terminal to it, as for an `ssh://` link. A `#` in the username is kept as it is. ([#3](https://github.com/since2006/shell-rs/issues/3))
- “Allow old algorithms” in a host’s Advanced settings, for old servers and bastion hosts that support only old ciphers such as aes128-cbc, or SHA-1 key exchanges. Connecting to such a server says so, and “Allow and reconnect” gets you in; an external connection from a bastion host is remembered by its address and connects directly next time. Servers with newer algorithms still use them. ([#4](https://github.com/since2006/shell-rs/issues/4))

### Improved

- Old servers whose only MAC is hmac-sha1 now connect by default, as with OpenSSH.

## [0.1.22-beta.1]

### Fixed

- On Linux X11 desktops, the input method sometimes didn’t work at all: ShellRS’s window opens quickly, and when it got focus before ShellRS had finished connecting to the input method (fcitx5 and others), switching input methods, even picking Pinyin from the tray, did nothing for the rest of the run. ([#72](https://github.com/since2006/shell-rs/issues/72))
- On Linux desktops where windows draw their own title bar, such as GNOME, closing the window with the title bar’s close button didn’t keep its size and place, and didn’t ask before quitting. ([#172](https://github.com/since2006/shell-rs/issues/172))

## [0.1.21]

### Added

- SFTP sync browsing: while it’s on, when one side changes folder, the other makes the same move, into the folder of the same name or up as many levels, so you can go through two matching trees together, as in WinSCP. The switch is after Forward in both sides’ navigation toolbars and in the SFTP tab’s context menu, and is remembered for the host; when the other side has no matching folder, you’re asked whether to create it. Jumps such as opening a bookmark or typing a folder move only that side. ([#61](https://github.com/since2006/shell-rs/issues/61))
- The local and remote sides of SFTP tabs can swap places: choose “Remote on the left, local on the right” in Settings › SFTP › File list › Pane order. Open tabs change at once, and each side keeps the width you dragged it to. ([#61](https://github.com/since2006/shell-rs/issues/61), [#167](https://github.com/since2006/shell-rs/pull/167))
- SFTP tabs and the top of the transfer queue show how transfers stand: a spinner while transferring, then “Transfer complete” or “Partially failed”, so you can tell without switching to the tab or scrolling the queue. On the tab, the result goes once you’ve seen it. ([#133](https://github.com/since2006/shell-rs/issues/133), [#166](https://github.com/since2006/shell-rs/pull/166))
- Files in the right sidebar beside local terminals: this computer’s folders, used like the local side of an SFTP tab, following the terminal’s folder by default with no shell setup. The sidebar’s buttons are Snippets, Projects and Files, with Snippets and Files where they are beside remote terminals. ([#153](https://github.com/since2006/shell-rs/pull/153))
- On Windows, local terminals running PowerShell or Command Prompt remember their folder too: Projects terminals reopen in it, and local Files follows it. ([#153](https://github.com/since2006/shell-rs/pull/153))
- The AI assistant can delete a single conversation: the trash icon in its header deletes the one on screen, after asking. ([#171](https://github.com/since2006/shell-rs/issues/171))
- A model service’s context size can be set: under Advanced in the model service dialog, enter a size such as `128K` or `1M`, or leave it empty to go by the address as before. It syncs with cloud sync. ([#171](https://github.com/since2006/shell-rs/issues/171))

### Improved

- The Hosts, Port forwarding and Credentials buttons in the title bar work as toggles: click the one showing again to hide the sidebar, as ⌘B (Ctrl+Shift+B on Windows and Linux) does, and the separate Hide sidebar button is gone. Settings moved from the bottom of the sidebar to the top right of the title bar, and New local terminal moved next to the Credentials button. ([#170](https://github.com/since2006/shell-rs/issues/170))
- The title bar’s icons are bigger and no longer scale with Interface font size, so a larger size doesn’t push its buttons past it; the Port forwarding button no longer shows how many forwards are running. ([#170](https://github.com/since2006/shell-rs/issues/170))

### Fixed

- Changing the proxy command of a host that had synced went back to the old command after the next sync round, and other devices never got the new one.
- On Windows, the window didn’t keep its place and could even open off screen. Its place is now recorded when you click the close button and when ShellRS quits; if its display has been unplugged, it opens in the middle of the main screen, and if part of it would be off screen, it’s moved back on.
- Hiding the sidebar while its list had the focus left every shortcut dead.
- The icons of Show in host list, of Go to in Find files results and of some of the AI assistant’s tool calls showed blank.

## [0.1.21-beta.2]

### Improved

- On Windows, the title bar’s icons are back to the size of the rest of the interface (28-pixel buttons with 14-pixel icons): in the previous beta they matched macOS and looked too large on Windows. The title bar still doesn’t scale with Interface font size. ([#170](https://github.com/since2006/shell-rs/issues/170))

### Fixed

- On Windows, the window didn’t keep its place: closing it with the close button while only the start page was open brought it back where it had been before, or even off screen. Its place is now recorded when you click the close button and when ShellRS quits. If its display has been unplugged, it opens in the middle of the main screen; if a change of resolution or scaling would leave it partly off screen, it’s moved back on.

## [0.1.21-beta.1]

### Improved

- The Hosts, Port forwarding and Credentials buttons in the title bar now work as toggles: click the one showing again to hide the sidebar, as ⌘B (Ctrl+Shift+B on Windows and Linux) does. The separate Hide sidebar button is gone. ([#170](https://github.com/since2006/shell-rs/issues/170))
- Settings moved from the bottom of the sidebar to the top right of the title bar, beside the theme button, and New local terminal moved next to the Credentials button. ([#170](https://github.com/since2006/shell-rs/issues/170))
- The title bar’s icons are bigger, and the same size on Windows as on macOS. The title bar no longer scales with Interface font size, so a larger size doesn’t push its buttons past it; the system’s display scaling still applies. ([#170](https://github.com/since2006/shell-rs/issues/170))
- The Port forwarding button no longer shows how many forwards are running; the list of forwards shows which are. ([#170](https://github.com/since2006/shell-rs/issues/170))

### Fixed

- Hiding the sidebar while its list had the focus (with ⌘B / Ctrl+Shift+B or by double-clicking a tab’s title) left every shortcut dead, ⌘B included, until you clicked in the window. The focus now moves to the tab in front.

## [0.1.20]

### Added

- AI assistant: a new “AI assistant” in the right sidebar beside SSH terminals. Ask about the host in English or Chinese (“why is the disk full?”), and the model reads the terminal, runs commands on the host and reads files before it answers. It’s off until you add a model service and turn on “Enable AI assistant” under Settings › AI assistant. Presets cover Anthropic, OpenAI, DeepSeek, Qwen, Kimi, Zhipu GLM, Doubao, SiliconFlow, OpenRouter, and Ollama and LM Studio on your own computer; choose “Custom” for any other compatible service. Commands run in the background or are typed into the terminal; with the default approval mode, “Approve for me”, you’re asked first only for risky ones such as deleting, restarting or `sudo`. Model services and API keys sync with cloud sync; conversations stay on this computer. Your questions, the terminal’s contents and command output go only to the model service you chose, never through ShellRS’s servers.
- A new “Connection” for hosts, “Proxy command”, like OpenSSH’s `ProxyCommand`: reach servers with no port 22 open through cloudflared (Cloudflare Access), AWS SSM, Google Cloud IAP, tailcat, ncat and the like. In the command, `%h`, `%p` and `%r` become the address, port and username. SSH hosts only. If the command exits (it isn’t installed, say, or you aren’t signed in), the error shows its exit code and the last lines it printed. Importing hosts from `~/.ssh/config` brings their `ProxyCommand` along. ([#103](https://github.com/since2006/shell-rs/issues/103), [#134](https://github.com/since2006/shell-rs/pull/134))
- Terminal recording: right-click a terminal, choose Start recording… and pick where to save it (named like `ShellRS-20261123-174322.log`), and what the terminal shows goes into that file as plain text, line by line, until you choose Stop recording or close the tab. Colors and control characters are left out, so any text editor opens it; what you type is there as the shell echoes it, so passwords that aren’t echoed aren’t. While it records, the terminal’s top right says Recording. ([#121](https://github.com/since2006/shell-rs/issues/121))
- Commands after login, in the host dialog’s Advanced: on every connection of an SSH host (reconnecting with Enter too), ShellRS types them into the terminal a line at a time, each once the output of the one before has paused. Use it for `sudo -i`, a `cd` to the folder you work in, or picking the target machine in a bastion host’s menu. The commands sync with cloud sync, so don’t put passwords in them. ([#138](https://github.com/since2006/shell-rs/issues/138))
- The editor opens and saves files that aren’t UTF-8, such as GBK, GB18030, Big5, Shift_JIS, EUC-KR and Windows-1252. The encoding is detected for you and shown in the status bar (such as “GBK · CRLF”), and saving writes the file back in it, leaving what you didn’t change as it was. If you type a character the encoding can’t hold (an emoji in a GBK file, say), saving names the character and leaves the file unchanged. Markdown preview reads these encodings too. ([#159](https://github.com/since2006/shell-rs/issues/159))
- Setup codes for cloud sync: on a computer that syncs, click Show setup code… in Settings › Cloud sync; on another computer, click Enter setup code…, paste it and enter the sync password to join, without typing the address and keys again. The setup code is encrypted with the sync password. Folder sync has no setup code. ([#95](https://github.com/since2006/shell-rs/issues/95))
- Paste to upload on the remote side of SFTP: files and folders you copied in the Finder, File Explorer or an IDE upload to the current folder when you press ⌘V in the remote list (Ctrl+V or Shift+Insert on Windows and Linux) or right-click empty space and choose Paste. ([#129](https://github.com/since2006/shell-rs/issues/129))
- The host list on the left follows the tab in front: switching tabs, or clicking into another pane of a split, selects that tab’s host and scrolls to it. For a host in a folded group, or one a search leaves out, right-click its remote terminal or SFTP tab and choose “Show in host list” to unfold the groups above it and select it. ([#135](https://github.com/since2006/shell-rs/issues/135), [#161](https://github.com/since2006/shell-rs/pull/161))
- Confirm before quitting: quitting with tabs open (⌘Q / Ctrl+Shift+Q, the tray’s “Quit”, or closing the window on Windows and Linux) first asks “Quit ShellRS?”, so a stray click doesn’t close every open session. To skip the question, turn off “Confirm before quitting” under Settings › General › Window; unsaved files are always asked about. ([#152](https://github.com/since2006/shell-rs/issues/152))
- New shortcuts for the front remote terminal: Duplicate session ⌘⇧D (Ctrl+Shift+D on Windows and Linux), Open SFTP ⌘⇧S (Ctrl+Shift+S), Reconnect ⌘⇧R (Ctrl+Shift+R, which reconnects a connected one too, for example for a change to your profile on the server to take effect), and Show or hide Files in the right sidebar ⌘⌥F (Ctrl+Alt+F). You can change them in Settings › Keyboard shortcuts. ([#137](https://github.com/since2006/shell-rs/issues/137), [#151](https://github.com/since2006/shell-rs/issues/151))
- A shortcut for Find a host: ⌘P (Ctrl+Shift+P on Windows and Linux) opens Find a host, where typing a name, address and the like finds a saved host and Enter connects to it. It works in a terminal too. The Focus search shortcut (⌘K / Ctrl+K) is gone, and ⌘K only clears the terminal.
- Shift+PageUp and Shift+PageDown scroll a terminal’s scrollback a screen at a time (fn+Shift+↑ and fn+Shift+↓ on a Mac laptop’s keyboard). Full-screen programs such as vim and less still get the keys. ([#148](https://github.com/since2006/shell-rs/issues/148))
- On macOS, open a folder from the Finder: drop it on the ShellRS icon in the Dock, or open it with ShellRS from a tool that adds to the Finder’s menu, and a new local terminal opens in that folder. ShellRS never becomes the app folders open in, so double-clicking a folder still opens it in the Finder. ([#146](https://github.com/since2006/shell-rs/issues/146))
- The editor colors XML, `.properties`, INI (systemd unit files and yum’s `.repo` too) and nginx configuration. Other `.conf` files stay plain text. ([#142](https://github.com/since2006/shell-rs/issues/142))

### Improved

- On Windows and Linux, ShellRS’s own shortcuts are now Ctrl+Shift with a letter (as in Windows Terminal and GNOME Terminal), so they work in a terminal too: New local terminal Ctrl+Shift+T (Ctrl+T went to the shell in a terminal, typing `^T` instead of opening another), New host Ctrl+Shift+N, New group Ctrl+Shift+G, Show or hide sidebar Ctrl+Shift+B and Quit Ctrl+Shift+Q. Shortcuts you changed in Settings › Keyboard shortcuts stay as they are; one set to Ctrl with a single letter says on its row that it goes to the shell in a terminal. ([#163](https://github.com/since2006/shell-rs/issues/163))
- Reconnecting a remote terminal in its tab keeps everything it showed before, scrollback included, and the new connection carries on below it. ([#162](https://github.com/since2006/shell-rs/issues/162))
- When an SSH terminal’s connection drops, the terminal says Connection lost and why, such as the server not answering for a long time, instead of “Process exited with code 0”. Closing a tab tells the server before disconnecting. ([#140](https://github.com/since2006/shell-rs/issues/140))
- The journal in a service’s details and the logs in a Docker container’s details can be selected and copied, and “Copy journal” or “Copy logs” beside the tabs copies all of it. A container’s environment can be selected and copied too. ([#164](https://github.com/since2006/shell-rs/issues/164))
- With the center area split, “Duplicate session” opens the new tab in the same pane as the original instead of always in the first one. ([#105](https://github.com/since2006/shell-rs/issues/105), [#160](https://github.com/since2006/shell-rs/pull/160))
- On the start page, only the list of hosts scrolls; the title and the Find a host and New host… buttons above it stay put. The bottom of the page may show recommendations from the ShellRS website.

### Fixed

- On Windows and Linux, selecting text in a terminal with a select-to-look-up tool such as Feishu or Yuanbao no longer types `5~` into it. Ctrl+Insert in a terminal now copies the selection when there is one and goes to the program otherwise, as in Windows Terminal. ([#158](https://github.com/since2006/shell-rs/issues/158))
- On Windows, about 20 seconds of network trouble (VPN, Wi-Fi) ended SSH connections. They now wait about two minutes for the server, as on the other platforms. ([#140](https://github.com/since2006/shell-rs/issues/140))
- In tmux 2.4 to 3.1 (such as the 3.0a in Ubuntu 20.04), detaching from a program that wants every mouse motion, such as Claude Code, left the shell typing junk when the mouse moved, and a drag selected nothing. Now a program turning off any kind of mouse reporting turns off all three, as in xterm. ([#150](https://github.com/since2006/shell-rs/issues/150))
- In a terminal, function keys with modifiers lost their Shift, so mc’s Shift+F5 copy and Shift+F6 rename didn’t work. They now go to the program with their modifiers, as xterm sends them. F3 and Shift+F3 find only while the find bar is open, and otherwise go to the program. On Windows and Linux, Shift+Insert always pastes in a terminal. ([#145](https://github.com/since2006/shell-rs/issues/145))
- The local side of SFTP couldn’t open Windows shortcuts (`.lnk`). Double-click one to a folder to go into that folder; one to a file opens that file, also for Edit and Preview. ([#144](https://github.com/since2006/shell-rs/issues/144))
- Text pasted into the editor from the Windows clipboard put CRLF line endings into a script that uses LF, which broke its `\` line continuations. It’s now saved with LF. ([#129](https://github.com/since2006/shell-rs/issues/129))
- Dragging an SFTP column header moved only the column widths, leaving the headers and contents where they were. The whole column moves now, and stays after refreshing or changing folders.
- Confirming “Discard changes and quit” no longer skips the last sync before quitting.

## [0.1.20-beta.7]

### Improved

- On Windows and Linux, ShellRS’s own shortcuts are now Ctrl+Shift with a letter (as in Windows Terminal and GNOME Terminal), so they work in a terminal too: New local terminal Ctrl+Shift+T (Ctrl+T went to the shell in a terminal, typing `^T` instead of opening another), New host Ctrl+Shift+N, New group Ctrl+Shift+G, Show or hide sidebar Ctrl+Shift+B, Focus search Ctrl+Shift+P and Quit Ctrl+Shift+Q. Shortcuts you changed in Settings › Keyboard shortcuts stay as they are; one set to Ctrl with a single letter says on its row that it goes to the shell in a terminal. ([#163](https://github.com/since2006/shell-rs/issues/163))
- On macOS, Focus search (the search box above the host list) is now ⌘P, and works in a terminal too; ⌘K only clears the terminal.
- The journal in a service’s details and the logs in a Docker container’s details can be selected and copied, and “Copy journal” or “Copy logs” beside the tabs copies all of it. A container’s environment can be selected and copied too. ([#164](https://github.com/since2006/shell-rs/issues/164))

## [0.1.20-beta.6]

### Added

- AI assistant: a new “AI assistant” in the right sidebar beside SSH terminals. Ask about the host in English or Chinese (“why is the disk full?”), and the model reads the terminal, runs commands on the host and reads files before it answers. It’s off until you add a model service and turn on “Enable AI assistant” under Settings › AI assistant. Presets cover Anthropic, OpenAI, DeepSeek, Qwen, Kimi, Zhipu GLM, Doubao, SiliconFlow, OpenRouter, and Ollama and LM Studio on your own computer; choose “Custom” for any other compatible service. Commands run in the background or are typed into the terminal; with the default approval mode, “Approve for me”, you’re asked first only for risky ones such as deleting, restarting or `sudo`. Model services and API keys sync with cloud sync; conversations stay on this computer. Your questions, the terminal’s contents and command output go only to the model service you chose, never through ShellRS’s servers.
- The editor opens and saves files that aren’t UTF-8, such as GBK, GB18030, Big5, Shift_JIS, EUC-KR and Windows-1252. The encoding is detected for you and shown in the status bar (such as “GBK · CRLF”), and saving writes the file back in it, leaving what you didn’t change as it was. If you type a character the encoding can’t hold (an emoji in a GBK file, say), saving names the character and leaves the file unchanged. Markdown preview reads these encodings too. ([#159](https://github.com/since2006/shell-rs/issues/159))
- The host list on the left follows the tab in front: switching tabs, or clicking into another pane of a split, selects that tab’s host and scrolls to it. For a host in a folded group, or one a search leaves out, right-click its remote terminal or SFTP tab and choose “Show in host list” to unfold the groups above it and select it. ([#135](https://github.com/since2006/shell-rs/issues/135), [#161](https://github.com/since2006/shell-rs/pull/161))

### Improved

- Reconnecting a remote terminal in its tab keeps everything it showed before, scrollback included, and the new connection carries on below it. ([#162](https://github.com/since2006/shell-rs/issues/162))
- With the center area split, “Duplicate session” opens the new tab in the same pane as the original instead of always in the first one. ([#105](https://github.com/since2006/shell-rs/issues/105), [#160](https://github.com/since2006/shell-rs/pull/160))

### Fixed

- On Windows and Linux, selecting text in a terminal with a select-to-look-up tool such as Feishu or Yuanbao no longer types `5~` into it. Ctrl+Insert in a terminal now copies the selection when there is one and goes to the program otherwise, as in Windows Terminal. ([#158](https://github.com/since2006/shell-rs/issues/158))

## [0.1.20-beta.5]

### Fixed

- Right-clicking in the file lists of SFTP tabs, the Files sidebar and Find files opens the menu again. After a right-click there, or on empty space in other panels, buttons such as Settings and a tab’s close button no longer stop responding. Earlier betas had both problems. ([#154](https://github.com/since2006/shell-rs/issues/154))

## [0.1.20-beta.4]

### Added

- A new “Connection” for hosts, “Proxy command”, like OpenSSH’s `ProxyCommand`: reach servers with no port 22 open through cloudflared (Cloudflare Access), AWS SSM, Google Cloud IAP, tailcat, ncat and the like. In the command, `%h`, `%p` and `%r` become the address, port and username. SSH hosts only. If the command exits (it isn’t installed, say, or you aren’t signed in), the error shows its exit code and the last lines it printed. Importing hosts from `~/.ssh/config` brings their `ProxyCommand` along. ([#103](https://github.com/since2006/shell-rs/issues/103), [#134](https://github.com/since2006/shell-rs/pull/134))
- Confirm before quitting: quitting with tabs open (⌘Q / Ctrl+Q, the tray’s “Quit”, or closing the window on Windows and Linux) first asks “Quit ShellRS?”, so a stray click doesn’t close every open session. To skip the question, turn off “Confirm before quitting” under Settings › General › Window; unsaved files are always asked about. ([#152](https://github.com/since2006/shell-rs/issues/152))

### Fixed

- Confirming “Discard changes and quit” no longer skips the last sync before quitting.

## [0.1.20-beta.3]

### Fixed

- In the last two betas, an error in a dialog (such as saving a new host without an address) appeared behind the dialog, where you couldn’t see it.

## [0.1.20-beta.2]

### Added

- Terminal recording: right-click a terminal, choose Start recording… and pick where to save it (named like `ShellRS-20261123-174322.log`), and what the terminal shows goes into that file as plain text, line by line, until you choose Stop recording or close the tab. Colors and control characters are left out, so any text editor opens it; what you type is there as the shell echoes it, so passwords that aren’t echoed aren’t. While it records, the terminal’s top right says Recording. ([#121](https://github.com/since2006/shell-rs/issues/121))
- A shortcut for Reconnect: ⌘⇧R (Ctrl+Shift+R on Windows and Linux) reconnects the remote terminal in front, connected or not, for example for a change to your profile on the server to take effect. You can change it in Settings › Keyboard shortcuts. ([#151](https://github.com/since2006/shell-rs/issues/151))

### Improved

- On the start page, only the list of hosts scrolls; the title and the Find a host and New host… buttons above it stay put. The bottom of the page may show recommendations from the ShellRS website.

### Fixed

- In tmux 2.4 to 3.1 (such as the 3.0a in Ubuntu 20.04), detaching from a program that wants every mouse motion, such as Claude Code, left the shell typing junk when the mouse moved, and a drag selected nothing. Now a program turning off any kind of mouse reporting turns off all three, as in xterm. ([#150](https://github.com/since2006/shell-rs/issues/150))

## [0.1.20-beta.1]

### Added

- Commands after login, in the host dialog’s Advanced: on every connection of an SSH host (reconnecting with Enter too), ShellRS types them into the terminal a line at a time, each once the output of the one before has paused. Use it for `sudo -i`, a `cd` to the folder you work in, or picking the target machine in a bastion host’s menu. The commands sync with cloud sync, so don’t put passwords in them. ([#138](https://github.com/since2006/shell-rs/issues/138))
- Setup codes for cloud sync: on a computer that syncs, click Show setup code… in Settings › Cloud sync; on another computer, click Enter setup code…, paste it and enter the sync password to join, without typing the address and keys again. The setup code is encrypted with the sync password. Folder sync has no setup code. ([#95](https://github.com/since2006/shell-rs/issues/95))
- Paste to upload on the remote side of SFTP: files and folders you copied in the Finder, File Explorer or an IDE upload to the current folder when you press ⌘V in the remote list (Ctrl+V or Shift+Insert on Windows and Linux) or right-click empty space and choose Paste. ([#129](https://github.com/since2006/shell-rs/issues/129))
- New shortcuts for the front remote terminal: Duplicate session ⌘⇧D (Ctrl+Shift+D on Windows and Linux), Open SFTP ⌘⇧S (Ctrl+Shift+S), and Show or hide Files in the right sidebar ⌘⌥F (Ctrl+Alt+F). You can change them in Settings › Keyboard shortcuts. ([#137](https://github.com/since2006/shell-rs/issues/137))
- Shift+PageUp and Shift+PageDown scroll a terminal’s scrollback a screen at a time (fn+Shift+↑ and fn+Shift+↓ on a Mac laptop’s keyboard). Full-screen programs such as vim and less still get the keys. ([#148](https://github.com/since2006/shell-rs/issues/148))
- On macOS, open a folder from the Finder: drop it on the ShellRS icon in the Dock, or open it with ShellRS from a tool that adds to the Finder’s menu, and a new local terminal opens in that folder. ShellRS never becomes the app folders open in, so double-clicking a folder still opens it in the Finder. ([#146](https://github.com/since2006/shell-rs/issues/146))
- The editor colors XML, `.properties`, INI (systemd unit files and yum’s `.repo` too) and nginx configuration. Other `.conf` files stay plain text. ([#142](https://github.com/since2006/shell-rs/issues/142))

### Improved

- When an SSH terminal’s connection drops, the terminal says Connection lost and why, such as the server not answering for a long time, instead of “Process exited with code 0”. Closing a tab tells the server before disconnecting. ([#140](https://github.com/since2006/shell-rs/issues/140))

### Fixed

- On Windows, about 20 seconds of network trouble (VPN, Wi-Fi) ended SSH connections. They now wait about two minutes for the server, as on the other platforms. ([#140](https://github.com/since2006/shell-rs/issues/140))
- In a terminal, function keys with modifiers lost their Shift, so mc’s Shift+F5 copy and Shift+F6 rename didn’t work. They now go to the program with their modifiers, as xterm sends them. F3 and Shift+F3 find only while the find bar is open, and otherwise go to the program. On Windows and Linux, Shift+Insert always pastes in a terminal. ([#145](https://github.com/since2006/shell-rs/issues/145))
- The local side of SFTP couldn’t open Windows shortcuts (`.lnk`). Double-click one to a folder to go into that folder; one to a file opens that file, also for Edit and Preview. ([#144](https://github.com/since2006/shell-rs/issues/144))
- Text pasted into the editor from the Windows clipboard put CRLF line endings into a script that uses LF, which broke its `\` line continuations. It’s now saved with LF. ([#129](https://github.com/since2006/shell-rs/issues/129))
- Dragging an SFTP column header moved only the column widths, leaving the headers and contents where they were. The whole column moves now, and stays after refreshing or changing folders.

## [0.1.19]

### Added

- SSH hosts can fill in one-time codes (TOTP). In the host dialog’s Advanced, turn on Fill in one-time codes and enter the OTP secret: when the server asks for a code during keyboard-interactive login, ShellRS sends the current 6-digit code. With Prompt to match left empty, it recognizes the usual prompts, such as Verification code, OTP and MFA. Terminals, SFTP, port forwarding, the external CLI, Test connection and jump hosts all fill it in. The OTP secret is stored only in the system keychain and syncs with cloud sync.
- Terminal background images: in Appearance, set one for light and one for dark, each with its own on switch and Transparency, and they follow the appearance. The image covers only the terminal; with split panes, each pane gets the whole image. ([#43](https://github.com/since2006/shell-rs/issues/43), [#113](https://github.com/since2006/shell-rs/issues/113))
- A Show host details button right of the search box in the host list: each host shows user@address:port under its name, and its notes on another line if it has any. Click it again for names only. ShellRS remembers the setting. ([#116](https://github.com/since2006/shell-rs/issues/116))

### Improved

- A host that uses a credential can have its own username, so one private key logs in to servers with different usernames. Leave it empty to use the credential’s. ShellRS 0.1.18 and earlier still log these hosts in with the credential’s username. ([#112](https://github.com/since2006/shell-rs/issues/112))
- Highlighting comes with 11 preset rules, from the scheme a user shared in [#113](https://github.com/since2006/shell-rs/issues/113): errors, successes, warnings, IP and MAC addresses, sizes with units, dates and times, numbers and more, in colors that read well on the default light and dark backgrounds. If you hadn’t changed the three old examples, they’re replaced with the new presets; rules you changed stay.
- The left and right sidebars can be dragged narrower (to 180 and 220), and the widths you set stay after restarting. Settings › General › Window › Sidebar widths restores the defaults.

### Fixed

- On macOS, holding down a key in a terminal showed the accent picker and typed the character once; it now repeats. ([#114](https://github.com/since2006/shell-rs/issues/114))
- With cloud sync on a ZSpace NAS’s WebDAV, setting up sync in an empty folder said another device had already turned on sync.

## [0.1.18]

### Added

- A menu bar on macOS, as in other Mac apps: ⌘H hides ShellRS, ⌥⌘H hides other apps and ⌘M minimizes the window. About ShellRS shows the version and a link to the website. ([#88](https://github.com/since2006/shell-rs/issues/88))
- The compose pane remembers the commands you send. Press ↑ and ↓ to go back through them as in a terminal, up to the last 500.
- Snippets are in the right sidebar next to local terminals too. Click one to type it into the local terminal.

### Improved

- Snippet categories nest like host groups, and you can drag snippets and categories to reorder them. The list shows only names; hover over a snippet to see its command. Order and nesting sync with cloud sync; ShellRS 0.1.17 and earlier show every category at the top level, but don’t change the order or nesting elsewhere.
- On Windows and Linux, Close tab now defaults to Ctrl+Shift+W instead of Ctrl+W, as in Windows Terminal, so it works in a terminal too. Ctrl+W still goes to the shell. If you changed this shortcut, yours stays.
- The Follow switch in the right sidebar’s Files is remembered per host: Files opened for that host later, also after restarting ShellRS, start the way you last set it.
- The transfer queue scrolls to a new batch when it’s added.

## [0.1.17]

### Shared core for mobile

This release moves the desktop app's SSH connections, SFTP transfers, host and credential management, database persistence and cloud sync into Rust libraries independent of the interface. The desktop app now uses these shared cores, and Swift and Kotlin bindings let future iOS and Android clients use the same authentication, resumable transfers and end-to-end encrypted sync. The shared cores and mobile bindings are MIT licensed; the desktop app remains GPL-3.0-only.

### Added

- App lock: require a password at startup, lock automatically after inactivity, and choose whether the external CLI remains available while locked. The lock settings and password verifier are kept in the system keychain.
- On Windows, “Minimize to tray on close” under Settings → General → Window keeps connections, transfers and port forwards running after the window is closed. Restore the window or quit from the tray. Off by default. ([#83](https://github.com/since2006/shell-rs/issues/83))
- Choose the terminal cursor's shape and whether it blinks under Settings → Terminal → Interaction.
- “Duplicate session” in a terminal tab's menu carries over its title and, for SSH terminals that report it, its working directory.

### Improved

- The left sidebar remembers whether it was shown or hidden across launches.
- Open saved hosts directly from the title bar's Quick connect button. The sidebar toggle follows the panel's edge when resized, and the panel stays at least as wide as its default.

### Fixed

- On macOS, waking from sleep or switching displays could crash ShellRS while the screen was temporarily unavailable.
- On Windows without the Visual C++ Redistributable, such as Windows 11 LTSC, ShellRS didn’t start: “VCRUNTIME140.dll was not found”.

## [0.1.17-beta.1]

### Fixed

- On Windows without the Visual C++ Redistributable, such as Windows 11 LTSC, ShellRS didn’t start: “VCRUNTIME140.dll was not found”.

## [0.1.16]

### Added

- Cloud sync: sync your data between computers, end-to-end encrypted (E2EE): it’s encrypted before it leaves this computer, so remote storage holds only ciphertext, and only devices with the password can read it.
- When the tabs don’t fit, scroll the tab bar sideways with the mouse wheel.

### Fixed

- In a terminal, Home and End didn’t move to the start and end of the line when zsh on the server was set up with oh-my-zsh and the like.

## [0.1.16-beta.1]

### Added

- Cloud sync: sync your data between computers, end-to-end encrypted (E2EE): it’s encrypted before it leaves this computer, so remote storage holds only ciphertext, and only devices with the password can read it.
- When the tabs don’t fit, scroll the tab bar sideways with the mouse wheel.

## [0.1.15]

### Added

- Compose pane: write and edit commands below the terminal, several lines if you like, before sending them. Open it with ⌘⇧E (Ctrl+Shift+E on Windows and Linux) or from the terminal’s context menu. Command broadcast’s command bar is now the compose pane.
- Middle-click a tab to close it, as × does.

### Improved

- On Windows the interface font size defaults to 14, the same size as the system’s own text.
- Importing hosts no longer lists hosts whose username is git, or the addresses of GitHub, GitLab and other code hosting services, which are for pushing and pulling code, not for logging in.
- With only one tab left, it still looks like a selected tab, as it does among others.

### Fixed

- On Windows, the dialog of “Upload…” showed only folders, so no file could be chosen.
- In the Linux AppImage, commands such as cargo and rustc failed with “unknown proxy name” in a local terminal running zsh.
- When the computer was busy, files dropped on a remote terminal were sometimes asked for in a dialog instead of going up at once.
- In a terminal, typing with an input method after moving the cursor back into text already typed put the composition on top of the text after it, so neither could be read.
- The borders around the buttons at either end of the tab bar didn’t line up with the tab bar’s bottom line.
- The bottoms of letters such as g and p were cut off in tab names.

## [0.1.15-beta.2]

### Improved

- With only one tab left, it still looks like a selected tab, as it does among others.

### Fixed

- In a terminal, typing with an input method after moving the cursor back into text already typed put the composition on top of the text after it, so neither could be read.

## [0.1.15-beta.1]

### Added

- Compose pane: write and edit commands below the terminal, several lines if you like, before sending them. Open it with ⌘⇧E (Ctrl+Shift+E on Windows and Linux) or from the terminal’s context menu. Command broadcast’s command bar is now the compose pane.

### Improved

- On Windows the interface font size defaults to 14, the same size as the system’s own text.
- Importing hosts no longer lists hosts whose username is git, or the addresses of GitHub, GitLab and other code hosting services, which are for pushing and pulling code, not for logging in.

### Fixed

- On Windows, the dialog of “Upload…” showed only folders, so no file could be chosen.
- The borders around the buttons at either end of the tab bar didn’t line up with the tab bar’s bottom line.
- The bottoms of letters such as g and p were cut off in tab names.

## [0.1.14]

### Added

- Projects in the right sidebar beside local terminals: keep local terminals in groups like hosts, and after reopening ShellRS carry on in the folders they were in.
- Terminals in Projects keep their last 1,000 lines of output when closed or when ShellRS quits, and show them when opened again; you can turn this off in Settings.
- Shift+Enter takes a new line in programs that support it, such as Claude Code, in local and remote terminals.
- Maximize window ⌃⌘↑ and Restore window ⌃⌘↓ shortcuts (macOS).
- A system-wide Show or hide ShellRS shortcut that works from any app; it has no keys until you set them in Settings › Keyboard shortcuts.

### Improved

- The right sidebar remembers for each host whether it’s open and which tool it shows: open Files on a host, and it opens by itself whenever you connect to that host.
- In a terminal on Windows and Linux, Ctrl with a letter (such as tmux’s Ctrl+B) goes to the shell instead of triggering a ShellRS shortcut.
- The mouse pointer is an I-beam over a terminal’s text.
- A local terminal tab with a long title shows just the folder’s name.
- A long tab name ends in “…” instead of making the tab very wide.
- When importing hosts, hovering over a name, address or other value cut short shows all of it.

### Fixed

- Box drawing such as the lines between tmux panes came apart into dashes in terminals.
- On small screens, such as a laptop at 150% scaling, the window ran off the screen the first time it opened.
- On Linux, GNOME and other desktops showed a generic app icon in the dock instead of ShellRS’s.
- When importing hosts, a long authentication name covered the Status column.

## [0.1.14-beta.4]

### Added

- Projects in the right sidebar beside local terminals: keep local terminals in groups like hosts, and after reopening ShellRS carry on in the folders they were in.
- Terminals in Projects keep their last 1,000 lines of output when closed or when ShellRS quits, and show them when opened again; you can turn this off in Settings.

## [0.1.14-beta.3]

### Improved

- The right sidebar remembers for each host whether it’s open and which tool it shows: open Files on a host, and it opens by itself whenever you connect to that host.
- The mouse pointer is an I-beam over a terminal’s text.

## [0.1.14-beta.2]

### Added

- Maximize window ⌃⌘↑ and Restore window ⌃⌘↓ shortcuts (macOS).
- A system-wide Show or hide ShellRS shortcut that works from any app; it has no keys until you set them in Settings › Keyboard shortcuts.

### Improved

- In a terminal on Windows and Linux, Ctrl with a letter (such as tmux’s Ctrl+B) goes to the shell instead of triggering a ShellRS shortcut.

## [0.1.14-beta.1]

### Added

- Shift+Enter takes a new line in programs that support it, such as Claude Code, in local and remote terminals.

### Improved

- A local terminal tab with a long title shows just the folder’s name.
- A long tab name ends in “…” instead of making the tab very wide.

## [0.1.13]

### Added

- Import hosts from ~/.ssh/config and ~/.ssh/known_hosts: open it from the host list’s “…” menu or the context menu of its empty space, preview the hosts, tick the ones to import, and change each one’s name, group, username and authentication.
- Broadcast input: click the megaphone at the left of the tab bar and check a few terminals; they’re shown side by side, and the command bar above them sends a command to all of them. Turn on Sync keys to have typing in one go to the others too.
- Windows portable version: unzip and run, with all its data in the data folder next to the program; it updates itself too.

### Improved

- After a remote terminal disconnects, Space closes the tab; Enter still reconnects.
- Less processor use in virtual machines without a graphics card (where the processor draws the interface): fewer frames while a terminal scrolls, a cursor that doesn’t blink, and no animations.
- In the Chinese interface, What’s new opens the changelog in Chinese.

### Fixed

- Terminal text looked blurry at display scaling such as 150%.
- A terminal shown in a split popped up a reminder when its bell rang.

## [0.1.13-beta.3]

### Added

- Broadcast input: click the megaphone at the left of the tab bar and check a few terminals; they’re shown side by side, and the command bar above them sends a command to all of them. Turn on Sync keys to have typing in one go to the others too.

### Fixed

- A terminal shown in a split no longer pops up a reminder when its bell rings.

## [0.1.13-beta.2]

### Improved

- Less processor use in virtual machines without a graphics card (where the processor draws the interface): fewer frames while a terminal scrolls, a cursor that doesn’t blink, and no animations.

## [0.1.13-beta.1]

### Added

- Windows portable version: unzip and run, with all its data in the data folder next to the program; it updates itself too.

### Improved

- In the Chinese interface, What’s new opens the changelog in Chinese.

## [0.1.12]

### Added

- ZMODEM in the terminal: run rz or sz on the remote end to upload or download files, or drop files on a remote terminal to upload them.
- Telnet hosts, with automatic login, jump hosts and proxies.
- Serial hosts: connect to a serial port of this computer, with Test connection and Send break.
- Kubernetes in the right sidebar: browse cluster resources and container logs, edit YAML, restart and delete. Off by default; turn it on in Settings › Terminal › Sidebar tools.
- tmux in the right sidebar: list, create, attach, rename and end tmux sessions.
- GPU/NPU in the right sidebar: utilization, memory, temperature, power and compute processes of NVIDIA and Huawei Ascend cards. Off by default; turn it on in Settings › Terminal › Sidebar tools.
- Settings › Terminal › Sidebar tools: choose which tools the right sidebar shows.
- Interface font size in Settings › Appearance; outside the terminal, ⌘= / ⌘- change it.
- Select all, Copy IP and Copy ID in the terminal’s context menu.

### Improved

- A host’s protocol can be changed when editing it.
- Editing or deleting a host no longer affects tabs already open; new tabs use the new settings.
- Host icons are always in color; a tab that is disconnected or connecting shows its icon and name in gray instead of a status dot.
- The status bar shows the current tab’s connection.
- SFTP transfers several files at once, so many small files upload and download faster; set how many in Settings › SFTP.
- System names, CPU models and the like that don’t fit in Monitor wrap instead of being cut off.

### Fixed

- A bastion host’s ssh:// link with a / in the username connected to the wrong address.
- When a jump host couldn’t reach the target host, the error read as if the jump host itself had timed out.
- Dragging a selection past the top or bottom of the terminal didn’t scroll, so text off screen couldn’t be selected.
- After running programs such as ollama, 11;rgb:… appeared after the prompt.
- The Linux version didn’t open on older systems such as Ubuntu 20.04; glibc 2.31 or later is now enough.

## [0.1.11-beta.2]

### Added

- Telnet hosts, with automatic login, jump hosts and proxies.
- Serial hosts: connect to a serial port of this computer, with Test connection and Send break.
- Kubernetes in the right sidebar: browse cluster resources and container logs, edit YAML, restart and delete. Off by default; turn it on in Settings › Terminal › Sidebar tools.
- tmux in the right sidebar: list, create, attach, rename and end tmux sessions.

### Improved

- A host’s protocol can be changed when editing it.
- Editing or deleting a host no longer affects tabs already open; new tabs use the new settings.
- Host icons are always in color; a tab that is disconnected or connecting shows its icon and name in gray instead of a status dot.
- The status bar shows the current tab’s connection.

## [0.1.11-beta.1]

### Added

- GPU/NPU in the right sidebar: utilization, memory, temperature, power and compute processes of NVIDIA and Huawei Ascend cards, laid out for 8-card machines. Off by default; turn it on in Settings › Terminal › Sidebar tools.
- Settings › Terminal › Sidebar tools: choose which tools the right sidebar shows.
- Interface font size in Settings › Appearance; outside the terminal, ⌘= / ⌘- change it.
- Select all, Copy IP and Copy ID in the terminal’s context menu.

### Improved

- SFTP transfers several files at once, so many small files upload and download faster; set how many in Settings › SFTP.
- System names, CPU models and the like that don’t fit in Monitor wrap instead of being cut off.

### Fixed

- A bastion host’s ssh:// link with a / in the username connected to the wrong address.
- Dragging a selection past the top or bottom of the terminal didn’t scroll, so text off screen couldn’t be selected.
- After running programs such as ollama, 11;rgb:… appeared after the prompt.
- The Linux version didn’t open on older systems such as Ubuntu 20.04; glibc 2.31 or later is now enough.

## [0.1.10]

### Added

- Files in the right sidebar: browse, upload, download and edit remote files beside the terminal, over the terminal’s own connection, without logging in again.
- Files follows the terminal’s current folder; bash and zsh can be set up for it in one click.
- Find files on the remote side of SFTP.
- Color icons for SFTP file lists (Settings › SFTP › Icon style).
- Tabs show their connection: a yellow dot while connecting, a red one when disconnected. Press Enter in a disconnected remote terminal to reconnect.

### Improved

- When a server’s host key changes, you can check the fingerprint and choose Update and connect, without editing known_hosts by hand.
- A host’s name can be left empty; its address is used instead.

### Fixed

- On Windows, some bastion hosts set to use ShellRS as their Xshell or WinSCP client said “Please use the official client”.
- Tabs connected to Windows hosts didn’t show the Windows icon.

## [0.1.10-beta.2]

### Improved

- When a server’s host key changes, you can check the fingerprint and choose Update and connect, without editing known_hosts by hand.

### Fixed

- On Windows, some bastion hosts set to use ShellRS as their Xshell or WinSCP client said “Please use the official client”.

## [0.1.10-beta.1]

### Improved

- When a server’s host key changes, you can check the fingerprint and choose Update and connect, without editing known_hosts by hand.

### Fixed

- On Windows, some bastion hosts set to use ShellRS as their Xshell client said “Please use the official client”.

## [0.1.9]

### Added

- Local terminal in Settings › Terminal: choose the shell local terminals run, with its arguments; the list offers the common shells installed on this computer.
- Custom shortcuts can use Shift with Insert, Delete and similar keys, such as Shift+Insert to paste.

### Improved

- On Windows, local terminals run PowerShell by default, and their tabs show only the program’s name.
- The Windows installer is in Chinese on Chinese systems.
- The app icon is the same size as other apps’ icons on macOS.

## [0.1.9-beta.1]

### Added

- Local terminal in Settings › Terminal: choose the shell local terminals run, with its arguments; the list offers the common shells installed on this computer.
- Custom shortcuts can use Shift with Insert, Delete and similar keys, such as Shift+Insert to paste.

### Improved

- On Windows, local terminals run PowerShell by default.
- The Windows installer is in Chinese on Chinese systems.
- The app icon is the same size as other apps’ icons on macOS.

## [0.1.8]

### Added

- Interaction in Settings › Terminal: copy on select, and make right-click paste, show a menu or do nothing.

### Improved

- macOS packages come separately for Apple silicon and Intel, so downloads are smaller.

### Fixed

- On ESXi and similar hosts, Test connection said keyboard-interactive authentication was needed, and saved passwords didn’t work.
- Restart to update said a file couldn’t be found when updates were checked for soon after starting.

## [0.1.8-beta.1]

### Added

- Interaction in Settings › Terminal: copy on select, and make right-click paste, show a menu or do nothing.

### Improved

- macOS packages come separately for Apple silicon and Intel, so downloads are smaller.

### Fixed

- On ESXi and similar hosts, Test connection said keyboard-interactive authentication was needed, and saved passwords didn’t work.

## [0.1.7]

### Added

- On Windows, the SFTP local folder list shows every drive, so you can switch to another one.

### Improved

- Click a column title in SFTP file lists to sort by it.

### Fixed

- Uploads through some bastion hosts failed, and saving in the editor dropped the SFTP connection.
- Columns widened by dragging in SFTP went back to their old width after changing folders.

## [0.1.7-beta.2]

### Added

- On Windows, the SFTP local folder list shows every drive, so you can switch to another one.

### Improved

- Click a column title in SFTP file lists to sort by it.

### Fixed

- Columns widened by dragging in SFTP went back to their old width after changing folders.

## [0.1.7-beta.1]

### Fixed

- Uploads through some bastion hosts failed, and saving in the editor dropped the SFTP connection.

## [0.1.6]

### Added

- `shellrs exec --terminal` in the external CLI: runs a command in a terminal already open in ShellRS, for bastion hosts that allow logging in only once.
- A scrollbar on the right of the terminal, to drag through earlier output.

## [0.1.6-beta.1]

### Added

- `shellrs exec --terminal` in the external CLI: runs a command in a terminal already open in ShellRS, for bastion hosts that allow logging in only once.

## [0.1.5]

### Added

- An English interface: it follows the system language by default, or choose one in Settings › Appearance › Language; changes apply at once.
- An English user manual; the README shows the English version by default.
- Anonymous usage statistics, which can be turned off in Settings › About › Privacy.

### Improved

- The default dark appearance is a softer charcoal gray.
- Hovered and selected rows in lists are easier to tell apart.
- With split panes, the right sidebar follows the remote terminal you click into, and its title shows the host’s name.
- Docker tabs that don’t fit scroll sideways instead of being cut off.

### Fixed

- The right sidebar closes once a tab dragged into another group covers the terminal.

## [0.1.4]

### Added

- Terminal themes: 10 color schemes each for the light and dark appearance, and the interface can take the theme’s colors too.
- Keyword highlighting in the terminal: color the text that matches your rules, and get a notification when one matches if you like.
- Keyboard shortcuts in Settings: view, rebind, disable or restore shortcuts, with new shortcuts to switch tabs.
- In the terminal, ⌘= / ⌘- / ⌘0 (Ctrl on other platforms) change the terminal font size; outside it, they zoom the interface.
- Settings › General: remember the window’s size and position.
- Settings › About: a link to the website.
- The external CLI can list, create, change and delete hosts and credentials (`shellrs hosts`, `shellrs credentials`), and sync folders with `shellrs sync`.

### Improved

- Searching the host list also finds group names.
- Settings stays on its category when you switch to another tab and back.
- The terminal font size ranges from 10 to 28.
- The external CLI lists hosts with `shellrs hosts list`.

### Fixed

- The terminal no longer freezes when a remote program stops halfway through a frame.

## [0.1.3]

### Added

- A built-in editor for SFTP: double-click a text file to edit it in an editor tab, and ⌘S saves it straight back to the server, with syntax highlighting for common languages.
- SFTP preview: double-click an image for a quick look, and zoom in, zoom out or see it at actual size; right-click Markdown and SVG files and choose Preview.
- Show hidden files in SFTP, separately for the local and remote sides.
- Copy path in the SFTP context menu.
- Web addresses in the terminal show as links; ⌘-click (Ctrl-click on other platforms) opens them in the browser.
- Mouse support in the terminal: click and scroll in vim, htop and tmux.
- What remote programs (such as tmux and vim) copy goes straight to this computer’s clipboard.
- Terminal notifications: when a program asks for a notification or rings the bell while ShellRS isn’t in front, you get a system notification.
- `shellrs exec --json` in the external CLI: no more quoting trouble or garbled text in Windows PowerShell.

### Improved

- The context menu of SFTP folders no longer has a needless Open; double-click to go in.

## [0.1.2]

### Added

- Quick connect: Quick connect… at the top right of the title bar connects to a host without saving it, keeping the password in memory only (to add a host, use + in the host list or ⌘N).
- Find a host on the start page: search the saved hosts, then press Enter or click to connect.

### Improved

- Test connection no longer needs a password; without one, it tries the way No password does.

## [0.1.1]

### Improved

- A shorter skill description for AI agents.

## [0.1.0]

The first public release of ShellRS.

### Added

- Hosts and groups: saved, with groups nested to any depth, search, and dragging to arrange them.
- Credentials: passwords, keys (a file on this computer, pasted or newly generated) and the SSH agent; several hosts can share one credential.
- Connections: direct, through jump hosts, or through an HTTP / SOCKS5 proxy.
- Terminals: local terminals and multiple SSH terminals, with find, clear and latency.
- The right sidebar: Monitor, Network, Processes, Services, Docker, History and Snippets for the current remote terminal.
- SFTP: a WinSCP-style dual-pane file browser, with resumable uploads and downloads and a transfer queue.
- Port forwarding: local, remote and dynamic, reconnecting after a drop, and able to start with ShellRS.
- Opening from bastion hosts: open a terminal or SFTP with `ssh://` and `sftp://` links, as with Xshell and WinSCP, without saving the connection.
- The external CLI: the `shellrs` command lets AI agents run commands and transfer files with the saved hosts.
- Online updates: new versions are checked for and downloaded in the background, announced at the top right of the title bar, and installed on restart or quit.

## [0.1.0-beta.9]

### Added

- Bastion hosts can open ShellRS’s SFTP with an `sftp://` link, as they open WinSCP.
- When ShellRS is opened from a bastion host, the host sidebar on the left collapses and the terminal or SFTP fills the window.

## [0.1.0-beta.8]

### Fixed

- Connections opened from bastion hosts closed right after logging in.

## [0.1.0-beta.7]

### Fixed

- Some bastion hosts couldn’t be reached: SSH servers such as Apache SSHD that have no curve25519 and offer only 2048-bit DH groups used to drop the connection during the handshake. Key exchange now matches OpenSSH’s defaults, with ECDH (NIST curves), and group exchange accepts 2048-bit groups: any server OpenSSH reaches with its defaults, ShellRS reaches too.
- A failed connection says why, such as connection refused, timed out, or no algorithm in common with the server (listing the server’s), instead of only “Couldn’t establish an SSH connection. Check the address, port and host key”.
- Docker: an image with several tags shows one row per tag; details and deletion apply to that row’s tag, and deleting removes only that tag. An image with a repository name but no tag shows as “repository:<none>” instead of being taken for “repository:latest”. Images with a registry address (such as `registry.example.com/app:1.0`) can now be deleted and inspected too.

## [0.1.0-beta.6]

### Added

- Opening from bastion hosts: bastion hosts such as JumpServer can call ShellRS as they call Xshell (`ShellRS ssh://user@address:port`, or `-url ssh://… -newtab name`) to open a terminal tab to the host. It’s a temporary connection: it isn’t saved to the host list and goes away when its tabs close, and a password in the link stays in memory only. When ShellRS is already running, the link opens there instead of in another copy. The program to enter in the bastion host is `shellrs.exe` in the installation folder on Windows (by default `%LOCALAPPDATA%\Programs\ShellRS\shellrs.exe`), and `/Applications/ShellRS.app/Contents/MacOS/shellrs` on macOS.
- External CLI: `shellrs list` also lists temporary connections with tabs open (marked as temporary), so agents can run commands and transfer files with them.
- External CLI: Agent Skills can be installed to WorkBuddy.

### Improved

- Once a new version has downloaded, the update button at the top right of the title bar turns green to stand out. The update dialog no longer lists the release notes: What’s new opens the changelog on the website, next to Restart to update.
- Docker: compose projects with several containers start collapsed; a project with one container, running, starts expanded.

## [0.1.0-beta.5]

### Added

- A right sidebar for terminals: with an SSH terminal in front, a column of tool buttons runs down the right edge of the window. Click one to open it on the right; ⌘⌥B (Ctrl+Alt+B on other platforms) shows or hides it. The tools run over the terminal’s own SSH connection, without logging in again:
  - **Snippets**: save common commands by category, and type one into the terminal or run it with a click.
  - **History**: the host’s bash history, searchable; type a command into the terminal or run it with a click.
  - **Docker**: containers grouped by compose project, to start, stop, restart and view logs; details and deletion for volumes, images and networks.
  - **Services**: systemd services’ status and logs, to start, stop, restart and enable at boot.
  - **Processes**: the memory and CPU use of processes, with details and ending a process.
  - **Network**: TCP and UDP connections and listening ports, with the processes they belong to.
  - **Monitor**: live CPU, memory, network and disk.

  Services, Processes, Network and Monitor support Linux hosts only.
- Copy IP address in the host context menu (Copy hostname when the address is a domain name).

### Improved

- Hints in the port forwarding and credential lists show on the right of the row, as in the host list.
- The SFTP selection rectangle has the same color as selected files.
- The app icon has more margin.

### Note

- The first start upgrades the local database (adding snippets), backing it up first as `shellrs.db.v13.bak`. After the upgrade, 0.1.0-beta.4 and earlier can no longer open the database.

## [0.1.0-beta.4]

### Fixed

- Windows: paths in the SFTP local panel no longer show as `\\?\C:\Users` but as the usual `C:\Users`, and so does Source in the transfer queue. Local bookmarks added earlier with `\\?\` can be deleted and added again; uploads stopped halfway before the update can’t be resumed and have to start over.

## [0.1.0-beta.3]

### Improved

- macOS: the close button at the top left of the window now hides ShellRS in the background, with open connections, SFTP transfers and port forwarding running as before; click the Dock icon to get the window back with all its tabs. To quit, press ⌘Q or right-click the Dock icon and choose Quit. Before, after the window was closed, ShellRS stayed in the Dock but its window couldn’t be opened.
- The start page no longer repeats a hint when there are no recent connections.

## [0.1.0-beta.2]

The first test release of ShellRS, on the Beta channel only, to try out installation and online updates. Later test releases arrive by online update.

### Added

- Hosts and groups: saved, with groups nested to any depth, search, and dragging to arrange them.
- Credentials: passwords, keys (a file on this computer, pasted or newly generated) and the SSH agent; several hosts can share one credential.
- Connections: direct, through jump hosts, or through an HTTP / SOCKS5 proxy.
- Terminals: local terminals and multiple SSH terminals, with find, clear and latency.
- SFTP: a WinSCP-style dual-pane file browser, with resumable uploads and downloads and a transfer queue.
- Port forwarding: local, remote and dynamic, reconnecting after a drop, and able to start with ShellRS.
- The external CLI: the `shellrs` command lets AI agents run commands and transfer files with the saved hosts.
- Online updates: new versions are checked for and downloaded in the background, announced at the top right of the title bar, and installed on restart or quit.
