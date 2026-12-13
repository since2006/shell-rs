---
title: "SFTP"
description: "Open a host’s “SFTP” tab to browse local and remote folders."
sidebar:
  order: 120
---

Open a host’s “SFTP” tab to browse local and remote folders. As with terminals, each “Open SFTP” opens a new tab, so one host can have several, each with its own connection, each showing its own folders. It works like WinSCP’s Commander interface. One opened from a terminal tab or another SFTP tab doesn’t ask again for a password typed in that tab (see [Hosts](hosts.md#authentication)). SFTP uses a separate SSH connection that asks only for the SFTP subsystem, so the server doesn’t need to provide a shell; closing the terminal doesn’t stop transfers. The right sidebar’s Files is different: it uses the terminal’s own connection and closes with the terminal (see “Right sidebar”).

## Toolbars

Each pane has two rows of toolbar, with the path label below them. When a pane is too narrow, buttons hide whole, from right to left, rather than wrapping (their commands are still in the context menus and shortcuts). A new SFTP tab splits evenly between the local and remote sides; wherever you drag the divider between the sides, it stays there until the tab closes, even when you switch to another tab and back. Once you drag the transfer queue’s height, every queue that appears after it opens at that height, also after a restart. The local side opens in your home folder, or in the one set in Settings › SFTP › Local folder › Default folder:

- First row (navigation):
  - The folder list: lists every level from the root to the current folder, plus Home, Desktop, Documents and Downloads on the local side, and on Windows every drive (such as “C: Local disk” and “D: Local disk”); choose one to go there.
  - Bookmarks: the button opens the “Open folder” dialog (see below); the drop-down arrow next to it lists this host’s bookmarks for this side, which you click to go there, and can also add or remove the current path. Bookmarks are saved in the local database and deleted along with the host.
  - Parent folder, Root folder, Home folder, Refresh, Back, Forward, Sync browsing (see “Sync browsing” below).
  - Show / hide hidden files: files and folders whose names start with `.`. An open eye means they’re shown, a crossed-out eye that they’re hidden. Local and remote each have their own switch, independent of each other; each side’s choice applies to every SFTP tab and is saved in the settings; both are hidden by default. While they’re hidden, the bottom of the pane says “N hidden”; while they’re shown, hidden files’ text is lighter. The file lists’ icons are in color by default, as in WinSCP; for monochrome ones like the rest of the interface, see Settings › SFTP.
  - Find files (remote side only): see “Find files” below.
- Second row (files):
  - “Download…” on the remote side and “Upload…” on the local side, whose drop-down also has “Choose files to upload…”.
  - Delete, Rename…, Properties…, New (Folder… / File…, plus Symbolic link… on the remote side).

## Path label

Works like WinSCP’s path label:

- It shows the full path of the current folder, such as `/home/tester/`.
- Every level can be clicked: hovering highlights the path from the root to that level, and clicking goes there.
- When the path doesn’t fit, the root and the last few levels stay, and the middle folds into `…`; clicking `…` goes to the last folded level.
- Clicking the current folder, or double-clicking the empty space to the right of the path, opens the “Open folder” dialog.
- Context menu: Go to, Refresh, Add path to bookmarks, Copy path, Open folder or bookmark….

## Open folder or bookmark

Works like WinSCP’s Open directory dialog. Open it from the path label, the bookmarks button, ⌘O (Ctrl+O on Windows and Linux; also ⌘⇧G on macOS) or the path label’s context menu:

- “Folder” is filled in with the current folder, already selected, so typing replaces it. `~` means the home folder, and relative paths start from the current folder. The local side also has “Browse…”.
- Below are this host’s bookmarks for this side. A bookmark that matches the folder is selected; clicking a bookmark puts it in the folder field, and double-clicking opens it directly.
- “Add” adds the folder to the bookmarks, “Remove” (or Delete in the list) removes the selected bookmark and selects the one next to it, and “Up” and “Down” change the order.
- Bookmark changes are saved at once and aren’t undone by “Cancel”, the same as in WinSCP.
- Enter or “Open” goes to the folder; Esc or “Cancel” closes the dialog.

The status bar below the list normally shows the number of items and how many are selected; while connecting, or when reading a folder takes longer than 0.3 seconds, it shows “Connecting to SFTP…” or “Reading folder…”. When a folder can’t be read or the connection drops, the reason appears in red at the far bottom left of the window (where “Connected to” and the host’s name normally are). A dropped connection is noticed even while idle, without waiting for a refresh, as soon as the same host’s terminal would notice. To reconnect, use “Reconnect” in the tab’s context menu or in the “…” menu at the right of the tab bar; when it won’t connect, “Connection log” there lists each step of the connection (see [Login banner and connection log](terminal.md#login-banner-and-connection-log)). While disconnected, any action in the remote list (refreshing, opening a folder, deleting, uploading, downloading and so on) brings up a “Lost the SFTP connection to …” dialog that explains why and can “Reconnect” right away. None of this makes the list move.

The columns are the same as in WinSCP: Name, Size, Type and Modified on the local side; Name, Size, Modified, Permissions and Owner on the remote side. Click a column header (or the arrow at its right) to sort by that column: descending, then ascending, then back to by name; folders always come before files. Drag a column header before or after another to reorder the columns; the whole column moves, with its header, its contents and its sort. The sort, the order of the columns and any column widths you dragged stay when you open another folder or refresh.

- Sizes are shown in KB by default (`4,008,960 KB`, rounded up; only empty files are 0 KB), as in WinSCP. Right-click the “Size” column header to switch to “Bytes” (`4,105,175,040 B`), “Kilobytes (KB)” or “Short (B, KB, MB, GB)”, which uses B, KB, MB or GB depending on the size, such as `3.8 GB`; the choice applies to every SFTP tab and is saved in the settings. Sorting by size always uses the exact number of bytes.
- Times look like `2026/4/22 12:44:53`.
- Permissions look like `rwxr-xr-x`.
- The owner comes from the server’s `ls -l` line.
- A symbolic link to a folder shows as a folder with an arrow, and you can double-click it to go in.
- On this computer’s side, Windows shortcuts (`.lnk`) count as links, as in File Explorer: one to a folder shows as a folder with an arrow; double-clicking it goes into that folder (the path bar shows the folder’s real path), and files dropped on it go into that folder. One to a file shows as a file with an arrow, and double-clicking, editing and previewing open that file. When the folder a shortcut points to is gone, double-clicking it says it can’t be found. Deleting, renaming, uploading and Properties act on the shortcut file itself.

## Sync browsing

Works like WinSCP’s synchronized browsing: while it’s on, when one side changes folder, the other side makes the same move, so you can go through two matching trees together.

- The switch is after Forward in both sides’ navigation toolbars (a chain link), lit while it’s on; the SFTP tab’s context menu has “Sync browsing” too. It’s remembered for the host: if it was on last time, the host’s next SFTP tab starts with it on. It’s off by default. There’s no shortcut by default; you can give “SFTP sync browsing” one in Settings › Keyboard shortcuts.
- Moves the other side follows: double-clicking into a folder, Parent folder, Root folder, Back, Forward, and clicking a folder above the current one in the path label or the folder list. Into a subfolder, the other side goes into the one of the same name; up some levels, it goes up as many; to a folder beside this one, it goes up to where the two meet and down again.
- Home folder sends each side to its own home folder.
- Moves it doesn’t follow: opening a bookmark, typing a folder in “Open folder or bookmark”, the other places in the folder list (such as Desktop, Downloads or another drive), double-clicking a Windows shortcut, and a move to a folder that shares nothing but the root with the last one. Only this side moves; sync browsing stays on, and later moves count from the two new places.
- When the other side has no matching folder, you’re asked whether to create it: “Create folder” makes it there, with any missing folders above it, and goes in; “Turn off sync browsing” leaves both sides where they are.
- When the other side can’t follow (it would have to go above its root, creating the folder fails, or the SFTP connection is down), sync browsing turns off and a notification says why.

## Selection and context menus

- As in WinSCP with “Full row select” turned off, the “Name” cell is the item: on hover only the name cell turns gray; clicks, double-clicks and right-clicks all act on the name cell; and a selected item’s whole name cell is highlighted. The row’s other columns and the area below the list count as empty space.
- Mouse: click a name cell to select it (deselecting everything else), ⌘-click (Ctrl-click on Windows and Linux) to add or remove items, Shift-click to select a range, double-click to open. Clicking empty space deselects everything (unless ⌘ or Shift is held).
- Box selection: press and drag in the empty space to the right of the names, in the size, type, time and other columns, or below the list to draw a selection box; the rows inside it are selected. Start dragging with ⌘ or Shift held to add to the current selection. Dragging to the top or bottom edge of the list scrolls it. Dragging a file name is what drags files to the other side for transfer: pressing on an unselected file name selects only it (deselecting everything else), and only it is dragged; pressing on a selected file name drags everything selected. While dragging, “Upload N items” or “Download N items” appears only over the other side’s list; over your own list or anywhere else it can’t be dropped, the pointer shows that it isn’t allowed.
- Keyboard: ↑↓, Home, End, PageUp and PageDown move, with Shift to extend the selection; Space or Insert toggles the current row; ⌘A selects all; Tab switches to the other side.
- Right-clicking an unselected name cell selects it first; right-clicking empty space clears the selection and opens the empty-space menu.
  - The menu on file names: Edit (for files; images, SVG and Markdown also have Preview, and images other than SVG have only Preview), Edit in external editor (when an external editor is set), Open with default app (see “Opening files in other apps” below), Upload… / Download…, Copy path (the full paths of the selected items, one per line), Copy name (only the names, one per line), Open in new terminal (on a folder; see “Opening a folder in a terminal” below), Delete, Rename…, Move to… (remote), Properties…. A remote symbolic link also has Go to link target, after the open commands. Double-clicking a folder goes into it, so the menu has no “Open”.
  - The empty-space menu: Go to (Parent folder / Root folder / Home folder / Back / Forward), Refresh, Show hidden files (checked means this side shows them), Find files… (remote), Open in new terminal (the current folder), Add path to bookmarks, New (plus Symbolic link… on the remote side).
- Items whose names on the server aren’t UTF-8 (such as Chinese names an old system gave in GBK) are still listed: characters that can’t be read show as �, in lighter text. For now they can only be seen, not opened, transferred, renamed or deleted: double-clicking one says why, and the commands in the context menu are unavailable. A folder holding such names opens as usual, but downloading or deleting the whole folder stops at them.

## Shortcuts

| Command | Shortcut |
|---|---|
| Upload / Download (depending on the pane) | F5 |
| Rename | F2 |
| New folder | F7 |
| Delete | F8, Delete; also ⌘⌫ on macOS |
| Properties | F9; also ⌘I on macOS |
| Edit file | F4 |
| Refresh | ⌘R / Ctrl+R |
| Parent folder | Backspace; also ⌘↑ on macOS |
| Root folder | ⌘\ / Ctrl+\ |
| Home folder | ⌘⇧H on macOS, Ctrl+H on Windows and Linux |
| Back / Forward | ⌥← / ⌥→; also ⌘[ / ⌘] on macOS |
| Add path to bookmarks | ⌘D / Ctrl+D |
| Open folder / Edit file | Enter; also ⌘↓ on macOS |
| Open folder or bookmark | ⌘O / Ctrl+O; also ⌘⇧G on macOS |
| Show / hide hidden files (depending on the pane) | ⌘⇧. on macOS, Ctrl+Alt+H on Windows and Linux |
| Find files (remote) | ⌘F / Ctrl+F |

## Find files

As WinSCP’s Find Files, on the remote side only: click the magnifying glass at the right end of the first toolbar row, choose “Find files…” in the empty-space menu, or press ⌘F (Ctrl+F on Windows and Linux). It’s a window of its own that, as in WinSCP, doesn’t block the main one: you can browse and transfer while it searches, and switch between the two windows. Each SFTP tab has at most one; opening it again brings it to the front (when it isn’t searching, “Search in” becomes the remote pane’s current folder), and it closes with its SFTP tab.

- “File name”: file masks as in WinSCP. Separate several with semicolons (or commas); case doesn’t matter, and a mask must match the whole name: `*` stands for any characters and `?` for one, such as `*.log` or `nginx.conf` (`*.*` means every name). A mask finds files; one ending in `/` finds folders, such as `logs/`. WinSCP’s exclusions (`|`), paths, and size and time conditions aren’t supported.
- “Search in”: the remote pane’s current folder when the dialog opens. `~` is the home folder, and a relative path starts from the current folder.
- Press Return or “Find” to start; while searching, the button is “Stop”. Every folder below is read (four at a time), and the files and folders found are listed as they come, with their name, folder, size and modification time, then sorted by folder and name once the search is over. Below the list is the folder being searched, then how many were found; folders that can’t be read are skipped, and counted.
- As in WinSCP, symbolic links to folders are followed; each folder (by its real path) is read once, so a link back up the tree doesn’t go on forever. No folder is skipped and there’s no limit on results: a search from `/` reads `/proc` too and can take long, and you can “Stop” it any time. Hidden files and folders are searched only while the remote side shows hidden files.
- Results sort and select as the main window’s file lists do: click a column title (or the arrow beside it) to sort by that column descending, then ascending, then by folder again, folders always ahead of files; click to select one, ⌘-click (Ctrl-click on Windows and Linux) to add or remove one, Shift-click to select a range; ↑↓, Home, End, PageUp and PageDown move, with Shift to extend, Space toggles the current row, and ⌘A selects all. As in the main window, too, the “Name” cell is the result: the row’s other columns and the space below the list are empty space, where a click clears the selection and a drag draws a rectangle that selects the rows it covers (starting with ⌘ or Shift held adds them to the selection).
- “Go to” (or a double-click, or Return) brings the main window to the front, and the remote pane goes to the result’s folder and selects it; “Edit” (F4) opens the file in the editor. These two act on one result. “Download…” (F5) asks the usual download question in the main window, and “Delete” (F8, Delete; also ⌘⌫ on macOS) deletes once confirmed in the Find files window; both act on every selected result. Deleted results, and what was found in a deleted folder, leave the list. The Find files window stays open behind, ready for the next result. “Copy results” copies the full paths of all results, one per line.
- The context menu has the same commands: right-clicking a result’s name selects it alone unless it’s selected already, and offers Go to, Edit, Download…, Delete and Copy results; right-clicking empty space clears the selection and offers Copy results.
- Escape, ⌘W (Ctrl+W on Windows and Linux) or the window’s close button closes it and stops a search under way; the next time, “File name” starts with the last one searched for.

## File operations

- Deleting asks first, saying what will be deleted and what happens:
  - Local items move to the Trash (the Recycle Bin on Windows).
  - Remote items are deleted permanently, a folder together with everything in it.
  - Deleting a symbolic link deletes only the link itself.
- Renaming and creating:
  - The name is checked against the current list: it can’t be empty, can’t be `.` or `..`, and can’t be the same as an existing item’s.
  - Renaming never overwrites an existing item.
- Move to… (remote): moves the selected items to another folder on the server, keeping their names. The folder starts as the current one; type an absolute path, a path relative to the current folder, or one starting with `~` (the home folder). If an item with the same name is already there, the move stops without replacing it, and the items before it have already moved. Items can’t be moved to the folder they’re in, and a folder can’t be moved into itself. The server only changes where the items are, so it refuses a move to another disk (say from `/home` to a second disk mounted at `/data`); download and upload them instead.
- Symbolic links (remote):
  - “New › Symbolic link…”: enter the link’s name and where it points. That can be an absolute path or one relative to the link’s folder (such as `../shared/config`), and nothing has to be there yet. With an item selected, it points to that item’s full path to start with.
  - “Go to link target”: a link to a folder takes you into the folder it really points to; a link to a file takes you to that file’s folder with the file selected. When links point to further links, you go straight to the final place. A link whose target is gone doesn’t have this command. As with bookmarks, sync browsing doesn’t move the other side.
- Properties:
  - Shows the location, size and modification time, plus the owner and group for remote items.
  - Permissions are edited with a 3×3 grid of checkboxes and an octal number, kept in sync.
  - With several items selected, permission bits that differ between them stay as they are unless you change them.
  - Remote items’ owner and group can be changed too: type a name or a numeric ID, or pick from the menu at the end of the field, which lists the names that appear in this folder. SFTP knows only numeric IDs, so a name can only be matched through the folder’s list (as in WinSCP); for a name that doesn’t appear there, type its numeric ID (`id name` on the server shows it). With several items selected, a field where they differ starts empty, and left empty each item keeps its own; changing only the group keeps each owner, and the other way round. Usually only root can change the owner, and other users can only change the group to one they belong to; otherwise the server refuses with a permission error.
  - When folders are included, the change can be applied recursively (“Also apply to the files and subfolders inside”, permissions, owner and group alike); a recursive change checks “Add execute permission to folders (X)” by default, so the folders can still be opened. A recursive change of owner or group asks first, as it can’t be undone. To give back the files inside a folder that have another owner, pick the same name in the menu again; items that already have it aren’t touched.
  - Symbolic links are left out of permission, owner and group changes (changing one would change what it points to).

## Opening a folder in a terminal

- An SFTP tab’s context menus have “Open in new terminal”, like WinSCP’s “Open in PuTTY”:
  - Remote side: opens a new terminal tab for the host, which goes to the folder once logged in (the folder you right-clicked, or the current folder from empty space). It logs in again; passwords you typed for this SFTP tab aren’t asked again, as with “Duplicate session”. If the host has “Commands after login”, they run first.
  - This computer’s side: opens a new local terminal that starts in the folder.
- The remote side of a Windows host doesn’t have it (its shells don’t take `cd -- '…'`).
- The right sidebar’s Files sits next to its terminal and opens no new one; see “Files” in [Right sidebar](right-sidebar.md).

## Editing files

Text files can be edited right in ShellRS, remote and local alike (like WinSCP’s internal editor):

- Opening: double-click a file, select it and press Enter or F4, or right-click it and choose “Edit”. A file made with “New › File…” opens right away too. Files open in an editor tab in the center area, which can be dragged into a split like terminals and SFTP; each file has only one tab, and opening it again switches to that tab.
- The editor has line numbers, find and replace (⌘F / Ctrl+F; replace ⌘⇧F / Ctrl+H), and coloring by file name for Shell, YAML, TOML, JSON, Python, JavaScript, HTML, CSS, Markdown, SQL, PHP, Go, Lua, Makefile, Diff, XML (with `.xsd`, `.xsl` and `.svg`), `.properties`, INI (with `.cfg`, `.cnf`, systemd unit files and yum’s `.repo`) and nginx configuration; other files are plain text. `.conf` is no one format: only `nginx.conf`, the `.conf` files in an nginx folder and the sites in `sites-available` and `sites-enabled` are colored as nginx, and other `.conf` files are plain text. In Makefiles and files indented with tabs, the Tab key types a tab character.
- Saving: ⌘S / Ctrl+S or “Save” above the tab. A remote file is written straight back to the original file (in place) over the connection of the SFTP tab that opened it, so its owner, permissions and the links pointing to it stay the same. Before saving, ShellRS checks the file’s size and modification time: if someone else changed or deleted it after you opened it, you’re asked whether to “Overwrite” first, rather than having it overwritten silently. If the connection drops partway through writing, the file on the server may be only partly written; the editor still has your text, so reconnect and save again.
- “Reload” reads the file again from the server or the disk, asking first if there are unsaved changes.
- A dot on the tab means unsaved changes. Closing such a tab asks whether to “Save”, “Discard changes” or “Cancel”; closing several tabs at once, closing an SFTP tab (which also closes the remote files it opened) or quitting ShellRS with unsaved files asks once first. On macOS, quitting from the Dock and logging out or shutting down don’t ask.
- The bottom left of the window shows the SFTP connection the file goes through (“Local file” for local files), and the bottom right the cursor position, the encoding and the line endings (such as “UTF-8 · LF” or “GBK · CRLF”).
- Encodings: UTF-8 opens with or without a BOM, and the BOM is kept on save. For a file that isn’t UTF-8, the encoding is told from its contents (GBK, GB18030, Big5, Shift_JIS, EUC-KR, Western European windows-1252 and others; GB2312 counts as GBK), and the file opens and saves in it; what you didn’t change is saved byte for byte as it was. A character the encoding can’t hold (such as an emoji typed into a GBK file) isn’t written: saving says which one it is and leaves the file as it was, so delete or replace it and save again. Telling the encoding is a guess from the contents, so a very short file may now and then show garbled, but saving won’t damage it.
- Line endings: CRLF line endings are kept on save, and pasted text takes the file’s line endings, so CRLF from the Windows clipboard doesn’t end up in an LF script; a file whose line endings were mixed already is saved as it is.
- Limits: only text files of 5 MB or less open. Double-clicking a binary file (such as a Word, Excel or PDF file), a file whose encoding can’t be told, or a larger local file opens it with this computer’s default app instead (see the next section). Opening them with “Edit” (F4, the context menu), double-clicking a larger remote file, and files that wouldn’t save back exactly as they were are refused with the reason; remote ones can be downloaded with “Download…” instead.

## Opening files in other apps

Files can also be opened with other apps on this computer, like WinSCP’s Open and external editors:

- “Open with default app”: choose it in a file’s context menu to open the file with the app the system uses for its kind, as a double-click in Finder or File Explorer does: an image in the image viewer, a Word document in Word or WPS. Double-clicking a file the editor can’t open (see “Limits” in the previous section) does the same. When no app opens that kind of file, Windows shows its own “Open with” to choose one, and other platforms say why.
- “Edit in external editor”: once an app is set in Settings › SFTP › Opening files › External editor (such as VS Code, Notepad++ or Sublime Text), a file’s context menu has this command, which opens the file with that app.
- A local file opens where it is; from then on it’s the app’s.
- A remote file is copied to a temporary folder on this computer first (the system’s temporary folder unless you choose another in Settings › SFTP › Opening files › Temporary folder; a folder of its own for each file, readable by your account alone), and the copy is opened, however large; while a slow copy runs, the status line under the list says it’s opening. From then on, each time you save in the app, ShellRS waits for the copy to be written (a second or two) and writes it back over the original file on the server, through this SFTP tab’s connection (or the terminal’s own, for a file opened from the right sidebar’s Files), in place as the editor does, so its owner, permissions and the links pointing to it stay the same; “Uploaded” shows at the top right of the window for a few seconds, with nothing to confirm. Before writing, the file on the server is checked the same way: if someone else changed or deleted it after you opened it or last uploaded it, you’re asked whether to “Overwrite” first; “Cancel” skips this save, and the next save asks again. A save made while the connection is down is uploaded when you reconnect; a write that fails says why and is tried again when you reconnect or save again. While ShellRS isn’t in front (you’re in that app), a dropped connection, a failed write and a file changed on the server are also told in a system notification, which brings you back to this SFTP tab when clicked (or to the terminal, for a file opened from Files); an upload that went through is told in the window only.
- Opening the same remote file again copies it from the server afresh when every change to the copy has been uploaded; with changes not uploaded yet, the copy opens as it is, so they aren’t lost.
- Copies go with the SFTP tab: after it closes, saves are no longer uploaded and the copies on this computer are deleted. With changes not uploaded yet, closing the tab and quitting ShellRS ask first. The right sidebar’s Files has these two commands too, and its copies go with the terminal: closing the terminal deletes them, and asks first the same way.

## Preview

Images (PNG, JPG, GIF, WebP, SVG, BMP, ICO, TIFF) and Markdown can be previewed, remote and local alike:

- Opening: double-click an image. Markdown and SVG are text, so double-clicking them opens the editor; to preview them, choose “Preview” in the context menu.
- The preview is a dialog that covers most of the window; Esc, the close button at the top right or the “Close” button closes it. Markdown is shown formatted: you can scroll, select and copy, and click links to open them in the browser.
- Images start at “Fit to window”: scaled down in proportion until they fit (small images aren’t enlarged) and centered, with the size in pixels, the file size and the current scale above. The “Zoom in” and “Zoom out” buttons (or ⌘= / ⌘-, Ctrl on Windows and Linux) step through 10%–800%, and scrolling the wheel or trackpad with ⌘ (Ctrl) held zooms smoothly; “Actual size” (⌘0) shows one image pixel per point, and “Fit to window” (⌘9) goes back to the size that fits; double-click the image to switch between the two. When the image is larger than the preview area, you can scroll in every direction, and zooming keeps the point in the middle of the view in place.
- At the bottom, “Download…” downloads a remote file to this computer (opening the download confirmation), and for Markdown, “Edit” opens the editor (or switches to it if it’s already open).
- The preview shows the file on the server or the disk; changes not yet saved in the editor don’t appear in it.
- Limits: images up to 20 MB, Markdown up to 5 MB, in the encodings the editor opens; larger files are refused with the reason, and remote ones can be downloaded with “Download…” instead.

## Uploading and downloading

- Ways to start:
  - Upload: “Upload…”, F5 in the local list, “Choose files to upload…”, dragging local items by their file names to the remote list, or dragging files from Finder to the remote list. Files and folders copied in Finder, File Explorer or an IDE upload to the current folder too: press ⌘V in the remote list (Ctrl+V or Shift+Insert on Windows and Linux), or right-click empty space and choose “Paste”. The dialog of “Choose files to upload…” also takes folders on macOS; on Windows and Linux it takes only files.
  - Download: “Download…”, F5 in the remote list, or dragging remote items by their file names to the local list.
  - Dropping on a folder’s row puts the items in that folder; dropping anywhere else puts them in the current folder.
- Every way shows a confirmation where you can change the destination folder; for downloads, “Browse…” chooses a folder on this computer. The confirmation says how many items of which kinds (such as “Upload 2 files to …”), shows the source folder once, and lists each item on its own line, with the full path on hover.
- Downloads go to the local side’s current folder by default. When you change the folder in the confirmation (with “Browse…” or by typing) and start the download, ShellRS remembers it and offers it for the next download, in new tabs and after a restart too. Once you go to another folder on the local side, that tab’s downloads follow the local side again. Items dragged to the local list always go to the folder you drop them on. If the remembered folder no longer exists, the local side’s folder is used.
- Once confirmed, the source, endpoints and destination are fixed. Each SFTP tab runs one batch at a time (uploads and downloads share it), moving as many of its files at once as “Settings › SFTP › Maximum concurrent transfers” says (3 by default), with the items inside a folder waiting until the folder has been created. This works like WinSCP’s parallel transfers, except that all of them go over this tab’s one connection, with no second login. While a transfer runs, you can start more uploads or downloads, and each new batch waits in Transfers and starts automatically when the one before it ends. Other SFTP tabs, hosts and terminals stay usable.
- Recursive transfers include empty folders. Symbolic links are recreated as links, not followed. Transfers are binary by default, and regular files keep their modification time.
- New items get the destination side’s default permissions, and overwriting keeps the destination’s existing basic permissions. Owners, ACLs and extended attributes aren’t copied.
- Folders with the same name are merged. When a file or link conflicts, you’re asked whether to overwrite, skip or cancel, and can apply the answer to the rest of the batch’s conflicts; a folder conflicting with something that isn’t a folder is never deleted automatically.
- On an error, you can retry, skip or cancel, and the summary at the end lists what succeeded, what was skipped and what failed.

## Transfers

Works like WinSCP’s queue panel: it appears below the two panes when there are transfers, and collapses once all finished batches are cleared. Its height can be dragged and is remembered (the right sidebar’s Files keeps its own); when the window grows or shrinks, the queue keeps its height and the panes change instead.

- One row per batch: Direction (upload / download), Source (the item’s path for a single item, the folder they’re in for several), Destination, Transferred (in the same units as the “Size” column), Time (time left), Speed (over the last few seconds) and Progress.
- Batches run top to bottom in the order they were added. A new one goes at the end, and the list scrolls down to show it.
- The Transfers header and the SFTP tab, after its title, show where the transfers stand, so you can tell from another tab or a long queue without scrolling: Transferring (batches waiting their turn count too) or Stopped (stopped, or waiting for you to reconnect after the connection dropped). Once everything has ended, they show how this run went: Transfer complete or Partially failed. A run is the batches added since the queue was last idle; failures from earlier runs no longer count. On the tab, the result goes once you’ve seen it: it ended while you were in that tab, or you came back to it. The header keeps it until you clear finished batches or start the next run. Hover over the icon on the tab to see what it means.
- A batch in progress shows an overall progress bar, with a line below for each file being transferred, each with its own progress bar and the one going longest at the top: as many lines as files go at once (“Maximum concurrent transfers”), each replaced by the next file when it’s done. A batch of one file is that file and gets no line of its own. These match the two progress bars in WinSCP’s progress dialog.
- The Progress column shows: Waiting, Scanning, a percentage, Waiting for an answer, a note about reconnecting, Stopped, Done, N items failed, Removed.
- Click the arrow at the start of a row to expand the batch’s results item by item (Done, Skipped, or Failed with the reason), newest first.
- Toolbar: Resume (a stopped batch), Stop (a batch in progress), Remove from queue (the selected waiting or finished batches, or a stopped batch), Discard partial transfer, Clear finished.
- A stopped batch stays at the front of the queue; the batches after it start only once you resume it, discard its partial transfer or remove it from the queue. Removing it from the queue doesn’t delete its resume record, so transferring the same files again still asks whether to resume.
- The queue lasts only for this run and is cleared when the SFTP tab closes; closing the tab with unfinished batches asks first.
