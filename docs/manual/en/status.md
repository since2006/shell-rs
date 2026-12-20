---
title: "Status"
description: "Monitor several Linux hosts, check GPU, container and service problems, respond to login prompts and troubleshoot interruptions."
sidebar:
  order: 115
---

Status gives each selected Linux host a card and a separate connection. You don’t need an open terminal. To watch just the current terminal’s host, use [Monitor in the right sidebar](right-sidebar.md).

## Opening Status

Click the monitor icon with a pulse line (“System status”) next to credentials in the title bar. It opens a single tab in the center or switches to the existing one. If Status is open when you quit ShellRS, it’s there again the next time.

You can also give “Open Status” a shortcut in Settings › Keyboard shortcuts (it has none by default).

## Choosing hosts

Status accepts SSH hosts except those marked [“Network device / restricted shell”](hosts.md#network-devices). Telnet and serial hosts are excluded. Selections stay on this computer and don’t sync.

The page starts empty. Add hosts from either location.

- Click “Choose hosts…” at the top right, tick the hosts to show and click “Save”.
- In the host list, select [one or more hosts](hosts.md#selecting-several-hosts), right-click and choose “Show on Status”. Status opens immediately.

To take a host off, right-click its card or the host and choose “Remove from Status”, or untick it in “Choose hosts”.

## Switching views

Switch views with the three icons to the left of “Choose hosts…”. Point to an icon to see what it does. ShellRS remembers your choice.

| View | Layout |
| --- | --- |
| Compact | The default. Cards run on in one grid regardless of group. |
| Group | A section for each top-level group including its subgroups. Its heading shows the host count and any alerts, with the group’s cards below. Subgroups appear beside host names. Ungrouped hosts come last. |
| Table | One row per host, for viewing and comparing many hosts. |

Hosts and groups follow the order of the host list. Drag them there to rearrange them.

The table shows latency, CPU, load, memory, disk, receive and send rates and uptime. Columns for GPUs or NPUs and for containers appear only if a host has them. Click a column title to sort from highest to lowest, again for lowest to highest, and a third time to return to host list order. Sorting “State” from highest to lowest puts failed connections and hosts awaiting input first. Hosts without a reading always come last. Closing Status clears the sorting.

Drag the edge of a column title to resize the column. In a narrow window the table scrolls sideways while host names stay in view. Clicking a row does the same as clicking a card, and the right-click menu is the same. Point to a row to show an “Open terminal” button beside the host’s name.

## Cards

Cards follow host list order and wrap to fit the window. In the Compact and Table views, with multiple groups, select “All”, a top-level group including its subgroups, or “Ungrouped”. ShellRS remembers this choice.

Each tab shows its host count and any alerts in red. “All” shows each card’s group beside its name. Within a group you see only subgroups.

| Area | Readings |
| --- | --- |
| Name and state | Latency and uptime when online, for example “Online · 23 ms · Up 3 d 2 h”. Otherwise, the connection state or reason for failure. |
| CPU ring | Usage. Click to see one-minute load as a share of the core count. |
| Memory ring | Memory usage. Click for swap usage. |
| Disk ring | Space used on `/` or the largest disk if there’s no `/`. Click for the busiest disk’s utilization. |
| Network and load | Receive and send rates on the default route’s interface, one-minute load and running container count if Docker is installed. |
| GPU | [Device readings](#gpus-and-containers) below the rings on supported hosts. |

Clicking a ring switches that metric on all cards. ShellRS remembers your selection.

Usage of 70% or more is shown in yellow, and 90% or more in red with a warning icon. The top of the page tells, for the hosts shown, how many there are, how many are online, how many are alerting (the CPU, memory or disk at 90% or more, or a GPU in trouble) and how many aren’t connected.

Right-click a card to open a terminal or SFTP, reconnect, reveal the host in the host list, edit it or remove it from Status. A terminal or SFTP opened from a card doesn’t ask again for a password you entered for the card.

## GPUs and containers

For NVIDIA GPUs (`nvidia-smi`) and Huawei Ascend NPUs (`npu-smi`), the device row shows the count (“GPU ×8”, or “NPU” for Ascend only), utilization bars, total memory use and peak temperature. With more than 16 devices there are no bars, only the figures. Hover to see each device’s readings.

Temperature turns yellow at 80 °C and red at 90 °C. High usage or memory consumption alone doesn’t change color, as both are common in training and inference.

The following conditions turn the affected bar red, add a red warning icon and count toward the host alerts at the top.

- A temperature of 90 °C or more.
- An NVIDIA GPU reports uncorrectable ECC errors or Ascend Health is other than OK.
- The device count falls below an earlier reading on this connection. A device may have dropped out.
- `nvidia-smi` or `npu-smi` failing, or not answering within 3 seconds. When it doesn’t answer, the host’s GPUs are no longer read, so as not to leave more processes stuck in the driver, until it reconnects.

On a host with Docker, the Docker icon under the load on the right of the card tells how many containers are running. Without Docker, or without permission to use it (not root, not in the docker group, and `sudo -n docker` refused), the card shows no containers.

A yellow warning counts unhealthy, restarting or abnormally exited containers (exit codes other than 0, 130, 137 and 143). Hover to identify them. Container warnings don’t count as host alerts.

Click the GPUs or the containers on a card to open the details at that part.

## Host details

Click a card for details. Pick a host in the title to switch to another in the current view. Use ‹ › or ← → for the previous or next host. The number between the arrows shows your position. The order is that of the view you came from, including a table’s sorting. Press Esc or click the top-left back button to return.

Unavailable hosts, failed connections and hosts awaiting input are dimmed and skipped because details aren’t available.

| Area | Details and actions |
| --- | --- |
| CPU | CPU usage by category (user, system, I/O wait and steal), per-core load, 1-, 5- and 15-minute load averages and a chart of the last 3 minutes. A 1-minute load above the core count indicates waiting processes. |
| GPU / NPU | Below CPU when present. Model, device count, driver, problems, usage, memory, temperature and power per device, plus the 10 processes using the most GPU memory. Red dots flag problems. Hover for bus ID and health. |
| Memory | How much physical memory and swap are in use, and how much is available and cached. |
| Network | The interfaces in use and their rates, the number of established and TIME_WAIT TCP connections, and a chart of what the main interface received in the last 3 minutes. |
| Disks | How full each local mount point is, and each disk’s read and write rates and how busy it is. |
| Containers | Top right for Docker hosts. Unhealthy, restarting or abnormally exited containers come first with reasons. Running and paused containers follow by CPU. Click “Memory” to sort by memory. Compose project names follow container names. Normally stopped containers count only in the heading. |
| Processes | Top 30 processes. Click “CPU” or “Memory” to sort. |
| Failed services | The systemd services in a failed state. |
| System | The host name, address, distribution, kernel, architecture and uptime. |

Process and container CPU values are per core, as in `docker stats`. Multithreaded processes can exceed 100%. Container traffic is cumulative since startup.

## Connections and readings

Status opens a separate SSH connection for each host using its configured jump hosts and proxies. Up to 6 hosts can log in at once. The others wait their turn. Only Linux hosts are supported. Cards for other systems show a notice.

**Click the card to confirm a host key or enter a password or passphrase.** ShellRS shows “First connection: click to check the host key” or “Login needed: click to enter the password” on the card without opening a dialog. A password you enter is kept for that card until you quit ShellRS, never in the keychain. Canceling stops the attempt. Click the card to retry.

| Data | Status visible | Details open |
| --- | --- | --- |
| System metrics | Every 3 seconds | Same, plus processes, TCP and failed services |
| Disks | Every 30 seconds | Every 30 seconds |
| GPU / NPU | Every 10 seconds | 3 seconds after the previous read. Each tool has a 3-second timeout. |
| Docker | `docker ps` every 30 seconds | Also `docker stats` every 10 seconds. Each call takes 1–2 seconds. |

The shell reads system files without other processes for routine metrics. Only failed service checks run `systemctl`. GPUs and containers are each read on a channel of their own on the same connection, so they don’t slow the readings above. If `docker` doesn’t answer in 10 seconds, polling stops until reconnection.

Leaving the tab stops polling. After 5 minutes, connections close and the last readings remain dimmed. Returning reconnects without repeating prompts. Closing Status disconnects immediately.

After a network interruption, the card retries after 15, 30, 60 and 120 seconds, then every 120 seconds. It shows the attempt number. For other errors, such as a rejected password, check the reason on the card and click to retry.
