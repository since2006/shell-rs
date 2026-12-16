---
title: "Quick connect"
description: "Open an SSH, Telnet or serial terminal without saving a host. Check when ShellRS forgets the connection and its password."
sidebar:
  order: 20
---

Use “Quick connect” for a one-time direct connection. To save a host or use jump hosts, click “+” above the [host list](hosts.md), use its context menu or press ⌘N (Ctrl+Shift+N on Windows and Linux).

1. Click the lightning bolt at the top right of the title bar.
2. Choose a protocol and fill in the fields below. A blank name defaults to the address or serial device. Group, connection method and notes are unavailable.
3. Optionally click “Test connection”. Click “Connect” to open a terminal tab.

| Protocol | Connection details |
| --- | --- |
| SSH | Enter the address and port. Choose “Password”, “[Credential](credentials.md)” (uses the saved login) or “No password”. |
| Telnet | Enter the address, port and automatic login details. |
| Serial | Choose the device and line settings to open the port directly. |

**Passwords entered here stay in memory.** ShellRS reuses them when reconnecting and never saves them to the keychain. With SSH “Password” left blank, ShellRS prompts if the server asks. “No password” never prompts for a password.

The usual tools for the protocol remain available. For SSH you can duplicate the session, open SFTP, reconnect and use the right sidebar. The tab menu omits “Edit host…”.

The connection stays out of the host list, Recent and the database. While any of its terminal or SFTP tabs remain open, the [external CLI](external-cli.md) lists its ID in `shellrs hosts list` with `"temporary": true` in JSON or “(not saved)” in the group column. Closing the last tab removes the connection.
