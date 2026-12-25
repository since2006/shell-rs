---
title: "Hosts"
description: "Add, group, import and export hosts. Configure SSH authentication, jump hosts, proxies, Telnet login and serial ports."
sidebar:
  order: 10
---

Each entry in the host list is a saved host. Save separate entries to use different accounts on one machine. For a single login, use [Quick connect](quick-connect.md).

1. Click “+” above the list or press ⌘N (Ctrl+Shift+N on Windows and Linux).
2. Choose “Protocol” below the name. These instructions cover SSH. See [Telnet hosts](#telnet-hosts) or [Serial hosts](#serial-hosts) for other protocols.
3. Enter the address, port and login details. The name defaults to the address. For jump hosts and proxies, set the [connection method](#connection).
4. Optionally click “Test connection”. Save the host, then double-click it to open a terminal.

Editing the protocol retains shared fields such as the name, address, group, route and notes. Other fields use the new protocol’s defaults. A host used as a jump host or for forwarding must remain SSH.

## Authentication

ShellRS first asks whether the server permits login without authentication. If it doesn’t, the selected method applies.

| Authentication | What to enter | Login behavior |
| --- | --- | --- |
| Password | A username and optional password. Saved passwords go into the system keychain. | ShellRS uses the password without trying the SSH agent or keys first. Leave it blank to be prompted on new connections. |
| Credential | Choose a [credential](credentials.md). The host’s username overrides the credential username if supplied. No separate password is needed. | “Test connection” uses the same credential as login. A key credential can serve several usernames. |
| No password | Username only | Like `ssh`, tries the SSH agent, then `id_ed25519`, `id_ecdsa` and `id_rsa` in `~/.ssh`. A password requirement fails without a prompt. Verification codes after key authentication can still be entered or filled automatically. |

**Testing a connection versus logging in**

If “Test connection” runs with “Password” chosen but no password entered, it tries what “No password” would (no authentication, the SSH agent, the default private keys) and explains why if it can’t connect.

A password or key passphrase entered at a prompt stays in that tab’s memory after successful login. Reconnect, duplicate the session or open SFTP from the tab to reuse it. New connections from the list ask again. Closing the tab clears it without writing to the keychain.

**Keyboard-interactive authentication**

With “Password”, ShellRS follows OpenSSH and PuTTY by trying keyboard-interactive authentication before plain password authentication when available. NSFOCUS OSMS may accept a password only this way. Servers such as ESXi that offer only keyboard-interactive login are supported too.

A saved password answers a single hidden prompt such as “Password:”. ShellRS asks for other responses, including verification codes, unless you enable [automatic one-time codes](#advanced).

## Connection

Choose “Connection” below “Group”. Terminals, SFTP, port forwarding, the external CLI and “Test connection” all follow this route. “Direct” connects from this computer to the address and port by default.

**Jump hosts**

1. Select “Jump hosts”, then “Add jump host” to find saved SSH hosts by name or address.
2. Add hops in order. Check the route at the top, for example “This computer → aliyun-99 → zentao → This host”. To reorder, remove a hop with × and add it again.
3. Enter an address reachable from the last hop, such as an internal address.

ShellRS logs in to the first jump host, which connects to the second, and so on, until the last one connects to the host. Each jump host uses its own address, port, authentication and trust records. The first connection asks for each host key and identifies the hop.

Only the first jump host’s HTTP or SOCKS5 proxy or proxy command applies. List all subsequent hops explicitly. Their own connection routes don’t apply.

**Proxy**

Select HTTP (`CONNECT`) or SOCKS5 and enter an address and port, for example `127.0.0.1:7890`. The proxy resolves the host address.

If the proxy requires authentication, enter a username and password. Hosts using the same proxy and username share a keychain password. Missing or rejected credentials cause an error without a prompt.

**Proxy command**

SSH hosts only. ShellRS runs a command and reaches the host through its standard input and output, like OpenSSH’s `ProxyCommand`. It’s for servers with no port 22 open that you reach through a provider’s tunnel, such as Cloudflare Access (`cloudflared access ssh --hostname %h`), AWS SSM or Google Cloud IAP.

| Placeholder | Substitution |
| --- | --- |
| `%h` | Address |
| `%p` | Port |
| `%r` | Username |
| `%%` | One literal `%` |

ShellRS rejects substitutions if the address or username contains spaces, quotes or characters such as `;` or `$`. The command runs with `sh` on macOS and Linux and with `cmd` on Windows, with no window, and when the connection ends, the command ends along with whatever it started.

On macOS, Finder and Dock launches have only system paths. ShellRS also searches Homebrew (`/opt/homebrew/bin` and `/usr/local/bin`), MacPorts, `~/.local/bin` and `~/go/bin`. Enter the full path for other locations.

Logging in through a proxy command may take up to 2 minutes, so there’s time to sign in in the browser. If the command exits while connecting (it isn’t installed, say, or you aren’t signed in), the error shows its exit code and the last few lines it printed. Proxy commands sync, but phones can’t run them, so these hosts don’t connect on a phone. The external CLI can’t set a proxy command.

**Editing and deleting hosts**

Open tabs keep the original name, icon, status information and reconnection settings. Open a new tab to use changes to the address, name or protocol. Deleting the host leaves tabs open but removes actions such as “Edit host…” and “Open SFTP”.

**Deleting a jump host breaks subsequent connections through it.** Check the affected count in the confirmation. The “Deleted host” entry remains in the route. ShellRS won’t bypass it or connect directly. Remove or replace the missing hop in each host’s settings. Existing connections continue.

Drag reordering of jump hosts, HTTPS proxies and route indicators in the host list aren’t supported yet.

## Notes

Use “Notes” to record the purpose, owner or expiry date. Press Enter for a new line. Notes are stored in the local database and don’t affect connections. With [cloud sync](sync.md) enabled, notes travel with hosts included in sync.

## Advanced

“Advanced” at the bottom of the dialog opens automatically when editing a host with advanced options set. Otherwise it starts collapsed.

| Protocol | Options |
| --- | --- |
| SSH | One-time codes, commands after login, old algorithms, network device / restricted shell, X11 forwarding, Backspace, encoding, send delays and idle keepalive. |
| Telnet | Commands after login ([rules](#telnet-hosts)), Backspace, encoding, send delays and idle keepalive. |
| Serial | Backspace, encoding, send delays and idle keepalive. |

Options apply per host. They sync for SSH and Telnet. Serial hosts stay local. The external CLI can’t configure these options and preserves them when updating a host.

**Automatic one-time codes**

For 6-digit TOTP codes from Google Authenticator or bastion host MFA, check this computer’s clock first. Clock drift can cause the server to reject codes.

1. Select “Fill in one-time codes”.
2. Enter the authenticator app’s Base32 key in “OTP secret”. Spaces, dashes and case don’t matter. Only the system keychain stores it locally. Sync encrypts it.
3. Set “Prompt to match” to part of the question, such as `Please enter the mobile app OTP verification code`. Matching ignores case and also checks instructions if there’s only one question.

Left empty, it matches the usual wordings, such as Verification code, OTP, MFA, 2FA, passcode, 验证码 and 动态口令. ShellRS submits the current 6-digit code for matching prompts in terminals, SFTP, port forwarding, the external CLI, “Test connection” and jump host logins.

Other questions keep their usual behavior. A “No password” host that fills in codes also logs in to a server that asks only for the code, and still asks nothing else. If the server refuses reuse within 30 seconds, ShellRS waits for a new code and submits it. This can slow down a second login.

**Disabling automatic codes or deleting the host removes the secret from the keychain.** A duplicate gets its own copy.

### Commands after login

**Never put passwords here.** SSH login commands are saved as plain text in the database and sync with the host. Put a command that stops to ask for a password (such as `sudo` with one) last, or the next line is typed as the password.

Enter one command per line in “Commands after login”. Use them for `sudo -i`, a `cd` to the folder you work in, loading environment variables, or picking the target in a bastion host’s menu. A blank line between two is a press of Enter.

On each connection, including Enter to reconnect, ShellRS submits each line with Enter. It waits for login messages and the prompt, then half a second of silence before the first line. Each subsequent line waits for output to pause. With continuous output or none, the maximum wait is 3 seconds.

“Duplicate session” on one of the host’s tabs runs them in the new tab first, then goes to the folder the old tab is in. SFTP, port forwards and the external CLI’s `exec` don’t run these commands.

### Old algorithms

“Allow old algorithms” is for old servers and bastion hosts that support nothing newer. Like OpenSSH, ShellRS excludes these algorithms by default.

- CBC ciphers (aes128-cbc, aes192-cbc, aes256-cbc).
- SHA-1 key exchanges (diffie-hellman-group14-sha1, diffie-hellman-group-exchange-sha1, diffie-hellman-group1-sha1).

Enabling this option adds these algorithms last. Both lists are signed by the server during the handshake to prevent intermediaries from removing newer algorithms. Newer algorithms still take priority. Each hop uses its own setting.

When ShellRS reports that only old algorithms are supported, “Allow and reconnect” enables the option for this host and retries in the same tab. SFTP reopens a tab in the same position.

### Network devices

If a switch, router or firewall hangs or disconnects when a second channel opens, select “Network device / restricted shell”. As with [external connections](opening-from-a-bastion-host.md#external-connections), the terminal skips the separate OS detection channel.

Only Snippets and the AI assistant remain in the sidebar. Assistant commands run in the terminal. An SFTP tab and the external CLI’s `exec` have connections of their own and aren’t affected. With this option off, an unanswered detection probe leaves the terminal usable but the system unidentified.

### X11 forwarding

With “Enable X11 forwarding” selected, graphical programs run in the terminal, such as `xclock`, `xterm` or `virt-manager`, show their windows on this computer. This computer needs an X server:

- macOS: install [XQuartz](https://www.xquartz.org/).
- Windows: install VcXsrv or Xming, and keep the default display number 0.
- Linux: the desktop has one (through XWayland on Wayland desktops).

ShellRS connects to the X server `DISPLAY` names on this computer, or `localhost:0` on Windows when it isn’t set. The server’s sshd needs `X11Forwarding yes`, and `xauth` installed.

Once the server accepts, the status bar shows “X11” on the right, or “X11 · 2” while programs are showing, with the number of programs. Hover over it to see this computer’s display. If the server doesn’t accept it, or this computer has no X server or can’t reach it, the terminal opens as usual and ShellRS tells you once per connection. The [connection log](terminal.md#login-banner-and-connection-log) has the details.

If a window doesn’t appear:

- If the number in the status bar went up, the window is probably behind ShellRS. This computer’s window manager places forwarded windows and may put them under the current one. Switch to it with Alt+Tab, the taskbar or the Dock.
- If the program says `cannot open display` or `Authorization required`, it was probably started as another user with `su` or `sudo -u`, which leaves out `DISPLAY` or the credential. Run it as the user you logged in as.

**Turn it on only for servers you trust.** As with `ssh -Y`, programs on the server get full use of your X server, including reading keystrokes and capturing the screen. ShellRS gives the server a random credential made for the connection, swaps in your X server’s own (from `~/.Xauthority` or `XAUTHORITY`) only when a program connects back, and refuses connections with the wrong one.

Only terminal tabs forward X11. SFTP, Status, port forwarding and the external CLI don’t, and quick connections don’t have the option. Forwarded windows close when the terminal disconnects or closes.

### Backspace key

“Backspace sends” defaults to DEL. If Backspace fails to delete characters on a switch, such as an H3C device using legacy algorithms, choose Ctrl+H. With that setting, Ctrl+Backspace sends DEL, as in xterm.

### Encoding

If terminal text or SFTP file names appear garbled, or input isn’t recognized, set “Encoding” next to “Backspace sends” to match the host.

Choose UTF-8 (default), GBK (Simplified Chinese), Big5 (Traditional Chinese), Shift_JIS or EUC-JP (Japanese). The terminal sends characters outside that encoding as `?`. SFTP can’t use them in file names and reports an error. Reopen the terminal or SFTP tab for a change to take effect.

### Send delays

Use delays if a device such as a serial switch drops characters during long pastes. They apply to pasted text, the [compose pane](tabs.md#compose-pane) and snippets. Typing is unaffected.

| Option | When to wait | Maximum |
| --- | --- | --- |
| Line delay (ms) | After Enter, before the next line | 10,000 ms |
| Character delay (ms) | Between characters on a line | 1,000 ms |

Blank or 0 means no wait. With both at 0 ShellRS sends everything at once. Press any key in the terminal, including Ctrl+C, to stop sending the rest.

### Idle keepalive

Bastion hosts such as JumpServer, and shells with `TMOUT` set, end a session that goes too long without input. They go by what is typed, so SSH’s own keepalive doesn’t count.

Set “Idle keepalive” to 1, 5, 10, 20 or 30 minutes, shorter than the server’s idle limit. Once nothing has been typed in the terminal for that long, ShellRS sends what you choose under “Send”, then again after each interval until you type. It’s off by default, and changes apply to tabs opened afterwards.

| Send | On screen | bash’s `TMOUT` |
| --- | --- | --- |
| Enter (CR) | Adds an empty prompt line | Works |
| Null character (NUL) | Nothing | No effect |
| `uptime` | Shows the command and its output | Works |
| Custom command | Shows the command and its output | Works |

All four work with JumpServer and with zsh’s `TMOUT`. If in doubt, choose “Enter (CR)”. `uptime` is sent with a leading space, which keeps it out of the history on Ubuntu and other systems set up that way.

**A custom command runs over and over with nobody watching, so use one that only shows information.** It’s a single line, and Enter is added when it’s sent. It’s saved as plain text and syncs with the host, so leave passwords out.

ShellRS sends your choice only at an empty prompt. In these cases it sends input that leaves nothing behind instead, so it never runs a command or answers a question for you. That input has no effect on bash’s `TMOUT`.

- A command is half typed, or the terminal is waiting at a question such as `[Y/n]` or a password.
- A program is running with the cursor on an empty line, or a full-screen program such as vim or tmux is open.
- You just ran a command using Tab completion or history, and the prompt doesn’t end in a usual symbol such as `$`, `#`, `%` or `>`.

Full-screen programs such as less and old versions of vim take any input as a key, so nothing is sent to them. Nothing is sent during file transfers or `exec --terminal` either.

Programs with a prompt of their own, such as mysql and python, take `uptime` or a custom command as their input. If you leave the terminal in one of them for long, choose “Enter (CR)”.

## Host tree

A host’s icon shows the detected operating system or the first letter of the host name. Telnet and serial hosts always use the initial. Initials and icons without a brand color, such as macOS and AlmaLinux, use a consistent color based on the address or serial port.

**Viewing addresses and notes**

| Mode | Details |
| --- | --- |
| Names only (default) | Hover to see `user@address:port` and up to 6 lines of notes. |
| “Show host details” beside search | Shows `user@address:port` under each name, omitting the user for Telnet and showing device settings for serial hosts. Notes occupy one truncated line. Groups stay on one line. Hover tips are disabled. |

Click again to show names only. ShellRS remembers the setting.

**Host menu and ID**

Right-click to connect, open SFTP, edit, duplicate, copy the IP or hostname, copy the ID or delete. Eligible SSH hosts also offer “Show on Status” or “Remove from Status”. See [Status](status.md).

“Copy ID” copies a random 16-character identifier such as `Jwg5rHvXCxw89paM` for other tools. Assigned at creation, it survives renames and address changes. Duplicates get new IDs and deleted IDs aren’t reused.

**Locating the active host**

Switching tabs or clicking another split selects the corresponding host and scrolls to it. Local terminals, Settings, quick connections and external connections clear the selection.

For a collapsed group or filtered host, right-click the terminal or SFTP tab and choose “Show in host list”. This opens the list, expands ancestor groups for this run, clears any search hiding the host and selects it.

**Recent connections**

When no tabs are open, double-click a host in “Recent” or press Enter to connect. Right-click to select it and open the same menu. Only the list scrolls. Its title, “Find a host” and “New host…” stay in place.

If the ShellRS website has a promotion, such as a mobile app link, it appears at the bottom. Click the image or link to open it in your browser.

### Selecting several hosts

Hold ⌘ (Ctrl on Windows and Linux) and click to add or remove a host. Shift+click selects a range from the last row you clicked. Only visible hosts are selected. Collapsing a group or filtering the list removes hidden hosts from the selection.

Right-click any selected host to act on the whole selection.

| Action | Result |
| --- | --- |
| Connect or Enter | Opens a tab per host. More than 10 hosts require confirmation. |
| Copy addresses or IDs | One per line in list order. Serial hosts are skipped when copying addresses. |
| Show on Status or Remove from Status | Add or remove eligible [SSH hosts](status.md#choosing-hosts). |
| Delete | Check the host count, forwarding rules to be deleted and dependent hosts in a single confirmation. Open tabs remain. |

A plain click goes back to one host, and switching tabs selects that tab’s host. Dragging moves one host at a time.

## Finding hosts

| Entry point | Search fields | Enter |
| --- | --- | --- |
| Find a host (⌘P, Ctrl+Shift+P on Windows and Linux) | Name, address, username, notes or group. Space-separated terms must all match. | Connect to the highlighted host. |
| Search above the list | Host name, address, username and group name. | Connect to the first direct host match in list order, excluding group-only matches. |

“Find a host” sits beside “New host…” and works from terminals too. Recent hosts appear first, then the rest by name. Each row includes its group and `user@address:port`. Typing selects the first match. Use ↑ or ↓ to switch or click a host to connect.

List search expands ancestor groups and shows all descendants of matching groups. Press Esc to clear. After clicking the list, use ↑ and ↓ to cycle, ← and → to collapse or expand and Enter to connect or toggle a group.

## Groups and ordering

Clear the search before dragging items to change their order.

| Drop target | Result |
| --- | --- |
| Above or below a sibling of the same type | Reorder siblings. |
| Host onto group | Move into the group. |
| Group onto center of another group | Create a subgroup. |
| Empty space | Return to the root. |

Groups precede hosts at each level. The local database saves ordering and expansion state.

**Deleting a group also deletes every subgroup and host it contains.** Check the counts before confirming.

## Importing hosts

Import hosts and their groups from OpenSSH, Tabby, Xshell, MobaXterm, SecureCRT or electerm.

**Check the source before importing.** ShellRS ignores passwords, including plain text passwords in electerm JSON files. Keep these files safe. Set up jump hosts manually after import. The preview omits RDP, VNC, FTP and serial connections.

1. Open “…” above the host list or right-click an empty area of the list. Choose the import command for your source.
2. Review the preview. To switch files, click “Choose file…” or, for Xshell and SecureCRT, “Choose folder…”. In the macOS file picker, press ⌘⇧. to show hidden folders such as `.ssh`.
3. Select the hosts to import and check their names, groups, usernames and authentication methods.
4. Click “Import N hosts”. Existing hosts stay unchanged.

**Review the preview**

| Field | Import rules |
| --- | --- |
| Status | “New” marks a host you can add. A host with the same protocol, address and port as an existing host is marked “Saved” and can’t be selected. |
| Name and username | Edit either value. A saved credential supplies its own username. The preview skips entries with username `git` or a code hosting address such as GitHub, GitLab, Bitbucket or Gitee. |
| Group | Keep the original group, enter a path such as `Production/East` to create nested groups, or leave it blank for no group. Each new path is created once. |
| SSH authentication | Unless a key matches the rules below, “No password” tries the SSH agent and default keys. To use a password, choose “Password” or a saved credential under “Authentication”. |
| Telnet authentication | “Telnet” follows the address. Automatic login is off by default. Choose “No password”, “Password” or a password credential. |

If `IdentityFile` points to a local private key other than the default keys (`~/.ssh/id_ed25519`, `id_ecdsa` and `id_rsa`), ShellRS looks for a credential with that key and username.

- Reuse a matching credential if one exists.
- Otherwise, ShellRS creates a “Local file” credential named after the key file and copies the key into `keys/` in the data folder. Rows with the same key and username share one credential. Later imports recognize the copy.

**OpenSSH configuration**

“Import from ~/.ssh/config…” creates one host for each explicit name on a `Host` line. It skips names containing `*` or `?` or starting with `!`. Several names for the same address, port and username give one host.

- As with `ssh -G`, ShellRS reads matching blocks in file order, including `Host *`, and uses the first value for each option. It reads `HostName`, `Port`, `User` and the first `IdentityFile`. If `User` is missing, it uses your local username.
- `Include` is followed (relative paths are under `~/.ssh`, wildcards work). `Match` blocks are skipped (except `Match all`).
- Comments such as `# ShellRS group: Production/East` restore groups. `ProxyCommand` becomes “Proxy command”. ShellRS ignores `ProxyCommand none` and `ProxyJump`.

“Import from ~/.ssh/known_hosts…” lists each host once, regardless of how many keys it has. ShellRS reads the port from `[address]:port`. The file has no usernames, so each is set to `root`.

ShellRS can’t recover addresses from hashed entries starting with `|1|`, the default on Ubuntu and Debian. The dialog shows the count. **Importing hosts doesn’t copy trust decisions.** Verify the host key on first connection.

**Other clients**

| Source | File or folder | Imported data |
| --- | --- | --- |
| Tabby | `config.yaml` | SSH and Telnet profile names, addresses, ports, usernames, first available local key files, proxy commands and groups. Templates and built-in profiles are skipped. |
| Xshell | `Sessions` folder with `.xsh` files | SSH and Telnet addresses, ports and usernames. Subfolders become groups. Sessions that log in with Xshell’s own user keys need a key credential set up after importing. |
| MobaXterm | `MobaXterm.ini` or exported `.mxtsessions` file | SSH addresses, ports, usernames and key files. Telnet addresses and ports. Session folders become groups. |
| SecureCRT | Folder with `.ini` session files | SSH2, SSH1 and Telnet addresses, ports, usernames and key files. Subfolders become groups. |
| electerm | JSON file from “export” in “Settings sync”, such as `2026-01-02-03-04-05-electerm-all-data.json` | SSH and Telnet bookmark addresses, ports, usernames and groups. Bookmarks in “default” have no group. Untitled bookmarks use the address as the name. |

Tabby and SecureCRT store their settings in different locations on each platform.

| OS | Tabby configuration folder | SecureCRT session folder |
| --- | --- | --- |
| macOS | `~/Library/Application Support/tabby/` | `~/Library/Application Support/VanDyke/SecureCRT/Config/Sessions` |
| Windows | `%APPDATA%\tabby\` | `%APPDATA%\VanDyke\Config\Sessions` |
| Linux | `~/.config/tabby/` | `~/.vandyke/SecureCRT/Config/Sessions` |

- Xshell uses `Documents\NetSarang Computer\<version>\Xshell\Sessions`, preferring the newest of versions 8, 7 and 6. To move from Windows to a Mac or Linux, copy the whole `Sessions` folder over and pick it with “Choose folder…”.
- MobaXterm stores its settings in `%APPDATA%\MobaXterm\` for installed copies and beside the executable for portable copies.
- For electerm, ShellRS selects the latest export in Documents, Downloads or Desktop. Click “Choose file…” to browse elsewhere.

## Exporting hosts

Export saved SSH hosts as an OpenSSH configuration file for `ssh`, VS Code Remote-SSH and other compatible clients.

1. Choose “Export as SSH config…” from “…” above the host list or right-click an empty area of the list. To export a group and its subgroups, right-click the group instead.
2. Choose where to save the file. The dialog defaults to Downloads and suggests `shellrs-hosts.conf` for all hosts or `shellrs-<group name>.conf` for a group.
3. Use it as a config file of its own, or add an `Include` line for it to `~/.ssh/config`.

| Option | Exported value |
| --- | --- |
| `Host` | One block per host, with its name as the alias. Spaces, `*`, `?`, `!`, `#`, commas and quotes become `-`. Duplicate aliases get suffixes such as `-2` and `-3`. |
| `HostName`, `Port`, `User` | Address, port and effective login username. ShellRS omits `Port` for port 22. |
| `IdentityFile` | Path to the private key stored by ShellRS for a key credential. |
| `ProxyCommand`, `ProxyJump` | Proxy command and jump host aliases. Jump hosts outside the group are included. HTTP and SOCKS5 proxies appear as comments and require manual configuration. |
| Group comment | `ssh` ignores comments such as `# ShellRS group: Production/East`. ShellRS uses them to restore groups on import. |

The file excludes passwords, passphrases, one-time codes, commands after login and settings such as legacy algorithms. The notification shows how many Telnet and serial hosts were skipped. Set up jump hosts again after importing because ShellRS ignores `ProxyJump`.

## Telnet hosts

**Use Telnet only on trusted networks. Usernames, passwords and terminal data travel in plain text.** Common uses include switches, routers, console servers with one port per device, GNS3 and EVE-NG consoles, and embedded devices.

1. Choose “Telnet” under “Protocol” and enter the address. It doubles as the name if you leave the name blank. The default port is 23. When adding a host, switching between SSH and Telnet toggles the port between 22 and 23 until you edit it.
2. Connect directly, through SSH jump hosts or via a proxy. Through jump hosts, the last one connects to the Telnet host’s address and port, so enter the address as seen from there. A Telnet host can’t be a jump host, and no port forward can go through it.
3. Set “Log in automatically” if needed. By default, enter your username and password in the terminal after connecting.
4. Click “Test connection” to check that the address and port are reachable over the selected route. The test disconnects immediately and skips automatic login.

**Automatic login**

| Setting | What to enter |
| --- | --- |
| Manual | Both fields are optional. ShellRS stores the password in the system keychain. Leave the password blank to send only the username. For a device that asks only for a password (such as a Cisco device with just a `line vty` password), leave the username empty. |
| Credential | Choose a password credential for both the username and the password. Telnet doesn’t support keys or SSH agent credentials. |
| Username prompt and Password prompt | Leave blank to match common prompts such as `login:`, `Username:`, `User Name:` and `Password:`. Enter text to match only that prompt. Matching ignores case and spaces at the end of the line, and looks only at the end of the line the cursor is on. |

ShellRS sends each value once when the corresponding prompt appears. If the password prompt comes first, it sends only the password. Log in manually if the username prompt returns after a failed attempt. Pressing a key before automatic entry cancels it.

**Commands after login**

Under “Advanced”, set up wait and send rules to enter privileged mode (`enable` on Cisco, `super` on Huawei and H3C) or disable paging. Use the arrows on the right to reorder rules. They run on every connection, including reconnects with Enter.

**Check “Password” for rules that send passwords.** ShellRS masks the value, stores it only in the system keychain and syncs it if sync is on. Deleting a rule or host removes the password. A duplicate host gets its own copy.

For a Cisco switch, set up the rules in this order.

| Text to wait for | Text to send | Password |
| --- | --- | --- |
| `>` | `enable` | Off |
| `Password:` | Privileged mode password | On |
| `#` | `terminal length 0` | Off |

Matching starts when automatic login sends the password, or when the password prompt appears if you enter it manually. With automatic login off, matching starts as soon as you connect.

- When the output contains the specified text, ShellRS sends the line followed by Enter. Matching ignores case and control sequences such as colors. Leave “Text to send” blank to send Enter alone, as for “Press RETURN to get started”.
- Leave “Text to wait for” blank to send after half a second of silence or after 3 seconds at most.
- Each rule checks only output received after the previous send. A repeated `login:` after a failed attempt won’t trigger a rule waiting for `>` or `#`. After 30 seconds without a match, ShellRS skips the remaining rules and shows the reason in the terminal.

**Using the terminal**

The terminal reports its type (xterm-256color) and window size to the device and updates the size when you resize the window. Enter sends CR LF, as in PuTTY by default. After a disconnect (for example, after `exit`), press Enter to reconnect in the same tab. Open a new tab to apply changed settings.

“Send break” in the tab menu sends a Telnet break, which a console server converts to a serial break. There’s no “Open SFTP”, the right sidebar has only Snippets, and there’s no system detection or latency. The default is UTF-8. You can change the [encoding](#encoding).

If the device doesn’t echo input (for example, a chess server, MUD or interactive SMTP, HTTP or Redis connection), ShellRS echoes locally. Edit the line with Backspace or Ctrl+U before pressing Enter to send it. Arrow keys are sent immediately. Characters may appear twice if the device echoes without announcing it.

## Serial hosts

Choose “Serial” under “Protocol” for a USB-to-serial cable, a development board’s debug port or the console port of a switch or router. Serial hosts don’t use a network address, port, authentication or connection method. They can’t serve as jump hosts or forward ports.

**Only one program can open a serial port at a time.** ShellRS also opens ports exclusively on macOS and Linux. On Linux, your user usually needs to be in the `dialout` group to open serial ports.

| Parameter | Setting |
| --- | --- |
| Serial port | Type a name or select a port from the list. Click “Look again” to refresh it. macOS lists only `/dev/cu.*`, Linux uses paths such as `/dev/ttyUSB0` and Windows uses names such as `COM3`. The name is the serial port if left empty. |
| Baud rate | Defaults to 115200. Select a common rate or enter a custom value. |
| Data bits, parity and stop bits | Defaults to 8N1. Choose 5–8 data bits, no parity, odd or even parity, and 1 or 2 stop bits. |
| Flow control | Off by default. Options include RTS/CTS and XON/XOFF. |

Mark and space parity, 1.5 stop bits and DSR/DTR flow control aren’t supported.

“Test connection” opens the port with the specified settings and closes it immediately. It checks only whether the local port opens. If it fails, check that the device exists, is free and allows access by your account.

A connection opens a terminal tab. If the USB cable comes loose, plug it back in and press Enter to reconnect in the same tab. Open a new tab after changing settings such as the baud rate. Hovering over it shows “device · 115200 8N1”. A serial host’s context menu has no “Open SFTP” and no “Copy IP”.

Transfer files with ZMODEM (`rz`, `sz`) or right-click and choose “Transfer files” to use [XMODEM and YMODEM](terminal.md#xmodem-and-ymodem-transfers) with boot loaders such as U-Boot. The external CLI can run commands in an open serial terminal with [`exec --terminal`](external-cli.md#running-commands).

ShellRS doesn’t support opening `telnet://` links from a bastion host, controlling DTR / RTS lines or using virtual serial ports created by tools such as socat on macOS. Pseudo-terminals can’t set a baud rate.
