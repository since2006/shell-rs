---
title: "Credentials"
description: "Share a login across hosts, choose a password, key or SSH agent, and check what changes when you replace a key or delete a credential."
sidebar:
  order: 40
---

Several hosts can share one credential. Click the key icon in the title bar to list credentials in the left sidebar. Each has a name, username and login method.

| Type | Required details | Login behavior |
| --- | --- | --- |
| Password | Username and password | Uses the saved password. If it’s missing or rejected, ShellRS prompts for one. |
| Key | Username, private key and optional passphrase | Uses only this key. Credentials referencing the same key file share its passphrase. |
| SSH Agent | Username | Uses only keys from the agent at `SSH_AUTH_SOCK` on macOS and Linux or the OpenSSH Authentication Agent service on Windows. |

## Creating a credential

1. Click “+” above the list, “New credential…” in an empty list or use the context menu on empty space.
2. Enter a name and username. Choose a login method and, for a key, a source below.
3. Save the credential. Under the host’s [authentication settings](hosts.md#authentication), select “Credential” and choose the saved entry.

Passwords and passphrases go into the system keychain. The database stores only the name, username, type and private key path.

## Private keys

**Check which hosts use this credential before replacing its key.** Pasting or generating a key again overwrites the managed file. Choosing another file or type, or deleting the credential, deletes the managed file and its passphrase after a warning. Existing connections stay open. ShellRS never changes or deletes your original key file.

| Private key source | What happens |
| --- | --- |
| Local file | Select the key file. ShellRS reads it once and copies it to `keys/` in the data folder. Select it again to pick up later changes. Older credentials that store only a path still use the original file. |
| Paste | Paste a private key in OpenSSH, PEM or PuTTY format. If you paste a public key or something unrecognizable, ShellRS says why. The passphrase field appears only when the private key is encrypted with one. |
| Generate | Select Ed25519 (default) or RSA 4096 to generate a key immediately. The credential name becomes its comment. An optional passphrase encrypts the key and is saved in the keychain. |

The empty list and the context menu on empty space also have “Generate key…”, which opens the same dialog with “Key · Generate” already chosen. A key credential’s context menu has “Copy public key”, for adding the public key to `~/.ssh/authorized_keys` on a server.

ShellRS saves private keys from all three sources in `keys/` in the data folder. Each file has a random name and is readable only by your account. When you edit a credential, “Local file” shows the path to the saved copy.

If you move the entire data folder, for example to another drive, credentials follow the keys to their new paths. The keychain identifies each passphrase by the key’s path, so you’ll need to enter it once more.

## Editing and deleting

Double-click a credential, select it and press Enter, or right-click and choose “Edit credential…”. The dialog lists the number of hosts using it. A username change affects only hosts without their own username. Only new tabs use the new settings.

**Deleting a credential removes its password from the keychain.** Hosts retain their usernames. Passwords and keys aren’t copied to the hosts. Existing connections stay open.

| Deleted credential | Next login |
| --- | --- |
| Password | “Password”. ShellRS asks for the password when connecting. |
| Key or SSH Agent | “No password” |

Right-click the credential and choose “Delete”. Review the affected host count and login methods before confirming.

## SSH Agent credentials

If the agent is unreachable, has no keys or offers no key the server accepts, ShellRS explains the failure without asking for a password.

Hosts set to “No password” try the same agent too, skip it silently if it can’t be reached, and go on to the default private keys (on Windows as well).

ShellRS doesn’t yet support creating credentials in the host dialog, sorting credentials, custom agent sockets, automatically installing public keys on hosts or exporting managed private keys.
