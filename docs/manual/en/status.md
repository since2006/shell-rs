---
title: "Status"
description: "Watch the CPU, memory, disks and network of several Linux hosts at once, a card for each, with processes, disk I/O and failed services a click away."
sidebar:
  order: 115
---

Status puts the Linux hosts you choose side by side, a card for each, so you can tell at a glance which one is busy, which one is full and which one can’t be reached. The [Monitor](right-sidebar.md) in the right sidebar watches only the current terminal’s host; Status needs no terminal open, and reads each host over a connection of its own.

## Opening Status

The dashboard icon to the right of “New local terminal” in the title bar opens Status. It’s a tab in the middle of the window, and there is only one: when it’s already open, the icon switches to it. You can also give “Open Status” a shortcut in Settings › Keyboard shortcuts (it has none by default). If Status is open when you quit ShellRS, it’s there again the next time.

## Choosing hosts

The first time, the page is empty. Click “Choose hosts…” at the top right, tick the hosts to show and click “Save”. You can also right-click a host in the host list and choose “Show on Status”, or right-click any of several selected hosts for the same item (see [Selecting several hosts](hosts.md#selecting-several-hosts)); Status opens with them. To take a host off, right-click its card or the host and choose “Remove from Status”, or untick it in “Choose hosts”.

Only SSH hosts can go on Status, and not those set as “Network device / restricted shell” (see [Network devices](hosts.md#network-devices)); Telnet and serial hosts can’t. Which hosts are on Status is kept on this computer only, not synced.

## Cards

The cards follow the host list’s groups and order, one section for each group, with hosts in no group under “Ungrouped”; a wide window fits several cards in a row. Each card shows:

- **Name and state**: when online, the latency and how long the host has been up (such as “Online · 23 ms · Up 3 d 2 h”); while connecting, waiting for an answer or failing, why.
- **Three rings**: how much of the CPU, the memory and the disk (`/`, or the largest disk when there is no `/`) is in use. Click a ring to show another reading instead, on every card at once and again next time: the CPU turns into the load (the last minute’s load as a share of the cores), memory into swap, and disk space into how busy the disks are (the busiest one).
- **Network and load**: what the main interface (the one the default route goes through) receives and sends, and the last minute’s load.

Usage of 70% or more is shown in yellow, and 90% or more in red with a warning icon. The top of the page tells how many hosts there are, how many are online, how many are alerting (the CPU, memory or disk at 90% or more) and how many aren’t connected.

Right-click a card to open a terminal or SFTP, reconnect, reveal the host in the host list, edit it or remove it from Status. A terminal or SFTP opened from a card doesn’t ask again for a password you entered for the card.

## Host details

Click a card to open the host’s details; press Esc or click the back button at the top left to return to all hosts. The details show:

- **CPU**: usage, split into user, system, I/O wait and steal; each core’s load; the 1-, 5- and 15-minute load; and a chart of the last 3 minutes. When the last minute’s load is above the number of cores, it says processes are waiting.
- **Memory**: how much physical memory and swap are in use, and how much is available and cached.
- **Network**: the interfaces in use and their rates, the number of established and TIME_WAIT TCP connections, and a chart of what the main interface received in the last 3 minutes.
- **Disks**: how full each local mount point is, and each disk’s read and write rates and how busy it is.
- **Processes**: the 30 using the most; click the “CPU” or “Memory” column header to sort by it. CPU is counted per core, so a process with several threads can go over 100%.
- **Failed services**: the systemd services in a failed state.
- **System**: the host name, address, distribution, kernel, architecture and uptime.

## Connections and readings

Each host has an SSH connection of Status’s own, going through jump hosts and proxies as the host is set up to, apart from any terminal open on it. At most 6 hosts log in at once; the rest wait their turn.

When a host’s key needs checking the first time, or a host has no saved password and needs a password or a passphrase, no dialog pops up by itself: the card says so, as in “First connection: click to check the host key” or “Login needed: click to enter the password”, and you answer once you click the card. A password you enter is kept for that card until you quit ShellRS, never in the keychain. Click “Cancel” when asked and the host stops connecting; click the card to try again.

While Status shows, each host is read every 3 seconds (disks every 30 seconds); processes, TCP and failed services only while its details are open. Each reading reads a few system files and starts no process on the server apart from the shell that runs it; only failed services run `systemctl`. Switching to another tab stops the readings, and the connections close after 5 minutes, the cards keeping their last values, dimmed; switching back connects again without asking what was already answered. Closing Status closes the connections at once.

When the network drops, the card reconnects by itself after 15, 30, 60 and 120 seconds, then every 120 seconds, saying which attempt it’s on. Other errors, such as a rejected password, aren’t retried: the card says why, and a click connects again.

Only Linux hosts are supported for now; a card for any other system says so. GPUs and Docker containers aren’t on Status yet: use GPU/NPU and Docker in the right sidebar.
