---
title: "Port forwarding"
description: "Choose a local, remote or dynamic forward. Configure the listening address and destination, start the rule and handle dropped connections."
sidebar:
  order: 30
---

Click the port forwarding icon in the title bar to list rules in the left sidebar. Each rule needs a saved SSH host.

Each forward has its own SSH connection. Closing terminal or SFTP tabs or choosing “Disconnect” on the host leaves it running. Check the forwarding list for its status. The host’s connection indicator excludes forwards.

## Forwarding types

Start with the side where the application connects. The entrance listens for connections, the SSH tunnel carries them to the exit and the exit connects to the destination.

| Type | Entrance (listens) | Exit | Use |
| --- | --- | --- | --- |
| Local (`ssh -L`) | This computer | Server | Reach a service on the server’s side from this computer, such as connecting a local client to a database that only the server can reach |
| Remote (`ssh -R`) | Server | This computer | Let the server’s side reach a service on this computer, such as showing someone a site you’re developing locally, or receiving webhooks |
| Dynamic (`ssh -D`) | This computer (SOCKS proxy) | Server | Use the server as a proxy, with the destination chosen by the app, such as browsing the web through the server |

## Creating a forward

**The listening address defaults to `127.0.0.1`.** A non-loopback address may let other devices use the forward. Check [who can connect](#socks-and-listening-addresses) before changing it.

1. Click “+” above the list and choose a type at the top of the dialog.
2. In “Via host”, choose the saved host labeled “SSH server” in the diagram.
3. Enter the listening address and port. For local or remote forwarding, specify a destination address and port as well.
4. Check the summary. For example, a connection to 127.0.0.1:8080 here might reach db.internal:3306 from the SSH server. The moving dot follows the tunnel to the destination and starts at the new entrance when you switch types.
5. Click “Create” to save the rule. This leaves it stopped. Select “Start when ShellRS opens” to run it on launch.

If you omit the name, the list shows a summary such as `8080 → db.internal:3306`, `9000 ← localhost:3000` or `SOCKS 1080`.

## Running a forward

Click the button at the end of a row, double-click the row or select it and press Enter to start or stop a rule. The row shows the status, active connection count or reason it stopped.

ShellRS uses the host settings, keychain password and its own host trust records. The host key or password prompt identifies the rule. Canceling stops that forward.

| Status | What to do |
| --- | --- |
| One connection failed | When a single connection can’t be forwarded (for example, the server can’t reach the destination), only that row says so, and the forward keeps running. |
| Reconnecting | ShellRS tries up to three times, waiting 1, 3 and 10 seconds. The local port stays open but new connections close immediately. |
| Password or host key required | Automatic retries never prompt. Check the reason the rule stopped, then start it manually. |
| All three attempts failed | The forward stops and ShellRS sends a notification. |

## Editing and deleting

Right-click a rule to edit or delete it. Changes to a running rule take effect as follows.

- Changing the type, host, listener or destination restarts the forward immediately.
- Changing only the name or automatic startup leaves it running.
- Changes to the host’s address, authentication, credential or jumps apply the next time the forward starts.

**Deleting a host or its group also deletes the rules that use that host.** Check the count before confirming. ShellRS stops active forwards before removing them.

## SOCKS and listening addresses

Dynamic forwarding supports SOCKS5 (no authentication, `CONNECT`, IPv4, domain names and IPv6) and SOCKS4 / 4a. The server resolves domain names.

The dialog warns when you specify a non-loopback address.

- Other devices on the same network may be able to use local and dynamic forwards.
- For remote forwarding, the server needs `GatewayPorts clientspecified` or `yes` in `sshd_config` to accept connections from other machines. With the default `no`, the forward runs without errors but listens only on the server’s `127.0.0.1`, as with `ssh -R`.

Ports below 1024 need administrator rights (root, on the server). Port 0 (letting the system pick a port) isn’t supported.

Rule ordering and managing forwards from the external CLI are unavailable. The system’s reduced motion setting doesn’t disable the diagram animation.
