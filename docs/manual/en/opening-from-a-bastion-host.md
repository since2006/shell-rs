---
title: "Opening from a bastion host (external connections)"
description: "Configure ShellRS as an SSH or SFTP client for a bastion host. Check Xshell and WinSCP arguments, single-channel limits and one-time tokens."
sidebar:
  order: 80
---

In the local client for JumpServer or another bastion host, select the [ShellRS executable](#launching-shellrs) for SSH or SFTP. Pass Xshell or WinSCP arguments. An `ssh://` link opens a terminal. An `sftp://` link opens an SFTP tab.

**Passwords passed as arguments are visible in the local process list.** The examples use placeholders for usernames, passwords, addresses and tab names.

```sh
ShellRS ssh://user[:password]@address[:port]
ShellRS -url ssh://user[:password]@address[:port] -newtab tab-name
ShellRS -newtab tab-name session-file.xsh
ShellRS sftp://user[:password]@address[:port]
ShellRS /sessionname=tab-name sftp://user[:password]@address[:port]
ShellRS /ini=… user@address[:port] /rawsettings PasswordPlain=password
```

## Arguments and session files

Only `ssh://` and `sftp://` are supported, and the port defaults to 22. Option names are case-insensitive.

| Client | Argument | Handling |
| --- | --- | --- |
| Xshell | `-url` | Link |
| Xshell | `-newtab` | Tab name, defaulting to the address |
| Xshell | `-newwin` | Ignored. ShellRS uses one window. |
| WinSCP | `/sessionname=tab-name` or `-sessionname=` | Tab name |
| WinSCP | `/newinstance`, `/ini=nul`, etc. | Ignored |

**Special characters in links**

Use URL escapes such as `%40` for `@` in a username or password. A literal `@` is also allowed in usernames. Only the last `@` separates the address.

- Xshell-style `ssh://` links accept unescaped `/`, `?` and `#` in either field, as in `ssh://account@domain/target-address/root/client:password@bastion-host:port`.
- In WinSCP-style `sftp://` links, the first `/` starts a path. Encode a username’s `/` as `%2F`. ShellRS ignores the path and opens the remote home folder.

**WinSCP addresses without a scheme**

Bastion hosts such as NSFOCUS OSMS launch WinSCP with just `user@address:port` (which WinSCP opens with SFTP) and the password in `PasswordPlain=` after `/rawsettings`. ShellRS opens an SFTP tab for it too, using the username as it is, `#` included.

A password in the address takes precedence. Otherwise ShellRS decodes `PasswordPlain` if it’s Base64 that decodes to text (OSMS). Other values are used literally (WinSCP).

ShellRS ignores `/ini=`, `/hostkey=` and other `/rawsettings` values. Confirm the host key on first use. ShellRS remembers it.

**Xshell session files**

Bastion hosts such as NSFOCUS OSMS write the host to connect to into an Xshell session file (`.xsh`) and launch `ShellRS -newtab tab-name C:\…\session.xsh`. ShellRS reads the file immediately, so the bastion host can delete it afterwards. A link takes precedence over a file.

- Only SSH sessions are supported, with port 22 as the default. ShellRS reads the protocol, address, port, username (including `#`) and password. Terminal type and colors follow ShellRS settings.
- ShellRS reads OSMS passwords as Base64. It can’t read passwords encrypted by Xshell, so it prompts when the server requests one.

## External connections

Opening an external connection collapses the host list. Double-click the tab or press ⌘B (Ctrl+Shift+B on Windows and Linux) to restore it.

External connections stay out of the host list, Recent and the database. They expire when the last associated terminal or SFTP tab closes. “Duplicate session”, “Open SFTP” and “Reconnect” remain available. “Edit host…” is unavailable.

**Connection and authentication**

ShellRS keeps link passwords in memory for reconnects, outside the keychain. It prompts for missing passwords on request. Confirm the bastion host key on first use. ShellRS stores it in its own `known_hosts`.

Some bastion hosts support only [old algorithms](hosts.md#old-algorithms), such as NSFOCUS OSMS with aes128-cbc. **Permission stays on this computer by address and port, doesn’t sync and currently can’t be removed.** If needed, click “Allow and reconnect” on the first prompt. Later connections to that endpoint skip the prompt. This also applies to “Quick connect…”.

**Single-channel connections**

Some bastion hosts close a session if a second channel opens. ShellRS uses just one channel for external connections.

- SFTP already uses just one channel.
- Terminals skip OS detection and use the first character of the name as the badge. The sidebar offers Snippets and the AI assistant only. The assistant runs commands in the terminal and can’t read files.
- History, Files, tmux, Docker, Kubernetes, services, processes, network connections, system monitoring and GPU/NPU require extra channels and are unavailable.

## Launching ShellRS

| Platform | Executable | Notes |
| --- | --- | --- |
| Windows | `shellrs.exe` in the installation folder (default `%LOCALAPPDATA%\Programs\ShellRS\shellrs.exe`) or the portable folder. | Avoid the CLI copy on PATH, including the portable `bin` copy. |
| macOS | `/Applications/ShellRS.app/Contents/MacOS/shellrs` | Avoid `open -a ShellRS --args …`. macOS drops the arguments when ShellRS is already running. |
| Linux | The AppImage or `shellrs` in the portable folder. | Invoke the program directly. |

When ShellRS is already running, the link goes to the running ShellRS, its window comes to the front, and no second ShellRS starts. If the link has a problem (not `ssh://` or `sftp://`, no username or address, a wrong port), or the session file can’t be read or isn’t an SSH session, ShellRS shows a notification saying why.

## External CLI

Run `shellrs hosts list` to see external connections marked `"temporary": true` in JSON or “(not saved)” in the group column. Agents can use the same ID for commands and transfers while the tabs remain open. Closing them invalidates it. Reopening the same asset allocates a new ID.

Each command normally logs in again with the link’s credentials. A single-use token won’t work twice. Use [`shellrs exec --terminal`](external-cli.md#running-commands) to run commands in the existing terminal.
