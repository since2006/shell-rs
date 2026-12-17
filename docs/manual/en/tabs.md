---
title: "Tabs"
description: "Find and duplicate tabs, check SSH latency, write commands in the compose pane and broadcast input to several terminals."
sidebar:
  order: 90
---

Right-click a tab or click “…” on the right of the tab bar to see its actions. Double-click a title to toggle the left sidebar (⌘B). Middle-click it to close the tab.

Remote terminal and SFTP tabs start with the host list’s OS badge. A terminal updates its own badge after connecting. Later detections by other connections update only the host list.

| Tab type | Menu actions |
| --- | --- |
| SSH terminal | Rename tab, duplicate session, open SFTP, copy IP or hostname, copy ID, reconnect, view connection log, edit host and show in host list. |
| Telnet terminal | “Send break” sends Telnet Break. “Copy IP” is available. SFTP and SSH connection logs are unavailable. |
| Serial terminal | No “Open SFTP” or “Copy IP”. “Send break” holds the line in a break condition for about 0.3 seconds for Cisco password recovery or Linux SysRq. |
| SFTP | Rename tab, open SFTP, copy IP or hostname, copy ID, show in host list, reconnect and view connection log. |
| Local terminal | Rename tab and restart. |

You can close the current tab, tabs to its left or right, other tabs or all tabs. “Rename tab…” lasts until you quit. Leave it blank to restore the host name, “host name · SFTP”, or for a terminal opened with ⌘T the title its shell sets. For a terminal in Projects, it renames it there, and the name stays.

**Duplicating a session**

“Duplicate session” opens a separate terminal tab with the original tab’s name (a renamed one included) and connection. With the center area split, the new tab opens in the same pane as the original.

If the SSH working folder is known, ShellRS restores it after the first successful connection and any [commands after login](hosts.md#commands-after-login). Otherwise it starts in the usual login folder. Later reconnects don’t restore the original folder.

**Finding tabs and checking latency**

Scroll the wheel over the tab bar to browse tabs. Click ⌄ (“Show hidden tabs”) just before the latency to list partially or fully hidden tabs. Selecting one scrolls it into view. Each split pane has its own button, visible only when needed.

SSH round-trip latency updates every 5 seconds on running remote terminals and connected SFTP tabs. Green means below 100 ms, yellow 100–200 ms and red above 200 ms or a timeout. Measurements continue during SFTP transfers and may rise as the link fills.

## Confirm before closing tabs

When closing a local terminal, remote terminal or SFTP tab with ×, middle-click, ⌘W (Ctrl+Shift+W on Windows and Linux) or the tab menu, confirm “Close ‘web-01’?” with “Close”. Closing several tabs prompts once.

Disconnected tabs also prompt unless you press Space in a disconnected remote terminal. Settings and editor tabs are unaffected.

To skip the question, turn off “Confirm before closing tabs” under “Settings → Terminal → Interaction”. **An active SFTP transfer or unsaved file always requires confirmation**, even when closing several tabs.

## Compose pane

Press ⌘⇧E (Ctrl+Shift+E on Windows and Linux) or choose “Compose pane” from a terminal’s context menu. A single pane below the terminals spans the space between the sidebars. Drag its top edge to resize it.

**Check the target in the title before sending**, for example “Compose · web-01”. The pane follows the active local or remote terminal, like the right sidebar and status bar. In a split, the last terminal you clicked or switched to receives the input. Commands append to existing input.

| Action | Result |
| --- | --- |
| Shift+Enter | Insert a line break. |
| Enter or “Send” | Run the command. The pane clears and retains focus. Enter on an empty pane sends Enter to the terminal. |
| Choose a snippet | “Run on click” determines whether to execute it or just fill the input line. |
| “Ctrl+C” | Send Ctrl+C to the terminal. |
| ↑ on the first line | Recall older commands. A multiline command counts as one entry, with the cursor on its first line. |
| ↓ on the last line | Browse newer commands and return to the current draft. |

Several lines are pasted as one and then run when the terminal supports bracketed paste (zsh, fish, bash 5.1 and later by default), and run line by line otherwise. A terminal running a full-screen program (vim, top and so on) gets no command, and a notification says so.

Elsewhere, ↑ and ↓ move the cursor. Edits to recalled commands last until you send again. Commands that are empty, the same as the one before or start with a space aren’t kept (as with bash’s `HISTCONTROL=ignoreboth`), and neither are those sent from “Snippets”.

**The last 500 entries are saved in plain text in `compose-history.json`** in the data folder. They survive restarts and don’t sync. The pane’s visibility persists. Its height and draft last until you quit. With no terminal on screen it hides, and comes back with the next one.

## Broadcast input

Broadcast commands to several local or remote terminals at once. **With “Sync keys” on, even passwords you type reach all checked terminals.** Check the targets and any existing input first.

1. Click “Broadcast input” at the left of the tab bar. Unchecked boxes appear before terminal icons. Icons still show connection status.
2. Check at least two connected terminals. They appear in selection order, two side by side or three to four in a two-by-two grid. Larger selections extend the grid.
3. Check “N checked terminals” in the compose pane, enter the command and press Enter or click “Send to all”. It appends to each input line.
4. Click × at the top right of the pane or “Broadcast input” again. The boxes disappear, the pane returns to its previous state and the split remains until you rearrange it.

During a broadcast, ⌘⇧E focuses the compose pane without hiding it. Checking another terminal rearranges the grid. Unchecking one leaves the layout intact. Closed, disconnected or reconnected terminals leave the broadcast. Check new or reconnected terminals manually. Broadcast state isn’t saved.

| Source | Where input goes |
| --- | --- |
| Compose pane | Commands, snippets and Ctrl+C go to all checked terminals. A notification lists any running full-screen programs that can’t receive commands. Ctrl+C cancels ZMODEM transfers in other terminals. |
| Sync keys (off by default) | Turned on, what you type or paste in one checked terminal goes to the others too, each handling arrow keys and bracketed paste in its own mode, which works in full-screen programs such as vim as well. Synchronized keys stop automatic login in other Telnet terminals. |
| Excluded | Search fields, authentication dialogs, mouse actions, terminal protocol replies, and commands from History, the Snippets sidebar or the external CLI aren’t broadcast. |
