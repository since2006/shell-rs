---
title: "SFTP"
description: "Browse and search folders, edit remote files, review transfers and resolve conflicts in the SFTP queue."
sidebar:
  order: 120
---

Right-click an SSH host or terminal tab and choose “Open SFTP”. Local files appear on the left and remote files on the right. Select files in the source pane, press F5 and check the [upload or download](#uploading-and-downloading) destination.

Each “Open SFTP” opens a separate tab so you can browse different folders on the same host. A new tab can reuse the [password entered in the original tab](hosts.md#authentication) when opened from a terminal or SFTP tab.

Each tab uses a separate SSH connection that requires only the SFTP subsystem. The server can run without a shell. **Closing the terminal keeps SFTP transfers running.** Files in the [right sidebar](right-sidebar.md) uses the terminal’s connection and closes with it.

## Toolbars

New tabs start with equal panes. Drag the divider to resize them. The split stays until you close the tab. Queue height persists across restarts. Change the local starting folder from your home folder in Settings › SFTP › Local folder › Default folder.

Each pane has two toolbar rows above the path. In a narrow pane, buttons disappear from right to left. Their commands remain available from context menus and [shortcuts](#shortcuts).

| Row | Control | Use |
| --- | --- | --- |
| First | Folder list | Jump to any level from the root to the current folder. Locally, you can also open Home, Desktop, Documents, Downloads and individual Windows drives. |
| First | Bookmarks | Open the “Open folder” dialog. Use the arrow to visit a bookmark or add or remove the current path. |
| First | Navigation | Go to the parent, root or home folder, refresh, go back or forward, or turn on [sync browsing](#sync-browsing). |
| First | Show hidden files | An open eye shows names starting with `.`. A crossed-out eye hides them. |
| First | Find files | [Search](#find-files) the remote side only. |
| Second | Transfer | Choose “Upload…”, “Upload and delete…” or “Choose files to upload…” locally, or “Download…” or “Download and delete…” remotely. |
| Second | File operations | Delete, rename, view properties or create a folder, file or remote symbolic link. |

Hidden files start hidden on both sides. Each side’s setting is saved across all SFTP tabs. The pane shows “N hidden” or displays hidden names in lighter text. Change color icons to monochrome in [Settings](settings.md#sftp).

## Path label

The path label shows the full current path, such as `/home/tester/`.

- Hover over a folder to highlight the path from the root. Click to open it.
- Long paths show the root and last few levels. Click `…` to open the last hidden level.
- Clicking the current folder, or double-clicking the empty space to the right of the path, opens the “Open folder” dialog.
- Right-click to navigate, refresh, bookmark or copy the path, or choose “Open folder or bookmark…”.

## Open folder or bookmark

Click Bookmarks or press ⌘O (Ctrl+O on Windows and Linux). On macOS, ⌘⇧G also works. The local database stores bookmarks per host and pane. Deleting a host removes its bookmarks.

**Bookmark changes take effect immediately.** “Cancel” and Esc close the dialog without undoing changes.

1. “Folder” is filled in with the current folder, already selected, so typing replaces it. `~` means the home folder, and relative paths start from the current folder. The local side also has “Browse…”.
2. Select a bookmark below the field. A matching path is preselected. Click a bookmark to fill in the field or double-click to open it.
3. Press Enter or click “Open”.

Click “Add” to save the entered path. Use “Up” and “Down” to reorder bookmarks. Click “Remove” or press Delete to remove a bookmark and select its neighbor.

**Check status and reconnect**

The status bar shows total and selected items. It shows “Connecting to SFTP…” while connecting or “Reading folder…” if loading takes over 0.3 seconds.

- When a folder can’t be read or the connection drops, the reason appears in red at the far bottom left of the window (where “Connected to” and the host’s name normally are). A dropped connection is noticed even while idle, without waiting for a refresh, as soon as the same host’s terminal would notice.
- Choose “Reconnect” from the tab’s context menu or the “…” menu on the tab bar. If that fails, check the [connection log](terminal.md#login-banner-and-connection-log).
- While disconnected, any action in the remote list (refreshing, opening a folder, deleting, uploading, downloading and so on) brings up a “Lost the SFTP connection to …” dialog that explains why and can “Reconnect” right away.

**Customize the file list**

The local pane shows Name, Size, Type and Modified. The remote pane shows Name, Size, Modified, Permissions and Owner. Times look like `2026/4/22 12:44:53`. Permissions look like `rwxr-xr-x`. The owner comes from the server’s `ls -l` line.

Click a column heading or its arrow to cycle through descending, ascending and name order. Folders always come first. Drag headings to reorder columns or adjust their widths. The sort, the order of the columns and any column widths you dragged stay when you open another folder or refresh.

Right-click “Size” to change the units for all SFTP tabs. ShellRS saves the format and always sorts by the actual byte count.

| Format | Example | Rule |
| --- | --- | --- |
| Kilobytes (KB), default | `4,008,960 KB` | Rounded up. Only empty files show 0. |
| Bytes | `4,105,175,040 B` | Exact byte count |
| Short | `3.8 GB` | B, KB, MB or GB depending on size |

**Symbolic links and Windows shortcuts**

A symbolic link to a folder shows as a folder with an arrow, and you can double-click it to go in. Local Windows shortcuts (`.lnk`) appear as files or folders with arrows.

- Double-click a folder shortcut to open the target and see its real path. Dropped files go into that folder. When the folder a shortcut points to is gone, double-clicking it says it can’t be found.
- Double-clicking, editing or previewing a file shortcut opens the target.
- Deleting, renaming, uploading and Properties act on the shortcut file itself.

## Sync browsing

Use sync browsing to navigate similar folder trees together. **It changes folder locations only. It never transfers files.**

Click the chain after Forward on either side or choose “Sync browsing” from the tab menu. The icon lights up when active. The setting defaults to off and is remembered per host. Assign “SFTP sync browsing” in Settings › Keyboard shortcuts.

| Action | Other pane |
| --- | --- |
| Double-click a subfolder | Opens the subfolder with the same name. |
| Go to parent or root, or select an ancestor in the path or folder list | Moves up the same number of levels. |
| Go back, forward or to a sibling folder | Moves up to the common ancestor and down the corresponding relative path. |
| Click Home folder | Each pane opens its own home folder. |
| Open a bookmark, enter a path, jump to Desktop or another drive, double-click a Windows shortcut or move to a folder sharing only the root | Stays put. Sync browsing continues from the new pair of locations. |

If a matching folder is missing, “Create folder” creates it along with any missing parents and opens it. “Turn off sync browsing” leaves both panes where they are.

When the other side can’t follow (it would have to go above its root, creating the folder fails, or the SFTP connection is down), sync browsing turns off and a notification says why.

## Selection and context menus

Only the Name cell represents an item. It turns gray on hover and highlights when selected. Other columns and the area below the list count as empty space.

| Action | Result |
| --- | --- |
| Click a name | Select just that item. Double-click to open it. |
| ⌘+click (Ctrl+click on Windows and Linux) | Toggle one item. |
| Shift+click | Select a range. |
| Click empty space | Clear the selection unless you hold ⌘ or Shift. |
| Drag beside names, in another column or below the list | Select rows in a box. Start dragging with ⌘ or Shift held to add to the current selection. Dragging to the top or bottom edge of the list scrolls it. |
| Drag a file name | Transfer the selection if the file is selected, otherwise just that file. |
| ↑, ↓, Home, End, PageUp, PageDown | Move the selection. Hold Shift to extend it. |
| Space or Insert | Toggle the current row. |
| ⌘A, Tab | Select all or switch panes, respectively. |

“Upload N items” or “Download N items” appears only over the opposite list. The pointer indicates when dropping is unavailable.

**Context menus depend on where you click**

- Right-clicking an unselected name selects it. Edit, preview, open with the default app or configured external editor, transfer, delete, rename or view properties. Remote items also support moving and following symbolic links.
- “Copy path” copies full paths and “Copy name” copies names, one per line. Right-click a folder to open it in a new terminal.
- Preview images, SVG and Markdown. The built-in editor can only preview images other than SVG. Double-click folders to open them.
- Right-click empty space to clear the selection. Navigate, refresh, toggle hidden files, search remotely, open the current folder in a terminal, bookmark it or create items.

**Unreadable remote names**

Remote names are read and written in the host’s [encoding](hosts.md#encoding). If an older system names its files in GBK or another encoding, choose it under “Encoding” in the host’s Advanced settings and reopen SFTP. You can then open, transfer, rename and delete those files as usual.

Names that don’t match the host’s encoding appear in lighter text with � for unreadable characters. You can only view these items. Double-click for details. Context menu commands are disabled. A folder holding such names opens as usual, but downloading or deleting the whole folder stops at them.

## Shortcuts

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Upload / Download (depending on the pane) | F5 | F5 |
| Paste to upload (remote) | ⌘V | Ctrl+V, Shift+Insert |
| Rename | F2 | F2 |
| New folder | F7 | F7 |
| Delete | F8, Delete, ⌘⌫ | F8, Delete |
| Properties | F9, ⌘I | F9 |
| Edit file | F4 | F4 |
| Refresh | ⌘R | Ctrl+R |
| Parent folder | Backspace, ⌘↑ | Backspace |
| Root folder | ⌘\ | Ctrl+\ |
| Home folder | ⌘⇧H | Ctrl+H |
| Back | ⌥←, ⌘[ | Alt+← |
| Forward | ⌥→, ⌘] | Alt+→ |
| Add path to bookmarks | ⌘D | Ctrl+D |
| Open folder / Edit file | Enter, ⌘↓ | Enter |
| Open folder or bookmark | ⌘O, ⌘⇧G | Ctrl+O |
| Show / hide hidden files (depending on the pane) | ⌘⇧. | Ctrl+Alt+H |
| Find files (remote) | ⌘F | Ctrl+F |

## Find files

Search is available on the remote side. **Searching from `/` includes `/proc` and can take a long time.** There’s no result limit. Start in the nearest parent folder. Hidden files and folders are searched only while the remote side shows hidden files.

1. Click the magnifying glass at the right end of the first remote toolbar row, right-click empty space and choose “Find files…”, or press ⌘F (Ctrl+F on Windows and Linux).
2. Enter a mask under “File name”. Masks match the entire name regardless of case. Separate multiple masks with semicolons or commas.
3. Check “Search in”. It defaults to the current remote folder. `~` is the home folder, and a relative path starts from the current folder.
4. Press Enter or click “Find”. You can click “Stop” at any time or continue browsing and transferring in the main window.

| Mask | Matches |
| --- | --- |
| `nginx.conf` | Exact file name |
| `*.log` | Files ending in `.log`. `*` matches any number of characters. |
| `?` | One character |
| `*.*` | All file names |
| `logs/` | Folders named logs. A trailing `/` searches for folders. |

WinSCP’s exclusions (`|`), paths, and size and time conditions aren’t supported. ShellRS reads up to four folders at a time and follows symbolic links to folders. Each real path is read once to avoid loops.

Results show name, folder, size and modification time as they arrive. The footer shows the current folder, then counts matches and skipped unreadable folders. Completed results sort by folder and name, folders first. Click a header or arrow to cycle through descending, ascending and folder order.

**Work with results**

As in the [file list](#selection-and-context-menus), select by name, use modifier keys or drag a box from empty space. Navigate with arrows and page keys, extend with Shift, toggle with Space or select all with ⌘A. Right-click an unselected name to select it alone. Right-click empty space to clear the selection and show only “Copy results”.

| Action | Scope | Result |
| --- | --- | --- |
| “Go to”, double-click or Enter | One result | Bring the main window forward, open the remote folder and select the result. |
| “Edit” (F4) | One file | Open the built-in editor. |
| “Download…” (F5) | Selection | Confirm the download in the main window. |
| “Delete” (F8, Delete, also ⌘⌫ on macOS) | Selection | Confirm in the search window. Deleted results, and what was found in a deleted folder, leave the list. |
| “Copy results” | All results | Copy full paths, one per line. |

The search window stays open behind the main window. Each SFTP tab has one search window. Reopening brings it forward and resets “Search in” to the current remote folder when idle.

Press Esc, ⌘W (Ctrl+W on Windows and Linux) or the close button to close the window and stop searching. The last “File name” is remembered. Closing the SFTP tab also closes its search window.

## File operations

**Remote deletion permanently removes the selected items and all folder contents.** Local items go to the Trash or Recycle Bin. Deleting a symbolic link removes the link alone. Check the selection before confirming.

When creating or renaming an item, enter a unique name other than `.` or `..`. Blank names aren’t allowed. Renaming never overwrites another item.

**Move remote items**

Choose “Move to…” to move items on the server under their existing names. Replace the current folder with an absolute path, a relative path or a path starting with `~`. Items can’t be moved to the folder they’re in, and a folder can’t be moved into itself.

If an item with the same name is already there, the move stops without replacing it, and the items before it have already moved. If the server refuses a move between disks (for example from `/home` to a disk mounted at `/data`), download the items and upload them to the destination.

**Remote symbolic links**

- Choose “New › Symbolic link…” and enter a name and target. That can be an absolute path or one relative to the link’s folder (such as `../shared/config`), and nothing has to be there yet. With an item selected, it points to that item’s full path to start with.
- Choose “Go to link target” to open the final folder or select the target file in its folder. A link whose target is gone doesn’t have this command. As with bookmarks, sync browsing doesn’t move the other side.

**Properties and permissions**

Properties shows location, size and modification time, plus owner and group for remote items. ShellRS skips symbolic links when changing permissions, owners and groups to protect the targets.

| Property | How to change it | Multiple items |
| --- | --- | --- |
| Permissions | Edit the 3×3 grid or octal value. They update together. | Differing bits stay unchanged unless explicitly set. |
| Remote owner and group | Type a name or numeric ID. The menu lists names in this folder. For other names, look up the ID with `id name` on the server. | Differing fields start blank. Leave a field blank to keep each item’s value. |

SFTP accepts numeric IDs only. ShellRS resolves names from the current listing. Usually only root can change owners. Other users can generally change the group to one they belong to.

**Recursive changes to owners or groups can’t be undone.** Check “Also apply to the files and subfolders inside” to apply permissions, owner and group recursively. Confirm owner or group changes when prompted. “Add execute permission to folders (X)” is checked by default to keep folders accessible.

Select the same owner again to apply it throughout the folder. ShellRS skips items that already have that owner.

## Opening a folder in a terminal

Right-click a folder and choose “Open in new terminal”. Right-click empty space to use the current folder.

- The local pane opens a new local terminal in that folder.
- The remote pane opens a new terminal for this host and logs in again. It can reuse the password entered in this SFTP tab. [Commands after login](hosts.md#commands-after-login) run before the terminal changes folders.
- The remote side of a Windows host doesn’t have it (its shells don’t take `cd -- '…'`).

Files in the [right sidebar](right-sidebar.md) changes folders in the current terminal.

## Editing files

The built-in editor opens local and remote text files up to 5 MB. Double-click a file, press Enter or F4 on a selection, or right-click and choose “Edit”. A file made with “New › File…” opens right away too.

Each file opens in one editor tab. Reopening switches to that tab. Drag tabs to split the view. The bottom left of the window shows the SFTP connection the file goes through (“Local file” for local files), and the bottom right the cursor position, the encoding and the line endings (such as “UTF-8 · LF” or “GBK · CRLF”). A dot on the tab means unsaved changes.

**Save and recover changes**

**Saving a remote file writes directly to the original over the same SFTP connection.** The owner, permissions and links stay intact. A disconnect during saving may leave a partial file on the server. Keep the editor open, reconnect and save again.

1. Edit the file. Find text with ⌘F (Ctrl+F on Windows and Linux) and replace it with ⌘⇧F (Ctrl+H).
2. Press ⌘S (Ctrl+S on Windows and Linux) or click “Save” above the tab. ShellRS checks size and modification time. If the file changed or disappeared, confirm “Overwrite” to proceed.
3. “Reload” reads the file again from the server or the disk, asking first if there are unsaved changes.

Choose “Save”, “Discard changes” or “Cancel” when closing an edited tab. You get one prompt when closing multiple tabs, closing the SFTP tab and its remote files, or quitting ShellRS. **On macOS, quitting from the Dock and logging out or shutting down don’t ask.**

**Encoding and line endings**

- UTF-8 files keep their BOM if present. ShellRS detects other encodings from the contents, including GBK, GB18030, Big5, Shift_JIS, EUC-KR and windows-1252. It treats GB2312 as GBK.
- Saving preserves the original encoding and unchanged bytes. Short files can be misidentified. If a character can’t be encoded, ShellRS identifies it and leaves the file untouched. Replace or remove it and save again.
- CRLF and mixed line endings are preserved. Pasted text follows the destination file, so pasting from Windows into an LF script keeps LF.

**Syntax highlighting**

The editor shows line numbers and highlights files by name. It recognizes Shell, YAML, TOML, JSON, Python, JavaScript, HTML, CSS, Markdown, SQL, PHP, Go, Lua, Makefile, Diff, XML (with `.xsd`, `.xsl` and `.svg`), `.properties`, INI (with `.cfg`, `.cnf`, systemd unit files and yum’s `.repo`) and nginx configuration. Other files open as plain text.

Only `nginx.conf`, `.conf` files in an nginx folder and sites in `sites-available` and `sites-enabled` use nginx highlighting. Other `.conf` files open as plain text. In Makefiles and files indented with tabs, the Tab key types a tab character.

**When a file won’t open**

Double-click a binary file (such as a Word, Excel or PDF file), a file with an unrecognized encoding or a local file larger than 5 MB to open it in the default app. If you choose “Edit” for any of these, double-click a remote file larger than 5 MB or open a file that can’t be saved without data loss, ShellRS stops and explains why. For remote files, use “Download…”.

## Opening files in other apps

**Every save in another app automatically uploads changes to a remote file.** Local files open in place.

| Context menu | When to use it |
| --- | --- |
| Open with default app | Use the system app for the file type, such as an image viewer, Word or WPS. When no app opens that kind of file, Windows shows its own “Open with” to choose one, and other platforms say why. |
| Edit in external editor | First set an app such as VS Code, Notepad++ or Sublime Text in Settings › SFTP › Opening files › External editor. |

ShellRS opens a local copy of each remote file, with no size limit. Slow copies show an opening status below the list. Each file has a separate folder readable only by your account. Change the system default in Settings › SFTP › Opening files › Temporary folder.

After each save, ShellRS waits a second or two for the local write to finish, then writes in place over the SFTP tab’s connection or the terminal connection for files opened from the sidebar. This preserves the owner, permissions and links. “Uploaded” appears briefly at the top right.

| Situation | What happens |
| --- | --- |
| Server file changed or deleted since opening or last upload | Confirm “Overwrite” or click “Cancel” to skip this upload. The next save prompts again. |
| Disconnected when saving | Changes upload on reconnect. |
| Upload failed | Check the reason. Reconnect or save again to retry. |
| Reopening the same file | ShellRS fetches a fresh copy unless local changes are pending. In that case it opens the local copy. |

When ShellRS is in the background, system notifications report disconnections, failed writes and server changes. Click to return to the SFTP tab or terminal. Successful uploads appear only in the window.

**Closing the associated SFTP tab or terminal stops uploads and deletes local copies.** If changes are pending, ShellRS asks before closing or quitting.

## Preview

Previews read the saved local or remote file. Unsaved edits are excluded.

| Type | Limit | How to open |
| --- | --- | --- |
| PNG, JPG, GIF, WebP, BMP, ICO, TIFF | 20 MB | Double-click or right-click and choose “Preview”. |
| SVG | 20 MB | Right-click and choose “Preview”. Double-click to edit. |
| Markdown | 5 MB, same encoding rules as the editor | Right-click and choose “Preview”. Double-click to edit. |

Scroll, select and copy formatted Markdown. Click a link to open it in the browser. “Edit” opens or focuses the editor.

The preview shows pixel dimensions, file size and scale. “Fit to window” centers images and scales down large ones while preserving proportions. When the image is larger than the preview area, you can scroll in every direction, and zooming keeps the point in the middle of the view in place.

- Use “Zoom in” and “Zoom out” or ⌘= and ⌘- (Ctrl on Windows and Linux) for steps from 10% to 800%. Hold ⌘ or Ctrl while scrolling to zoom smoothly.
- “Actual size” (⌘0) shows one pixel per point. “Fit to window” (⌘9) restores the full view. Double-click to switch between them.

Click “Download…” to confirm a remote download. Press Esc, click the top-right close button or click “Close” to leave the preview.

## Uploading and downloading

**Confirmation fixes the source, endpoints and destination.** Drop on a folder row to target that folder or elsewhere in the pane to target its current folder. Every method asks for confirmation.

1. Select files or folders in the source pane and press F5, or use a method below.
2. The confirmation says how many items of which kinds (such as “Upload 2 files to …”), shows the source folder once, and lists each item on its own line, with the full path on hover.
3. Check or edit the destination folder. For downloads, click “Browse…” to choose a local folder. Confirm to add the batch to [Transfers](#transfers).

| Direction | Other ways to start |
| --- | --- |
| Upload | Click “Upload…” or “Choose files to upload…”, or drag names from the local pane or Finder to the remote list. The file picker accepts folders on macOS and files only on Windows and Linux. |
| Paste to upload | Copy files or folders in Finder, File Explorer or an IDE. In the remote pane, press ⌘V (Ctrl+V or Shift+Insert on Windows and Linux) or right-click empty space and choose “Paste” to upload to the current folder. |
| Download | Click “Download…” or drag remote names to the local pane. |

**Deleting the source after a transfer**

Choose “Download and delete…” or “Upload and delete…” from the button’s drop-down or the context menu, or check the option in the confirmation. Ordinary uploads, downloads and drags don’t delete anything by default.

- Downloads: each source file on the server is deleted once it has been downloaded, and folders left empty go last. **Files on the server are deleted permanently.**
- Uploads: when the whole batch is done, the local source files move to the Trash or Recycle Bin. A folder moves as a whole if everything in it was uploaded.
- Skipped and failed files stay, along with the folders they’re in. So do files that changed during the transfer, such as a log still being written to. The details say so.

**Download destination**

Downloads go to the local side’s current folder by default. When you change the folder in the confirmation (with “Browse…” or by typing) and start the download, ShellRS remembers it and offers it for the next download, in new tabs and after a restart too.

- Once you go to another folder on the local side, that tab’s downloads follow the local side again.
- Items dragged to the local list always go to the folder you drop them on.
- If the remembered folder no longer exists, the local side’s folder is used.

**Transfers and conflicts**

Each SFTP tab runs one batch at a time. Uploads and downloads share a connection and login. While a transfer runs, you can start more uploads or downloads, and each new batch waits in Transfers and starts automatically when the one before it ends. Other SFTP tabs, hosts and terminals stay usable.

Settings › SFTP › Transfers › Maximum concurrent transfers controls the number of files transferred in parallel within a batch. The default is 3. Files inside a folder wait for that folder to be created.

- Recursive transfers include empty folders. Symbolic links are recreated as links, not followed. Transfers are binary by default, and regular files keep their modification time.
- New items get the destination side’s default permissions, and overwriting keeps the destination’s existing basic permissions. Owners, ACLs and extended attributes aren’t copied.
- Folders with the same name merge. For conflicting files or links, overwrite, skip or cancel. You can apply your choice to remaining conflicts in the batch. ShellRS never automatically deletes a folder to resolve a type conflict.
- On an error, you can retry, skip or cancel, and the summary at the end lists what succeeded, what was skipped and what failed.

## Transfers

The queue appears below the panes during transfers and collapses when you clear all finished batches. Drag to adjust its height. Resizing the window changes the panes and keeps the queue height. Files in the right sidebar remembers a separate height.

Batches appear in start order. The list scrolls to each new batch. Each row shows direction, source, destination, amount transferred (in “Size” units), time left, recent speed and progress. The source shows a single item’s path or the containing folder for multiple items.

**Track progress**

Check the queue header or SFTP tab title, or hover over the tab icon. Each run starts with the first batch after the queue goes idle. Earlier failures no longer count.

| Status | Meaning |
| --- | --- |
| Transferring | A batch is running or queued. |
| Stopped | A batch is stopped or waiting for reconnection. |
| Transfer complete or Partially failed | All batches in this run have ended. Viewing the tab clears its result. The header keeps it until you clear finished batches or start another run. |

The Progress column shows Waiting, Scanning, a percentage, Waiting for an answer, reconnect details, Stopped, Done, N items failed or Removed.

Below the batch progress bar, active files appear longest running first. Each finished file gives way to the next. A one-file batch needs only the overall bar. Click the arrow at the start of a row to expand the batch’s results item by item (Done, Skipped, or Failed with the reason), newest first.

**Handle stopped batches**

A stopped batch blocks the queue until you resume it, discard its partial transfer or remove it from the queue.

| Action | Result |
| --- | --- |
| Stop | Pause the current batch. |
| Resume | Continue the stopped batch. |
| Remove from queue | Remove selected waiting, finished or stopped batches. Removing it from the queue doesn’t delete its resume record, so transferring the same files again still asks whether to resume. |
| Discard partial transfer | Remove temporary files and progress. Review [resuming and replacing](resuming-and-replacing.md#interrupted-transfers) first. |
| Clear finished | Remove finished batches. |

The queue lasts until the SFTP tab closes. ShellRS asks before closing a tab with unfinished transfers.
