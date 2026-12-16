---
title: "External CLI"
description: "Install and enable the shellrs CLI, run commands, transfer files, manage hosts and credentials, and diagnose errors or use JSON with PowerShell."
sidebar:
  order: 70
---

Use `shellrs` with Codex, Claude Code, OpenCode or another agent to run commands, transfer and sync files and manage saved hosts and credentials. MacOS, Linux and Windows are supported.

Keep ShellRS running. The CLI sends requests over local interprocess communication. ShellRS connects with saved settings and the keychain. The CLI never reads passwords, private keys or the database directly.

## Enabling and installing

**Enabling the CLI lets any program running under your account use saved hosts, change hosts and credentials, and enter commands in open remote terminals with `exec --terminal`, even after switching to root.** There are no separate switches for these permissions.

1. Turn on “Enable external CLI” under “Settings › External CLI”. By default ShellRS listens but rejects requests and tells you to enable access.
2. Under “Command”, click “Install” to put `shellrs` on PATH. On Windows, reopen terminals and agents.
3. Optionally install the skill under “Agent Skills” into `~/.agents/skills` or the skills folder for Codex, Claude Code, OpenCode or WorkBuddy. “Update” appears if the installed content differs. “Copy skills” copies the whole skill to the clipboard.
4. Run `shellrs hosts list`. The CLI never prompts. Connect in ShellRS first to confirm the host key and save any required password or passphrase.

| System | Installation and updates |
| --- | --- |
| macOS | Creates a link at `/usr/local/bin/shellrs`. If the folder isn’t writable, macOS asks for authorization. |
| Linux | Links `~/.local/bin/shellrs` to the application. A portable installation targets that copy’s `shellrs`. Reinstall after moving it. |
| Windows installer | ShellRS copies the console program `shellrs-cli.exe` next to `shellrs.exe` to `%LOCALAPPDATA%\ShellRS\bin\shellrs.exe` and adds the folder to your PATH. No administrator rights are required. |
| Windows portable | The CLI runs from `bin\shellrs.exe` in the portable folder. Its `bin` goes on PATH. Reinstall after moving it or changing the drive letter. The first copy on PATH takes precedence. |

On Windows, ShellRS refreshes the CLI copy on startup after an update, even when the copy is in use. If this fails, click “Update”. “Remove” deletes the copy and takes the folder off the PATH. On macOS and Linux, “Remove” deletes only a link that points to shellrs. Other files with the same name stay in place.

**Local communication**

- On macOS and Linux the socket is `cli.sock` in the data folder. If its path exceeds the system limit, ShellRS uses `$XDG_RUNTIME_DIR` and names the socket after a hash of the data folder. Only the current user can read and write the socket, and ShellRS also checks the identity of the user connecting.
- Windows uses `\\.\pipe\shellrs-cli-<hash of the data folder>`. On Windows, the pipe likewise admits only the current user and only local connections, and before sending a request the command checks that the pipe belongs to the current user (or an administrator), so nobody else can grab a pipe with the same name.

## Command overview

Run `shellrs --help` for full usage. **Uploads and downloads overwrite existing files. `sync --delete` removes remote items. Host and credential deletion require no confirmation.** Check the targets and scope before proceeding.

```sh
shellrs hosts list [-q <keyword>] [--json]     # list hosts; JSON when the output isn't a terminal
shellrs hosts show <ID> [--json]               # one host's full settings
shellrs exec <ID> "<command>"                  # or --stdin to read the command from stdin
shellrs exec --json                            # read {"host", "command"} from stdin, print JSON
shellrs exec <ID> --terminal "<command>"       # run in a terminal already open in ShellRS; see below
shellrs upload <ID> <local-path> <remote-path>
shellrs download <ID> <remote-path> <local-path>
shellrs sync <ID> <local-folder> <remote-folder> [--delete]
shellrs hosts create | update <ID> | delete <ID>
shellrs credentials list | show <ID> | create | update <ID> | delete <ID>
```

For hosts, `<ID>` is the 16-character `id` from `shellrs hosts list` or “Copy ID”. Open [quick connections](quick-connect.md) and [external connections](opening-from-a-bastion-host.md) appear with `"temporary": true`. A credential’s ID is a 16-character random string, shown by `credentials list`.

## Running commands

`exec` opens a new connection each time and disconnects when it’s done. Remote commands have no stdin. The CLI returns the remote exit code, or 128 plus the signal number if terminated by a signal.

**Check the terminal’s current user, folder and machine first.** `exec --terminal` sends Ctrl+C, interrupts the running program and discards unsubmitted input. Execution uses the current environment even after `su`, `sudo -i` or nested `ssh`.

Use `exec --terminal` for a single-login bastion host or set `"terminal": true` with `exec --json`. This is the only execution mode for serial hosts. Log in to a Linux shell first. U-Boot, switch consoles and login prompts aren’t supported.

1. ShellRS uses the terminal the right sidebar follows if it belongs to the host. Otherwise it uses that host’s most recently connected terminal.
2. After Ctrl+C, a probe and the command appear on two lines followed by the output. Both lines start with a space. Bash records them unless `ignorespace` is set.
3. Output is piped without terminal colors or a pager. stderr merges into stdout. The command gets no stdin, and a program that asks for a password waits in the terminal. The `--json` result adds `context` with `user`, `host`, `cwd`, `shell` and `interp`.

There’s no time limit once execution starts. If the CLI exits early, for example on an agent timeout, the terminal command receives Ctrl+C.

| Error | What to check |
| --- | --- |
| `no_terminal` | Open and connect the target terminal. |
| `unsupported_shell` | Only bash, dash and busybox ash on Linux are supported. |
| `too_long` | Split the encoded line at 4000 bytes for bash or dash and 1000 bytes for busybox. |
| `terminal_busy` | The command didn’t run. Check for vim, less, top, tmux or another full-screen program, a previous `--terminal` command or a ZMODEM, XMODEM or YMODEM transfer. |

`terminal_busy` also means the shell didn’t respond within 5 seconds or didn’t start the command within 15 seconds. Programs such as python or mysql may ignore Ctrl+C. Filtering or review on a bastion host can delay execution. On start timeout ShellRS sends Ctrl+C again. A shell waiting at a `read -s` without a prompt, or in the command mode of vi editing, can’t be recognized, and the command fails saying the shell didn’t answer.

## Transferring and syncing files

**Uploads, downloads and sync overwrite destination files that need updating.** New files keep executable permissions. Upload and download use the same recursive transfers, `.filepart` files and reconnection logic as [SFTP](resuming-and-replacing.md).

`upload` and `download` follow scp rules. An existing destination folder keeps the source name. Otherwise specify the full destination path under an existing parent. `~` means the login folder.

`sync` copies local folder contents to the remote folder only. The remote destination cannot be a file or `/`. A missing folder is created if its parent exists. Files with the same size and modification time and links with unchanged targets count as “unchanged” and are skipped.

**`--delete` first deletes remote items missing locally or of a different type.** It doesn’t follow links, touch in-progress `.filepart` or `.shellrs-….backup` files, or clean up folders unreadable locally. Failed deletions count as failures.

## Managing hosts and credentials

`hosts` and `credentials` manage the saved hosts and credentials. Quick connections and external connections can be shown with `show`, but not changed or deleted.

**Verify the ID before deleting.** Neither command asks for confirmation.

- `hosts delete` also deletes the host’s forwarding rules. Open tabs remain open. `--force` is accepted but has no effect. Hosts that jump through it are left with a “Deleted host” hop.
- `credentials delete` switches affected hosts to their own login settings. See [Editing and deleting credentials](credentials.md#editing-and-deleting).

`create` and `update` read a JSON object from stdin (`update` changes only the fields given). See the field lists in `shellrs hosts create --help` and `shellrs credentials create --help`. What `show --json` prints can be edited and passed straight back to `update`. Validation and error messages match the dialogs.

ShellRS applies changes one at a time. A request that hasn’t started within 10 seconds is withdrawn. Once started, the CLI waits for completion.

**Host fields**

| Fields | Values and behavior |
| --- | --- |
| `name`, `host`, `port`, `user`, `notes` | Name, address, port (SSH default 22), username (default root) and notes. If you change the address, port or user without giving a password, the saved password moves along, as in the dialog. |
| `group` | A path such as `Production/Databases`. Missing levels are created. Duplicate paths cause an error. |
| `auth`, `credential`, `password` | Choose `password`, `credential` or `no_password`. Supply a credential ID or password as needed. |
| `route` | Direct, jump hosts by ID or HTTP / SOCKS5 proxy. Only other saved SSH hosts can be jumps. Proxy commands are read-only in `hosts show`. Omit `route` in `update` to keep one. |
| `protocol` | `ssh` (default), `serial` or `telnet`. A `serial` or `telnet` object alone selects that protocol. |

**Serial hosts** use `serial` in place of `host`, `port`, `user`, `auth`, `credential`, `password` and `route`. `serial` has `device` (required to create), `baud`, `data_bits`, `parity` (`none` / `odd` / `even`), `stop_bits` and `flow_control` (`none` / `rts_cts` / `xon_xoff`). Only `exec --terminal` works. Plain `exec`, `upload`, `download` and `sync` return `not_ssh`.

**Telnet hosts** default to `port` 23. `user` may be empty. `auth` controls automatic login. Use `password` for direct credentials, `credential` for a password credential or `no_password` to disable automatic login (default). Providing `user` or `password` without `auth` enables it.

`telnet` has the two prompts, `user_prompt` and `password_prompt` (`null` or empty for the usual ones), and `telnet` alone makes a Telnet host. A Telnet host can’t be a jump host, and `exec` (`--terminal` too), `upload`, `download` and `sync` fail on it with `not_ssh` too.

**Changing protocols.** `update` preserves the name, group and notes. Switching between SSH and Telnet also retains the address, route and non-default port. Other fields take the new protocol’s defaults unless specified in the same request. Switching to serial requires `serial.device`. An SSH host that other hosts use as a jump host, or that port forwards go via, stays SSH.

**Credential fields**

Set `name`, `kind` (`password`, `key` or `agent`), `user`, `password` and `passphrase` as needed. Use `key_path` for a local file or `private_key` for full key text. Like “Paste”, the latter stores the key in `keys/` in the data folder.

Passwords, passphrases and private keys are write-only. They go into the system keychain or `keys/`. No command prints them. `show` reports only whether they’re saved, omitting even the path to managed keys.

## Errors and exit codes

On failure, the command prints `shellrs: [code] message` to stderr and exits with 255. When a transfer finishes but some items failed, the exit code is 1. See [Running commands](#running-commands) for the remote exit status.

| Code | What to check |
| --- | --- |
| `not_running`, `not_enabled` | Start ShellRS and enable the external CLI. |
| `host_not_found`, `credential_not_found` | List hosts or credentials again and check the ID. |
| `host_key_unknown`, `missing_credential` | Connect once in ShellRS, verify the host key and save any missing password or passphrase. |
| `host_key_changed` | Verify the server identity before trusting the new key. |
| `connect_failed`, `transfer_failed` | Check the reason given for the connection or transfer failure. |
| `bad_request` | Check arguments and JSON fields. |
| `save_failed` | Changes took effect but some database or keychain writes failed. Check the current state before retrying. |
| `version_mismatch` | Check for different versions or an older ShellRS that doesn’t recognize the command. Update as needed. |
| `no_terminal`, `terminal_busy`, `unsupported_shell`, `too_long` | Only for `exec --terminal`. See [Running commands](#running-commands). |

## JSON output and PowerShell

`exec --json` reads `{"host": "<ID>", "command": "<command>"}` from stdin and, once the command ends, prints `{"exit_code", "stdout", "stderr"}`, or `{"error": {"code", "message"}}` on an error, with the same exit codes as without `--json`.

The output uses ASCII only. Non-ASCII characters are escaped as `\uXXXX`, and output that isn’t UTF-8 becomes U+FFFD. The command doesn’t go through the local shell’s quoting, and the console code page can’t garble the output, which suits Windows PowerShell and agents that need to read stdout and stderr separately.

In Windows PowerShell, prefer `exec --json` for running commands (`@{ host = '<ID>'; command = '…' } | ConvertTo-Json -Compress | shellrs exec --json`).

To watch the output while the command runs (long builds, lots of logs), pass the command as a here-string through `--stdin` instead (`@'…'@ | shellrs exec <ID> --stdin`), and, as for `list`, `upload` and `download`, first run `$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new()`, or Chinese and other non-ASCII text turns into question marks or garbage. Place the here-string contents on separate lines between its delimiters.

Any BOM at the start of the command text is removed and CRLF becomes LF, so the remote shell sees no stray carriage returns.
