---
title: "Sync"
description: "Sync hosts, credentials and keys through a folder, WebDAV or S3. Join another device, replace a sync password or turn off sync without losing local data."
sidebar:
  order: 50
---

Use “Settings › Cloud sync” to share hosts, groups, credentials, port forwards, snippets, remote SFTP bookmarks and AI model services across devices through a folder, WebDAV or S3.

**Sync includes passwords and private keys.** It covers host, proxy and credential passwords, private key passphrases, OTP secrets, private keys in `keys/` and model service API keys. ShellRS encrypts these locally before writing them. Sync requires a system keychain.

## Setting up sync

**A forgotten sync password can’t be recovered.** Keep it safe for new devices. If you lose it, turn sync off and start again in another folder.

**Choosing a location**

Choose a method in “Settings › Cloud sync”. If a device already syncs through WebDAV or S3, you can use the setup code below.

| Option | Prepare | Enter or select |
| --- | --- | --- |
| “Choose folder…” | A shared drive or a folder synced by iCloud Drive, Dropbox or OneDrive. | Select a folder accessible or synced on all computers. |
| “Connect WebDAV…” | A WebDAV server such as Jianguoyun, Nextcloud or Synology. Generate an app password under Jianguoyun’s “Account › Security” or Nextcloud’s “Settings › Security”. | Enter the folder URL, username and password. ShellRS creates the folder if missing, for example `https://dav.jianguoyun.com/dav/ShellRS`. |
| “Connect S3…” | Create a bucket on AWS S3, Cloudflare R2, MinIO, Backblaze B2, Alibaba Cloud OSS, Tencent Cloud COS or another compatible service. Grant the key read and write access to that bucket. | Enter the endpoint, region, bucket, folder and access key. Region defaults to `us-east-1`. Use `auto` for R2 and “Path-style addresses” for MinIO and other self-hosted services. |

When a WebDAV or S3 address uses https, this computer’s system has to trust the server’s certificate. “Test connection” writes a small file there, reads it back and deletes it, to see that sync can read and write.

Only the system keychain stores your WebDAV password or S3 secret access key. If the service rejects it, sync pauses until you sign in again. Update it under “WebDAV login” or “S3 access key”.

**Creating or joining a sync**

- For a new location, set a sync password of at least 12 characters or click “Generate password”.
- For an existing sync, enter its password. Joining merges both sets of data and deletes neither. There’s no duplicate host preview on first join.

**Joining with a setup code**

The setup code holds the sync location and its login (the WebDAV password or the S3 secret access key), encrypted with the sync password. Keep the code private. Folder sync has no code because paths vary by computer.

1. On a connected computer, choose “Settings › Cloud sync › Show setup code…”. Generating a code requires network access to the sync location.
2. Click “Copy setup code”. On another computer, choose “Settings › Cloud sync › Enter setup code…” and paste it. On a phone, scan the QR code.
3. Enter the sync password on the new device to join.

After changing the sync password, generate a new code. The new password can’t open earlier codes. If both a code and its original password leak, change the sync password and replace the WebDAV password or S3 key at the provider.

**Troubleshooting HTTPS certificates**

If you see “This computer doesn’t trust the server’s certificate”, check the name on the certificate against the address. An IP connection requires a certificate for that IP.

A NAS such as Synology may use a self-signed certificate. Obtain a trusted certificate from a provider such as Let’s Encrypt, or verify the source before trusting the certificate locally.

- On macOS, select “Always Trust” in Keychain Access. Certificates must be valid for at most 825 days and specify server authentication, or macOS may report “not standards compliant”.
- On Windows, import it into “Trusted Root Certification Authorities”.
- On Linux, add it to the system CA folder.

**HTTP sends the WebDAV login password in clear text.** Even though the sync data itself is encrypted, consider HTTP only on a trusted local network.

## Timing and scope

ShellRS doesn’t poll on a timer. Click “Sync now” at any time or wait for an automatic sync.

| Trigger | Timing |
| --- | --- |
| Enable sync or start ShellRS | Immediately |
| Bring the window forward | At most once a minute |
| Change data | After 5 seconds without further changes |
| Quit ShellRS | Before quitting if recent changes haven’t synced yet, waiting up to 3 seconds |

The later edit wins if two computers change the same record. Check “Settings › Cloud sync” for status and errors. Issues requiring confirmation also trigger notifications.

The following stay on this computer.

- Serial hosts, quick and external connections, local bookmarks and local terminals in Projects.
- A host’s system, the tool its right sidebar shows, its Follow and Sync browsing switches, whether a group is expanded and whether a forward starts with ShellRS stay on this computer too.
- AI assistant conversations and all settings, including enablement, default model, approval and execution mode.
- Private keys referenced only by path in older versions. Select the file again under [Credentials](credentials.md#private-keys) to sync it.

## Encryption and devices

Each device writes one encrypted file. The sync password unlocks the keys and is never saved. Keys stay in the system keychain. If the keychain is locked or unreadable, that round leaves all passwords intact.

“Other devices” lists the devices in the same folder, their system and version, and when they last synced.

- **Remove a device.** Choosing “Remove…” deletes its file from the sync location. That device is asked whether to rejoin at its next sync.
- **Lost a device?** Remove it, then change the sync password. The new data key protects all subsequent data even if the old password is known.
- **Changing the sync password** also replaces the data key. Your other devices ask for the new password when they next sync, and go on syncing once it’s entered, with nothing to merge again.

If a round would delete at least 10 records and more than half the total, ShellRS pauses and shows a notification and a message in Settings. Confirm to delete. “Cancel” leaves sync paused. If another device resets sync or removes this computer, enter the password or rejoin as prompted.

## Turning sync off

Turning off sync leaves local data intact. It clears local sync keys, WebDAV or S3 secrets and sync state. You can also choose to delete this device’s file at the sync location.
