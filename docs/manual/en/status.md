---
title: "Status"
description: "Watch the CPU, memory, disks, network, GPUs and Docker containers of several Linux hosts at once, a card for each, with processes, containers and failed services a click away."
sidebar:
  order: 115
---

Status puts the Linux hosts you choose side by side, a card for each, so you can tell at a glance which one is busy, which one is full and which one can’t be reached. The [Monitor](right-sidebar.md) in the right sidebar watches only the current terminal’s host; Status needs no terminal open, and reads each host over a connection of its own.

## Opening Status

The icon right of the host, port forwarding and credential icons in the title bar, a monitor with a pulse line (“System status”), opens Status. It’s a tab in the middle of the window, and there is only one: when it’s already open, the icon switches to it. You can also give “Open Status” a shortcut in Settings › Keyboard shortcuts (it has none by default). If Status is open when you quit ShellRS, it’s there again the next time.

## Choosing hosts

The first time, the page is empty. Click “Choose hosts…” at the top right, tick the hosts to show and click “Save”. You can also right-click a host in the host list and choose “Show on Status”, or right-click any of several selected hosts for the same item (see [Selecting several hosts](hosts.md#selecting-several-hosts)); Status opens with them. To take a host off, right-click its card or the host and choose “Remove from Status”, or untick it in “Choose hosts”.

Only SSH hosts can go on Status, and not those set as “Network device / restricted shell” (see [Network devices](hosts.md#network-devices)); Telnet and serial hosts can’t. Which hosts are on Status is kept on this computer only, not synced.

## Cards

The cards follow the host list’s order one after another, several to a row in a wide window, with no new row for each group, so many hosts in small groups still fit on one screen. When the hosts on Status are in more than one group, tabs above the cards list “All”, each top-level group (with its subgroups) and “Ungrouped”, each with how many hosts it has, and in red how many are alerting, so you can see which group is in trouble without switching to it. Click a tab to see only that group; it’s still chosen next time. Under “All”, each card’s group is dimmed after its name; with a group chosen, only the subgroup is. Each card shows:

- **Name and state**: when online, the latency and how long the host has been up (such as “Online · 23 ms · Up 3 d 2 h”); while connecting, waiting for an answer or failing, why.
- **Three rings**: how much of the CPU, the memory and the disk (`/`, or the largest disk when there is no `/`) is in use. Click a ring to show another reading instead, on every card at once and again next time: the CPU turns into the load (the last minute’s load as a share of the cores), memory into swap, and disk space into how busy the disks are (the busiest one).
- **Network and load**: what the main interface (the one the default route goes through) receives and sends, and the last minute’s load; on a host with Docker, how many containers are running as well.
- **GPUs**: only on hosts that have GPUs, in a row under the rings. For GPUs and containers, see [GPUs and containers](#gpus-and-containers) below.

Usage of 70% or more is shown in yellow, and 90% or more in red with a warning icon. The top of the page tells, for the tab chosen, how many hosts there are, how many are online, how many are alerting (the CPU, memory or disk at 90% or more, or a GPU in trouble) and how many aren’t connected.

Right-click a card to open a terminal or SFTP, reconnect, reveal the host in the host list, edit it or remove it from Status. A terminal or SFTP opened from a card doesn’t ask again for a password you entered for the card.

## GPUs and containers

On a host with NVIDIA GPUs (`nvidia-smi`) or Huawei Ascend NPUs (`npu-smi`), the row under the rings tells how many devices there are (such as “GPU ×8”, or “NPU” when all are Ascend), with a small bar for each device, as tall as it is busy, then how full all their memory is and the highest temperature. Temperatures of 80 °C or more are shown in yellow, and 90 °C or more in red; usage and memory don’t change color however high they are, as training and inference run that way. With more than 16 devices there are no bars, only the figures. Hover to see each device’s readings.

These count as alerts: a red warning icon starts the row, the bar of the device in trouble turns red, and the host counts in the alerts at the top of the page.

- A temperature of 90 °C or more.
- A device reporting trouble: uncorrectable ECC errors on an NVIDIA GPU, or an Ascend NPU’s Health other than OK.
- Fewer devices than were read earlier on this connection: one may have dropped off.
- `nvidia-smi` or `npu-smi` failing, or not answering within 3 seconds. When it doesn’t answer, the host’s GPUs are no longer read, so as not to leave more processes stuck in the driver, until it reconnects.

On a host with Docker, the Docker icon under the load on the right of the card tells how many containers are running. When any are unhealthy, restarting or exited abnormally (with a code other than 0, 130, 137 or 143), a yellow warning and how many follow; hover to see which. Trouble with containers is a yellow hint only, not an alert for the host. Without Docker, or without permission to use it (not root, not in the docker group, and `sudo -n docker` refused), the card shows no containers.

Click the GPUs or the containers on a card to open the details at that part.

## Host details

Click a card to open the host’s details; press Esc or click the back button at the top left to return to all hosts. To see another host’s details without going back, click the host name in the title and choose another host under the tab chosen, or click ‹ › at the top right, or press ← →, for the previous or the next host; between them it says which one of how many this is. Hosts that failed to connect, are waiting for an answer or aren’t supported have no details: they’re greyed in the menu and skipped. The details show:

- **CPU**: usage, split into user, system, I/O wait and steal; each core’s load; the 1-, 5- and 15-minute load; and a chart of the last 3 minutes. When the last minute’s load is above the number of cores, it says processes are waiting.
- **GPU / NPU**: only on hosts that have them, under the CPU. The model, the number of devices and the driver version; what is wrong; a row for each device with its usage, memory, temperature and power, a red dot before a device in trouble, and its bus ID and health on hover; then the 10 processes using the most memory.
- **Memory**: how much physical memory and swap are in use, and how much is available and cached.
- **Network**: the interfaces in use and their rates, the number of established and TIME_WAIT TCP connections, and a chart of what the main interface received in the last 3 minutes.
- **Disks**: how full each local mount point is, and each disk’s read and write rates and how busy it is.
- **Containers**: only on hosts with Docker, at the top on the right. The running and paused containers and those in trouble: the ones in trouble first with why (unhealthy, restarting, an exit code), the rest by CPU, or by memory when you click the “Memory” column header; a Compose project is dimmed after the name. Containers stopped normally aren’t listed; the title says how many more are stopped. CPU is as `docker stats` counts it, per core; network is what the container has received and sent since it started.
- **Processes**: the 30 using the most; click the “CPU” or “Memory” column header to sort by it. CPU is counted per core, so a process with several threads can go over 100%.
- **Failed services**: the systemd services in a failed state.
- **System**: the host name, address, distribution, kernel, architecture and uptime.

## Connections and readings

Each host has an SSH connection of Status’s own, going through jump hosts and proxies as the host is set up to, apart from any terminal open on it. At most 6 hosts log in at once; the rest wait their turn.

When a host’s key needs checking the first time, or a host has no saved password and needs a password or a passphrase, no dialog pops up by itself: the card says so, as in “First connection: click to check the host key” or “Login needed: click to enter the password”, and you answer once you click the card. A password you enter is kept for that card until you quit ShellRS, never in the keychain. Click “Cancel” when asked and the host stops connecting; click the card to try again.

While Status shows, each host is read every 3 seconds (disks every 30 seconds); processes, TCP and failed services only while its details are open. Each reading reads a few system files and starts no process on the server apart from the shell that runs it; only failed services run `systemctl`.

GPUs and containers are each read on a channel of their own on the same connection, so they don’t slow the readings above. GPUs are read every 10 seconds, every 3 seconds while the details are open (counted from the end of the last reading), waiting at most 3 seconds for each tool. Containers are read with `docker ps` every 30 seconds, and while the details are open with `docker stats` every 10 seconds as well (which takes a second or two itself); when `docker` doesn’t answer within 10 seconds, containers are no longer read until the host reconnects. Switching to another tab stops the readings, and the connections close after 5 minutes, the cards keeping their last values, dimmed; switching back connects again without asking what was already answered. Closing Status closes the connections at once.

When the network drops, the card reconnects by itself after 15, 30, 60 and 120 seconds, then every 120 seconds, saying which attempt it’s on. Other errors, such as a rejected password, aren’t retried: the card says why, and a click connects again.

Only Linux hosts are supported for now; a card for any other system says so.
