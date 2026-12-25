---
title: "Resuming and replacing"
description: "Check which transfers can resume, how uploads and downloads replace files and what to do after a disconnect or a source change."
sidebar:
  order: 130
---

For [SFTP transfers](sftp.md#uploading-and-downloading), the size of each file determines whether it can resume. **Before resuming an upload, check that the source is still the same version.** ShellRS checks the remote temporary file’s length without reading its contents back.

| File size | Upload | Download |
| --- | --- | --- |
| Under 100 KB | Write directly to the destination. Restart from the beginning after interruption. | Write to `.filepart` without keeping progress. |
| 100 KB or larger | Resume from `<destination file name>.filepart`. | Resume from the local `<destination file name>.filepart` if the source hasn’t changed. |

**Uploading small files**

ShellRS creates the file exclusively. If it exists, ShellRS asks before rewriting it in place and preserves its permissions. The modification time is set as the file is closed. A file that fails partway is deleted, and one cut off by a dropped connection is sent again whole after reconnecting. Files that can’t be rewritten in place, including read-only files, use the replacement procedure below.

**Uploading large files and replacing existing files**

For files of 100 KB or more, ShellRS limits the number of outstanding writes. After all writes are acknowledged and the file closes successfully, it sets the modification time by path and preserves the original permissions on overwrite.

**Remote replacement isn’t atomic.** The destination is briefly missing between two renames. ShellRS follows this sequence when replacing a file.

1. Move the old file to `.shellrs-<UUID>.backup`.
2. Rename the completed temporary file to the destination name.
3. Delete the backup.

If the rename reply is lost, ShellRS checks the managed temporary path, stage, type and size. If it can’t determine the outcome safely, it keeps the recovery files and explains why.

Some bastion hosts reject SFTP extensions or attempts to set attributes on open files and may close the session. Like WinSCP, ShellRS avoids both, including `fsync@openssh.com` and `posix-rename@openssh.com`.

**Upload resume records**

ShellRS writes versioned JSON atomically to `upload-resume/` in the data folder. Records contain no passwords, passphrases or private keys and require no database schema changes. A record ties together the endpoint, host fingerprint, source, destination and safe-replace stage. When resuming, ShellRS skips as many bytes in the local file as the remote `.filepart` contains.

## Downloads

ShellRS sets the local temporary file’s modification time to match the remote file and runs fsync for files of 100 KB or more. Renaming within the same file system replaces the destination atomically.

Concurrent read requests may come back out of order or short, but the temporary file is written strictly in order, because resuming trusts only its length.

Records in `download-resume/` identify the endpoint, host fingerprint, remote source, size, modification time and local destination. **If the remote file changes, you must restart the download or skip it.**

## Interrupted transfers

| Situation | How to continue |
| --- | --- |
| Network failure | On network failures, each batch reconnects automatically up to three times, after 1, 3 and 10 seconds. Reconnecting uses the original connection settings, so editing the host doesn’t change the destination of a transfer in progress. |
| Three failed attempts | Click “Resume” in the [transfer queue](sftp.md#transfers) to continue the stopped batch and reset the retry count. |
| Authentication failure, changed host key or cancellation | Handle the cause manually. There’s no automatic retry. |
| Restarting ShellRS | Select the same source and destination to get a resume prompt. Nothing resumes automatically. |

ShellRS keeps resume records when you cancel, close a tab, disconnect or quit. Closing a tab during a transfer requires confirmation.

**“Discard partial transfer” deletes managed temporary files and incomplete small files.** Use it only on a stopped batch. ShellRS keeps uncertain recovery backups and reports why. Items published successfully have their records and backups cleaned up automatically.

## File names

Remote file names are converted using the host’s [encoding](hosts.md#encoding). A name that can’t be turned back into its original bytes is reported as an error and isn’t transferred, to avoid acting on the wrong path. Resume records are kept per encoding, so after you change “Encoding”, transfers don’t continue from records made under the old one. Symbolic links use OpenSSH’s SFTP v3 argument order.

To sync folders, use `shellrs sync` in the [external CLI](external-cli.md#transferring-and-syncing-files). SFTP tabs don’t yet support folder sync, a foreground progress dialog, queue reordering, filtering, a folder tree or saving the Dock layout.
