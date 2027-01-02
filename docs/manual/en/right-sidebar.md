---
title: "Right sidebar"
description: "Choose tools for each terminal, browse files and Kubernetes resources, monitor Linux hosts, organize local projects and configure the AI assistant."
sidebar:
  order: 110
---

The toolbar changes with the active terminal. Click an icon to open a tool and click again to collapse it. Toggle the sidebar with ⌘⌥B (Ctrl+Alt+B on Windows and Linux).

In split view, the sidebar follows the last terminal you clicked or switched to. Clicking SFTP in another pane leaves the target unchanged. **Check the host in the sidebar title before acting**, for example “Monitor · web-01”. The status bar follows the clicked pane. The sidebar and its buttons hide when no terminal is visible.

| Terminal or connection | Available tools |
| --- | --- |
| Linux SSH | Snippets, History, Files, [AI assistant](#ai-assistant), tmux, Docker, [Kubernetes](#kubernetes), Services, Processes, Network, Monitor and GPU/NPU |
| macOS, BSD and other non-Linux hosts | Services, Processes, Network, Monitor and GPU/NPU are hidden. You can use tmux, Docker and Kubernetes with the required software installed. |
| Windows SSH | Snippets, Files and AI assistant |
| [External connections](opening-from-a-bastion-host.md#external-connections) or [restricted shells](hosts.md#network-devices) | Snippets and AI assistant only |
| Telnet and serial | Snippets only. Other tools need a separate channel for commands. |
| Local terminal | Snippets, [Projects](#projects) and Files in that fixed order, independent of remote settings. |

Choose remote tools in Settings › Terminal › Sidebar tools. Drag icons to reorder them. Kubernetes and GPU/NPU are hidden by default.

Drag the left edge to resize the sidebar. Its default width is 320 pixels and its minimum is 220. The AI assistant defaults to 420 pixels. ShellRS saves the two widths separately across restarts.

The sidebar starts collapsed. Each host remembers its open state and last tool. For example, opening Files on web-01 makes it reopen the next time you connect to web-01 without affecting other hosts. Saved hosts retain them after a restart. Quick connections retain them until you quit. Local terminals share one persistent setting.

**Snippets**

All hosts and local terminals share snippets. **“Run on click” is on by default for new snippets.** Hover to check the command and icon. A lightning bolt means clicking the row runs the command, while ▶ means it only inserts text. Clicking either icon runs it immediately.

1. Click the plus button and enter a name, category and command. Commands may span multiple lines.
2. Uncheck “Run on click” if you want to edit the command first.
3. Click the snippet to insert or run it. After inserting, edit the command and press Enter. Right-click for “Insert into terminal”, “Copy command”, “Edit…” or “Delete…”.

Inserting a snippet replaces the current input. On Windows hosts and Windows local terminals it appends to the input. Nothing is typed in while a full-screen program such as vim or less is running in the terminal.

Search by name or command. Matches contain all search words and retain their categories. **Deleting a category also deletes its subcategories and snippets.** Check the counts before confirming.

| Organize snippets | Result |
| --- | --- |
| Click the folder button | Create a top-level category. Nest categories to any depth. Names must be unique within each level. |
| Right-click a category | Add a snippet or subcategory, rename or delete the category. Change “Parent category” when renaming to move it. |
| Click a category | Collapse or expand. All categories expand on launch. |
| Drop on the upper or lower half of another snippet | Place it before or after that snippet in its category. |
| Drop on a category | Snippets go last. Drop a category on the top or bottom edge of another to reorder them, or on its middle to make it a subcategory. A category can’t contain itself or move into a descendant. |
| Drop on empty space | Move to the end of the top level. |

Each level lists categories before snippets. Uncategorized snippets follow the top-level categories. Rows show names only. New items go last within their type. Untouched items from older versions stay in name order. Dragging is disabled during search.

Cloud sync preserves order and nesting. ShellRS 0.1.17 and earlier display categories at the top level without changing their order or nesting on other devices.

**History**

History reads the remote shell’s history file. Commands appear once, most recent first, with a run count and last execution time when available. Multiline commands are supported.

| Shell | Detected path | When commands appear |
| --- | --- | --- |
| bash | `~/.bash_history`. Set `HISTTIMEFORMAT` for timestamps. | On shell exit by default. |
| zsh (including oh-my-zsh) | `~/.zsh_history`, `~/.zhistory`, `~/.histfile` in order. `EXTENDED_HISTORY` records times and is on in oh-my-zsh. | On exit, or on refresh with `SHARE_HISTORY` or `INC_APPEND_HISTORY` enabled, as in oh-my-zsh. |
| fish | `~/.local/share/fish/fish_history` | Written as each command runs. Refresh to see it. |

ShellRS prefers the login shell’s history, falling back to the most recently modified file. A file moved elsewhere with `HISTFILE` in the shell’s startup files isn’t found. Opening History or switching terminals loads the last 512 KB. Refresh manually after that.

Click the file name above the list to switch files, for example when `.bashrc` runs `exec zsh`. The choice applies across terminals for that host and syncs across devices when enabled. If the file disappears, ShellRS returns to the default.

Search ignores case and requires all words. Click a command to replace the input, edit it and press Enter. Click “Run” to execute immediately or right-click to copy. Nothing is typed in while a full-screen program such as vim or less is running in the terminal.

**Remote files**

Opening Files creates an SFTP channel on the terminal’s SSH connection, reusing jump hosts, proxies and authentication. Each terminal keeps its folder even if you switch tools or collapse the sidebar. Large transfers can slow the terminal. Use an [SFTP tab](sftp.md) for a separate connection.

| Action | How |
| --- | --- |
| Browse and edit | The list has two columns, name and size. Double-click to open a folder or edit or preview a file. Click the current path to type a path or use bookmarks. Context menus and [shortcuts](sftp.md#shortcuts) match the remote SFTP pane. |
| Upload | Drag items from Finder or File Explorer, or click “Upload…”. The picker accepts folders only on macOS. Drag folders on Windows and Linux. |
| Download | Select items and press F5 or click “Download…”. Change the default Downloads folder when confirming. Files and SFTP tabs remember the same destination. |
| Track transfers | The queue shows each batch’s source, status and destination, plus overall progress, bytes transferred, speed and time left. Multi-file batches show progress for each active file. The queue’s height can be dragged and is remembered apart from the SFTP tabs’. |

**Manually disconnecting or closing the terminal disconnects Files immediately.** ShellRS asks before closing with active transfers or unsaved edits. Files reconnects with the terminal.

If the server ends the shell during a transfer (for example after `TMOUT` or `exit`), the queue shows “The terminal exited. Disconnects when the transfers finish.” The connection stays open until the queue finishes. Pressing Enter to reconnect leaves transfers running. Files then switches to the new connection.

**Set up remote folder following**

After `cd`, Files can follow the terminal and keep the folder in its Back history. This requires the remote shell to report its folder at each prompt via OSC 7. fish already does this. Only bash, zsh and fish support following.

**Automatic setup edits the remote shell’s startup file.** For bash this is usually `~/.bashrc`, or `~/.bash_profile` if the login file skips it. For zsh it’s `~/.zshrc`.

1. Open Files with automatic detection enabled. If bash or zsh needs configuration, you’ll see “Turn on folder following?”. Click “Cancel” to defer the prompt until the next connection.
2. Click “Set up”. ShellRS appends a block between `# >>> ShellRS directory follow >>>` and `# <<< ShellRS directory follow <<<`. To undo the change, remove the lines between these markers.
3. ShellRS enters a command such as ` source ~/.bashrc` to apply the change. While a full-screen program such as vim or top runs in the terminal, nothing is typed and it takes effect after you reconnect.

Files moves only when the terminal’s folder changes. Browsing in Files stays independent until then. ShellRS ignores reports from a second machine reached through SSH inside the terminal.

The “Follow” switch on the status bar is saved per host across restarts. Other open terminals keep their settings. The initial value comes from Settings › SFTP › Files sidebar › Detect folder reporting.

**Send paths to the current terminal**

Non-Windows remote hosts offer two extra context menu commands. Right-click empty space to use the current folder. As with snippets, nothing is typed while a full-screen program such as vim or less is running.

- “Open in terminal” replaces the current input with `cd -- 'folder'` and presses Enter. SFTP tabs offer [“Open in new terminal”](sftp.md#opening-a-folder-in-a-terminal).
- “Insert path” puts the full paths of the selected items on the command line where the cursor is, without pressing Enter, with spaces and special characters escaped and a space between paths (the current folder from empty space).

**Local files**

Files starts in the local terminal’s folder. Double-click to open folders, edit or preview files. Paths, menus and shortcuts match the local SFTP pane. It connects to no server, so there’s no uploading, downloading or bookmarks. Closing the terminal closes Files and leaves edited files open.

Local Files follows `cd` by default on macOS and Linux and in Windows PowerShell and Command Prompt, but not in Git Bash or WSL. No shell setup is needed. Turn “Follow” off to browse independently and on to return to the terminal’s folder. The setting lasts only for this terminal.

“Insert path” quotes paths for the local shell. “Open in terminal” is unavailable because Command Prompt, PowerShell and Unix shells change folders differently.

**tmux**

The header shows the remote tmux version. If unavailable, “tmux isn’t installed on the host” appears and buttons are disabled. The list shows the sessions of the terminal’s current user, the same as running `tmux ls` in it. After switching users with `sudo -i` or `su`, click the refresh button to see that user’s sessions, with the username beside the version. Viewing another user’s sessions requires logging in as root or passwordless sudo. Otherwise, a message says you aren’t allowed to see them.

Each row shows the session name, attached terminal count (“N attached” or “Detached”) and starting folder. “Current” marks the active session.

| Action | Result |
| --- | --- |
| New | Enter a name using letters, digits, hyphens or underscores, or leave it blank for automatic numbering. The current terminal joins the new session. |
| Attach or Rename | Join a session or change its name. |
| Detach | Leave the session with programs running in the background. |
| End session | Confirm to terminate every program in the session. |

Outside tmux, attaching or creating replaces the current input and runs `tmux attach -t name` or `tmux new -s name`. ShellRS skips input during full-screen programs such as vim. Inside tmux, it switches clients over SSH without typing into the pane.

ShellRS finds the tty through sshd and matches it to tmux clients. If detection fails, it treats the terminal as outside tmux and still the login user. The list is read when you open tmux or switch terminals, again after attaching, starting, renaming, ending and detaching, and otherwise when you click the refresh button.

**Docker**

The header shows Docker and Compose versions. Four tabs show resource counts. If Docker isn’t installed or isn’t running on the host, it says so. When you’re not logged in as root and not in the docker group, passwordless sudo is used.

“Containers” groups containers by Compose project. The project row shows its name, running and total counts and folder. Click to expand or collapse it. Projects with a single running container start expanded. Multi-container projects start collapsed. Other containers appear under “Standalone containers”.

| Tab | Card details |
| --- | --- |
| Containers | Name, ID, image, creation time, entrypoint, command, ports, mounts, environment and labels. “Logs” shows the last 200 lines. Copy selected logs or environment variables, or choose “Copy logs” for all lines. |
| Volumes | Driver, mountpoint, creation time, containers using the volume, options and labels. |
| Images | Full ID, tags, digests, creation time, size, platform, layers, containers, configuration (entrypoint, command, working directory, user, exposed ports), environment and labels. |
| Networks | Driver, scope, IPv6, subnets, gateways, connected containers and addresses, options and labels. |

**Project actions affect all containers in that project.** Start, stop or restart from the row or the bottom of container details. Only stopped containers can be deleted.

Volumes, images and networks show whether they’re in use. Delete unused resources from the row or detail view. Docker’s built-in bridge, host and none networks are protected.

Starting takes effect immediately. Confirm stops, restarts and deletions. The result appears as a notification, and the list is read again. The list is read when you open Docker or switch terminals, and after that only when you click the refresh button.

**Services**

Services lists systemd services on remote Linux hosts, excluding templates. “Custom services” contains units in `/etc/systemd/system`. Other units appear under “System services”. For hosts that don’t use systemd, it says they’re not supported yet.

The header shows the systemd version and host state. A failed service gives the host a “Degraded” status. Filter by “All”, “Active”, “Inactive” or “Failed”, or search by name or description.

- Cards show a status dot, name, description, active state and startup setting. Click a card or “…” for details.
- “Status” shows load state, active state, startup setting, main PID, memory, tasks, restarts, exit status, start and stop times and the unit file.
- “Journal” shows the latest 200 lines. Copy selected text with ⌘C (Ctrl+C on Windows and Linux) or click “Copy journal” for all lines.

**Managing services requires root privileges.** Other users need passwordless sudo. If sudo requires a password, ShellRS asks for root privileges. Stopping SSH triggers a separate warning.

Start, stop or restart from a card, its context menu or the detail view. Use the latter two to enable or disable startup at boot. Starting or changing startup takes effect immediately. Confirm stops and restarts. The result appears as a notification, and the list is read again. The list is read when you open Services or switch terminals, and after that only when you click the refresh button.

**Processes**

Processes reads remote Linux processes, excluding kernel threads, every 15 seconds while visible. Click the top-right refresh button to update immediately. With more than 2500 processes, only the first 2500 are listed, and the top of the list says so.

You can search by process name, PID or user, and the number at the right is how many are listed. The default sort is highest memory first. Click “CPU” to sort by CPU and click again to reverse the order.

| Card field | Reading |
| --- | --- |
| Status dot | Green for running, gray for sleeping, yellow for I/O wait or stopped, red for zombie. Hover for details. |
| Process | Name, PID, user and start time in your local time zone. |
| Memory | Usage and share of physical memory. |
| CPU | Usage per core, as in `top`. Two full cores show 200%. It takes two readings to compute, so right after the tool opens it shows “—”, and the figure appears 2 seconds later. |

Click a process or choose “View details” for PID, parent, user, state (`ps` codes such as `Ssl`), start and elapsed time, TTY, priority, nice value, CPU usage and time, resident and virtual memory, thread count, children and descendants. Opening details loads the full command line. Use “Copy command” or “Copy PID”.

When you’re not logged in as root, you can end only your own processes. Both actions in the context menu and details require confirmation.

- “End process…” sends SIGTERM so the process can clean up before exiting.
- “Kill process…” sends SIGKILL to terminate immediately.

The result appears as a notification, and the list is read again 1 second later.

**Network**

Network reads TCP and UDP connections and listening ports on a remote Linux host over the current SSH connection. Open the tool or switch terminals to load the list. Use the top-right refresh button for updates.

The header shows totals, listening ports and established connections. Search by address, port, state, PID, process or user. Filter by protocol or state. Cards show protocol, state, both addresses, process, PID and user. The top right of each card says whether it’s a “Listening port”, “Inbound” (connected to a port this host listens on) or “Outbound”.

Listening ports come first, followed by established connections and then closing states such as TIME_WAIT. Processes sharing a listening port, such as nginx workers, share a card.

- ShellRS uses `ss` when available. On hosts such as BusyBox without `ss`, it reads `/proc/net`, which omits process details.
- Non-root users see only their own processes. In both cases the top of the list says so.
- With more than 3000 connections, only the first 3000 are listed (listening ports are always among them), and the total stays accurate.

**Monitor**

Monitor shows the current Linux host. Usage of 70% or more shows in yellow, 90% or more in red. For multiple hosts, open [Status](status.md).

| Metric | Details |
| --- | --- |
| System | Host name, architecture, distribution and uptime (such as “32 days 23:40:26”). |
| CPU | Model, core count and average usage. Hover over a core’s bar to see its number and usage. Click “N cores” to expand beyond the first row. |
| Memory | Physical memory usage and amount used, plus a separate row for swap when present. |
| Network | Upload and download speeds for the default interface. Click “N interfaces” to expand all except loopback and interfaces that have never sent or received data. |
| Disks | The usage of each local mount point (without in-memory file systems such as tmpfs, or mounts under system folders). |

Monitor reads system files over the current SSH connection only while visible, every 2 seconds or every 30 seconds for disks. Only a shell runs on the server. No installation or second login is needed. ShellRS reports disconnected terminals and unsupported systems.

**GPU/NPU**

Enable GPU/NPU in Settings › Terminal › Sidebar tools. ShellRS reads NVIDIA GPUs with `nvidia-smi` and Huawei Ascend NPUs with `npu-smi info` on remote Linux hosts. AMD, Hygon DCU, Cambricon and other vendors are unsupported.

The layout accommodates eight devices. A single device expands by default.

- The summary shows model, driver, device count, host uptime, average utilization, memory usage and capacity, peak temperature and total power.
- Each device shows its number (GPU 0, NPU 3 or NPU 0.1 for individual chips), model, temperature and power above equal-length utilization and memory bars.
- Click a device for model, UUID, bus ID, performance state, power and limit, fan speed when available and health. Use “Expand all” or “Collapse all” at the top right.
- Compute processes sort by device number, then highest memory first. Each shows command, memory, device, PID and user. A process `ps` can’t see (in another PID namespace) has only its program name. Right-click to end or kill a process after confirmation.

| Observation | Interpretation or action |
| --- | --- |
| “—” | The value is unavailable. Don’t treat it as 0. |
| High utilization or memory usage | Training can use 100% of a device and inference may reserve memory up front. Neither reading changes color. |
| Temperature color | Yellow at 80 °C, red at 90 °C. |
| Yellow or red dot beside a device | Hover to check for issues such as uncorrectable NVIDIA ECC errors or Ascend Health other than OK. |
| Tool error | ShellRS displays the original `nvidia-smi` or `npu-smi` error. Check driver, device and permissions. |

Only visible tools read over the current SSH connection, with no extra login or installation. Metrics and uptime refresh 2 seconds after the previous read finishes. Slow `npu-smi` responses extend the interval.

Each tool has 3 seconds to respond. On timeout ShellRS stops the tool and automatic reads to avoid accumulating blocked `nvidia-smi` processes on a faulty driver. Click refresh to try again. ShellRS reports when neither tool is installed.

## Kubernetes

Kubernetes is hidden by default. The SSH host needs POSIX `sh`, `kubectl`, a valid current context in kubeconfig and cluster read permissions. The tool is hidden for Windows hosts and external connections restricted to a single channel.

Enable Kubernetes in Settings › Terminal › Sidebar tools. Queries reuse the SSH connection and leave the kubeconfig context and cluster resources unchanged. Turning it off hides it and stops reading lists, logs and performance.

**Find resources**

1. Open Kubernetes and select a cluster context. Keep “All namespaces” or select a discovered namespace.
2. Select a resource type. Nodes have a separate page. Search filters names, namespaces, status and labels in the loaded list.
3. Click a resource name for its status, key properties and syntax-highlighted YAML. Click “Show all properties” for more. Secret lists and details read metadata only.
4. Select text and copy with system shortcuts, right-click to copy a complete field or choose “Copy summary”.

Available resources include Pod, Deployment, StatefulSet, DaemonSet, ReplicaSet, Service, Ingress, Job, CronJob, PVC, Namespace, ConfigMap, Secret, ServiceAccount, PV, StorageClass, HPA, PDB and EndpointSlice.

Workloads use ownerReferences and UID to identify pods in the same namespace. Services with pod selectors also list matching pods. Click a pod to see containers and logs. Follow controllers, containers and configuration references in the relationship diagram. Its 160-node limit applies only to the diagram.

**Inspect logs and performance**

In a pod’s Logs tab, choose a regular, init or ephemeral container, the last 100–10000 lines and a time range from 5 minutes to 24 hours. “Previous container” reads the selected container’s previous instance.

- Logs highlight timestamps, levels and JSON fields. Copy individual lines or search results. Search is case-sensitive, supports regular expressions, shows matched line counts and covers only the logs already read, at most 512 KB per read.
- “Live preview (2 s)” refreshes the latest logs one request at a time. The buffer holds up to 512 KB or 10000 lines. Long lines display up to 16 KB. Search and copy use the full buffered text.
- Turn off auto-scroll to read earlier lines. Refreshing stops when leaving Logs, closing details or encountering a query error. Use the generated `--follow` command in the terminal for continuous streaming.

Copy commands from Commands to view status and events, display YAML, read or follow logs or open `/bin/sh` in a container. Each command specifies the context, namespace, resource and container. Run it in a terminal on the corresponding SSH host.

Node and pod performance tabs read the optional Metrics API only when visible. CPU and memory gauges refresh every 10 seconds. Node disk readings come from the kubelet Summary API every 30 seconds. Failed queries increase the retry interval. Missing permissions or metrics are shown without hiding resource details.

Memory is measured in GiB and labeled G. Resource and log timestamps display in UTC+08:00. YAML and copied raw logs retain the original values.

**Modify resources**

**Saving, restarting and deleting require the corresponding RBAC write permissions.** Choose “Resource actions” in the list or use the top of the details. Verify the context, resource and effect before confirming. Cancel to leave the cluster unchanged.

| Action | Scope and result |
| --- | --- |
| Edit YAML | Available for all resources except Secrets. YAML starts read-only. Choose “Edit YAML”, make changes and click “Save changes…” or press ⌘S (Ctrl+S on Windows and Linux). ShellRS checks UID and resourceVersion and retains your draft on failure or version conflict. |
| Restart | Deployments, StatefulSets and DaemonSets restart according to their update strategy, and a running pod managed by a supported controller restarts by being recreated. |
| Delete | Available for all resources, including Secrets. Requires confirmation. |

**Refresh and query limits**

Lists load when you open the tool, switch SSH terminals, change scope, modify resources or click Refresh. Structured queries use API pagination and compression when both gzip and base64 are available.

SSH responses are limited to 1 MB or 16 MB after decompression. Lists are capped at 64 MB or 100000 items. Missing RBAC permissions, unavailable `kubectl`, API errors, excessive data and incomplete responses produce errors. A denied namespace request is reported explicitly. See [Kubernetes](../../kubernetes.md) (in Chinese).

## Projects

Projects saves and groups local terminals. For example, make a group “shellrs” and open one terminal in it for Claude Code and another for `cargo run`. At the next launch, ShellRS reopens each terminal in its last folder. **Running programs and split layouts aren’t restored.**

**Create and name terminals**

1. Click the folder button next to the plus, choose “New group” in the empty list or right-click empty space. Enter a unique group name. Groups can’t nest.
2. Click the plus on the group row or right-click and choose “New local terminal”. It opens immediately in the last group terminal’s folder, falling back to your home folder.
3. For an ungrouped terminal, click the plus between “Projects” and “…” or right-click empty space. It starts in your home folder.

Terminals receive numbered names such as “shellrs 1”, “shellrs 2”, “Terminal 1” or “Terminal 2”. Its name in the list and on its tab follows the title the shell or a program sets, such as “✳ Claude Code” while Claude Code runs. After you close its tab or quit ShellRS, the last title still shows, and it shows again when the terminal reopens, until the shell or a program sets a new one. The numbered name shows only if nothing has ever set a title.

Right-click and choose “Rename…” to set a fixed name. Clear it to follow the program title again.

**Switch and reorder terminals**

Groups appear before ungrouped terminals. Click a group to collapse or expand it. This persists across restarts. Each terminal shows its last folder under its name, using `~` for home. Hover for the full path.

| Action | Result |
| --- | --- |
| Click a green terminal icon | Focus the open tab. |
| Click a gray terminal icon | Reopen in the previous folder or the home folder if it’s gone. |
| Drop on the upper or lower half of an item of the same type | Place it before or after that item, even across groups for terminals. |
| Drop a terminal on a group | Move to the end of the group. |
| Drop a terminal below the list | Move to the end of the ungrouped terminals. |

**Close and delete**

Closing the tab or choosing “Close” keeps the entry with a gray icon. “Restart” opens it in its last folder using the current shell settings.

**Deleting a terminal ends its programs and removes saved output.** Hover and click the delete button or right-click and choose “Delete”. Open terminals require confirmation. Closed terminals are deleted immediately. Right-click a group to rename or delete it. Confirming group deletion removes its terminals and closes their tabs.

**Restore folders and open terminals**

Wherever you `cd` in the terminal, ShellRS remembers it, by reading the shell’s own current folder, with no shell setup. This works on macOS, Linux, and standard interactive PowerShell and Command Prompt sessions on Windows. Programs running in the terminal, such as Claude Code, don’t change the folder remembered.

ShellRS tracks open project terminals, their order and the active tab. After quitting, a crash or an update, it restores only those open project terminals in the same order with the same tab selected. Local terminals opened with ⌘T stay closed. When a bastion host launches ShellRS, the external connection takes focus.

**Keep terminal output**

“Keep terminal output” in Settings › Terminal › Local terminal is on by default. **The data folder stores output in plain text in `terminal-output/`. Turning the option off deletes all saved output and stops recording.**

When a Projects terminal’s tab closes or ShellRS quits, its last 1,000 lines of output are kept, colors and all. The next time that terminal opens they’re shown first, followed by a dim line, “Above is what this terminal showed when it last closed”, and then the new prompt. If you ran `ls` before quitting, that file list is still there next time.

- Closing with a full-screen program such as vim or htop active saves no output.
- A crash leaves the previously saved output intact.
- “Restart” skips previous output.

## AI assistant

The AI assistant appears only beside SSH terminals. Its icon follows Files by default. Hide it in Settings › Terminal › Sidebar tools. The assistant starts disabled. Once enabled, ask about this host in English, Chinese or Japanese, for example “Why is the disk full?” or “What does this error mean?”

**Check what you’ll share before enabling the assistant.** Your questions, terminal and file content the model reads, commands and their output go directly to the selected provider without passing through ShellRS servers. The provider’s terms govern storage and use.

ShellRS attempts to remove private keys, tokens and passwords from terminal text and command output. **Sensitive data it misses may still be sent.** The model never receives passwords from the keychain. Run `sudo` commands requiring passwords yourself in the terminal.

**Add a model service**

1. Open AI assistant and click “Open settings”. In Settings › AI assistant, click “New…”.
2. Choose a preset. Review the name, API type, address and request path shown below it. Presets preserve custom names. You can change the API type.
3. Enter an API key or leave it empty for a local service. Keys are stored only in the system keychain. With [sync](sync.md) on, service settings and API keys sync to other devices encrypted, just like passwords.
4. Click “Add model” and type a name. You can add multiple models, remove them with the trash icon or click “Refresh models” to add models listed by the service.
5. Click “Test connection” at the bottom left. ShellRS sends a short question using the address, API key and first model in the form.
6. Save the service, select a “Default model” and turn on “Enable AI assistant”. Turning it off preserves services and conversations.

| Preset | Default API type | Request path |
| --- | --- | --- |
| Anthropic | Anthropic | `/v1/messages` |
| OpenAI (default for new services) | OpenAI Responses | `/v1/responses` |
| DeepSeek, Qwen, Kimi, Zhipu GLM, Doubao, SiliconFlow, OpenRouter, AI API (aiapi.network), Ollama, LM Studio | OpenAI (Chat Completions) | `/v1/chat/completions` |

For other providers such as vLLM, choose “Custom” and enter the address. Addresses ending in a version such as `…/v1` or `…/api/paas/v4` skip the extra `/v1`.

For OpenAI, Qwen, Doubao, SiliconFlow, OpenRouter and AI API (aiapi.network), “Refresh models” adds only the latest generation of common chat families such as GPT, Claude, DeepSeek, Qwen, GLM and Kimi. It tracks new generations and skips dated snapshots, speech, image and embedding models. Enter other names manually, including when a service lists no models.

**Context size**

“Advanced” below the models expands automatically for existing settings. Set “Context size” between 1K and 100M tokens per conversation. Examples include `128K`, `1M` and `200000`.

Leave it blank for the estimate shown below the field. ShellRS uses 200K for Anthropic’s own service, 32K for local and LAN services and 128K elsewhere. Adjust it to match your model’s actual limit.

At 75% of the limit, ShellRS omits older tool output. At 90% it stops and prompts you to start a new conversation.

**Ask questions and manage conversations**

New conversations use the default model. Click the model name to the left of “Send” at the bottom right of the input to switch to any configured model.

| Action | How |
| --- | --- |
| Send or start a new line | Press Enter or click the round button to send. Shift+Enter adds a line. Click “Stop” while the response is streaming to interrupt it. |
| Copy text | Select messages, answers, expanded commands or output. Press ⌘C (Ctrl+C on Windows and Linux) or right-click and choose “Copy”. Code blocks also have a copy button. |
| Copy a whole message or command | Right-click and choose “Copy message” or “Copy command”. Answers copy as Markdown source. |
| Check usage | Hover over the token total below the input for input, output, cache and context details. ShellRS indicates missing usage data and omits costs. |
| Switch conversations | Start a new conversation at the top or open a previous one for this host. |

Conversations stay in `assistant.db` in the local data folder and never sync. **Deletion is permanent.** Open a conversation, click the trash icon at the top and confirm. Wait for any response to finish first. “Delete all conversations…” in Settings › AI assistant clears all conversations.

**Read terminal output and files**

Terminal text isn’t sent automatically. The model can request recent lines. Click the read entry in the conversation to inspect them. The model can also read the first 256 KB of a text file over the terminal’s SFTP channel.

**Run commands**

Expand a command in the conversation to see the full text after `$ `, including `cd` for a specific working folder. Output and exit code appear after execution. Expand pending requests to check the command and its target environment before approving.

**“In the terminal” first sends Ctrl+C, interrupting the running program.** Choose a mode in Settings › AI assistant or below the input.

| Mode | Environment and limits |
| --- | --- |
| In the background (default) | A separate channel on the SSH connection starts in your home folder, leaving the terminal alone. No TTY, and the shell’s startup files aren’t read (nvm, conda and the like may be missing). It waits up to 60 seconds, or up to 10 minutes when the model asks. |
| In the terminal | The command is visible and uses the current user, folder and machine, including after `su` or a nested SSH login. It works with bash, dash and busybox on Linux, and not while a full-screen program has the screen. |

Single-channel [external connections](opening-from-a-bastion-host.md#external-connections) always run commands in the terminal and can’t read files.

**Approvals**

Server content can lead a model to run dangerous commands. Check the actions recorded in the conversation. Set the default in Settings › AI assistant or use the button at the lower left of the input for this conversation only.

| Mode | When approval is required |
| --- | --- |
| Ask for approval | Every command and file read. |
| Approve for me (default) | Risky operations such as deleting, overwriting, stopping, restarting or using `sudo`, and reading sensitive files such as private keys or `.env`. Other actions run directly. |
| Full access | Confirm once when switching. All subsequent actions proceed without prompts. |

“Approve for me” checks keywords and command structure. These cases trigger a prompt.

- The command includes words such as `rm`, `mv`, `cp`, `stop`, `restart`, `kill`, `reboot`, `delete`, `remove`, `drop`, `upgrade`, `--force`, `sudo` anywhere, even in `grep stop app.log`.
- The command redirects output to a file with `>` or `>>` or uses `sed -i`.
- The command delegates execution to a shell, Python or another interpreter, as with `sh -c`, `curl … | sh`, `$(…)` or a here-document.

Choose “Run”, “Decline” or “Insert into terminal”. Inserting lets you review the command and press Enter yourself.

**“Run and don’t ask again here about similar commands” expands authorization for this conversation.** Hover over the button to see the programs covered.

- Approval normally covers a program. After approving `systemctl restart nginx`, commands such as `systemctl status …` run without asking.
- All programs in a pipeline or `&&` chain need approval. ShellRS records `sudo` together with its program, separately from the same program run alone.
- For `sh -c`, `python3` and `eval`, approval applies only to the exact command. File read approval covers just that file.
