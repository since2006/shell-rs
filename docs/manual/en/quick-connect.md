---
title: "Quick connect"
description: "“Quick connect…” at the top right of the title bar connects to a host without saving it, for machines you log in to only once."
sidebar:
  order: 20
---

“Quick connect…” at the top right of the title bar connects to a host without saving it, for machines you log in to only once. As for a new host, the dialog asks for the address, port and authentication (Password, Credential or No password); there are no Group, Connection or Notes fields, and the name is optional (the address is used instead). You can “Test connection” first. With “Telnet” as the protocol, enter the address, port and automatic login (the password stays in memory); with “Serial”, enter a serial port and its line to open it directly. “Connect” opens a terminal tab:

- **Fully featured**: “Duplicate session”, “Open SFTP”, “Reconnect” and all the right sidebar tools work. The connection is direct.
- **Not saved**: it stays out of the host list, the start page’s Recent list and the database, and is gone once its terminal and SFTP tabs are all closed. Its tab menu has no “Edit host…”.
- **Password in memory only**: the password you enter doesn’t go into the keychain and is reused when reconnecting; if you left it empty and the server wants a password, you’re asked. With “Credential”, the password or private key saved in the credential is used.
- The external CLI’s `shellrs hosts list` lists it too (`"temporary": true` in the JSON, “(not saved)” in the table’s group column), and you can use its ID while its tabs are open.

Hosts you want to keep are created with “+” at the top of the host list, the context menu, or ⌘N (Ctrl+Shift+N on Windows and Linux).
