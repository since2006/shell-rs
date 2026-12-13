---
title: "外部 CLI"
description: "shellrs 命令让 Codex、Claude Code 等 AI Agent 用保存的主机执行命令、传输和同步文件、管理主机与凭据：启用方法、命令、错误码和 JSON 输出。"
sidebar:
  order: 70
---

`shellrs` 命令让 Codex、Claude Code、OpenCode 等 AI Agent 在 ShellRS 里已保存的主机上执行远程命令、传输和同步文件，也能查看、新建、修改和删除主机与凭据。命令本身不读密码和私钥，也不读数据库：它把请求交给正在运行的 ShellRS，由 ShellRS 用保存的配置和钥匙串去连接。请求走本机的进程间通信：macOS、Linux 上是数据目录下的套接字 `cli.sock`（数据目录的路径太长、超过系统对套接字路径的限制时，改放在 `$XDG_RUNTIME_DIR` 里，以数据目录的散列命名），Windows 上是命名管道 `\\.\pipe\shellrs-cli-<数据目录的散列>`。

## 启用与安装

在 设置 → 外部 CLI 中：

- **启用外部 CLI**：默认关闭。关闭时 ShellRS 仍在监听，但拒绝所有请求，命令会提示去这里打开。开启后，本机当前用户下的任何程序都能这样使用已保存的主机，也能修改主机和凭据，还能在已打开的远程终端里输入命令（`exec --terminal`，包括已切到 root 的终端），都没有另外的开关。套接字只对当前用户可读写，连接时还会核对对方的用户身份；Windows 的管道同样只允许当前用户、只接受本机连接，命令在发请求之前还会确认管道属于当前用户（或管理员），防止别人抢注同名管道。
- **CLI 二进制**：把 `shellrs` 放进 PATH。
  - macOS：链接到 `/usr/local/bin/shellrs`，目录不可写时弹系统授权框。
  - Linux：链接到 `~/.local/bin/shellrs`。便携版的链接指向便携版文件夹里的 `shellrs`，命令连的是这份便携版；移动文件夹以后再安装一次。
  - macOS、Linux 上「移除」只删除指向 shellrs 的链接，同名的其他文件不会被改动。
  - Windows：图形程序没有控制台，命令是单独的控制台程序 `shellrs-cli.exe`（与 `shellrs.exe` 放在一起）。「安装」把它复制成 `%LOCALAPPDATA%\ShellRS\bin\shellrs.exe`，并把这个文件夹加入当前用户的 PATH（不需要管理员），重新打开的终端和 Agent 才能找到它。ShellRS 升级后启动时会自动更新这份副本；更新不了时显示「更新」。副本正被使用时也能更新。「移除」删掉副本并把文件夹移出 PATH。便携版复制到便携版文件夹里的 `bin\shellrs.exe`，加入 PATH 的是这个 `bin`，命令连的是这份便携版；移动文件夹或盘符变了以后再安装一次。安装版和便携版都装了时，PATH 里靠前的那个生效。
- **Agent Skills**：把教 Agent 使用 `shellrs` 的 skill 写到通用目录（`~/.agents/skills`）或 Codex、Claude Code、OpenCode、WorkBuddy 各自的 skills 目录；内容和当前版本不同时显示「更新」。「复制 skills」把 skill 全文复制到剪贴板。

## 命令一览

命令（`shellrs --help` 查看完整说明）：

```sh
shellrs open <ID> [--json]                    # 打开新的终端标签页；登录提示在 ShellRS 中处理
shellrs hosts list [-q <关键词>] [--json]      # 列出主机；输出不是终端时自动用 JSON
shellrs hosts show <ID> [--json]               # 一台主机的全部配置
shellrs exec <ID> "<命令>"                     # 或 --stdin 从标准输入读命令
shellrs exec --json                            # 从标准输入读 {"host", "command"}，输出 JSON
shellrs exec <ID> --terminal "<命令>"          # 在 ShellRS 已打开的终端里执行，见下文
shellrs upload <ID> <本地路径> <远程路径>
shellrs download <ID> <远程路径> <本地路径>
shellrs sync <ID> <本地目录> <远程目录> [--delete]
shellrs hosts create | update <ID> | delete <ID>
shellrs credentials list | show <ID> | create | update <ID> | delete <ID>
```

- `<ID>` 是 16 位的主机 ID，即 `shellrs hosts list` 的 `id`，也就是主机右键「复制 ID」复制的内容。列表里还有标签开着的临时连接和外部连接（`"temporary": true`），见「临时连接」和「从堡垒机打开（外部连接）」。

## 后台通过 JumpServer 巡检

运行 `cargo build --locked --bin shellrs-mcp` 编译服务。在 MCP 客户端中，将启动命令设为这个程序的绝对路径，参数设为 `["--bastion", "<已保存的堡垒机主机 ID>"]`。服务使用标准输入输出，读取桌面端的同一份 ShellRS 配置。在「设置 → MCP」打开「允许 MCP 工具调用」后，可以关闭桌面端。MCP 默认关闭。关闭后，所有客户端的下一次工具调用都会被拒绝。若设置了应用密码，后台服务遵守锁定时的 CLI 访问设置。SSH 核心可使用已保存的密码、密钥和已配置的动态口令；主机密钥未经信任、发生变化或需要人工认证时，请求会结束。

`list_assets` 从堡垒机的文字菜单读取资产编号和地址，能识别分页时会继续翻页。请根据 `complete` 判断结果是否完整。 `inspect_asset` — 传入目标 IP 和一条获准的命令。MCP 在授权资产中精确选机，登录后核对目标 IP，再执行命令。

`{"ip":"192.0.2.100","command":"kubectl get nodes"}`

`{"ip":"192.0.2.100","command":"kubectl logs -n game gateway-abc --tail=1","request_approval":true,"suggested_regex":"^kubectl logs -n game gateway-[a-z0-9-]+ --tail=1$"}`

启动参数加入 `--allow-host-create` 后，MCP 会提供 `create_host`。传入名称、IP、SSH 用户名和可选端口，由已启用外部 CLI 的 ShellRS 桌面端保存直连主机。需要密码或凭据时，在 ShellRS 中配置。资产巡检可独立在后台运行。

「设置 → MCP」中用 ＋ 新建规则，每一条可单独编辑、保存和删除。手工添加的规则适用于全部目标。AI 提交申请时同时提供完整命令和建议正则；在待批列表中选择「批准此命令」或「批准类似命令」，新批准的规则和手工规则一样适用于全部主机。旧版已批准的规则保留原范围，再次批准同一条规则后转为全局。待批命令固定在列表顶部。选择「批准类似命令」可预览正则并确认，已批准规则按字母排序。申请调用默认等待桌面端决定，批准及拒绝均返回给发起调用的客户端。若客户端超时或断开，可用 `await_approval(request_id)` 重新等待。批准后执行仍需再次调用并核对规则。正则完整匹配命令，可在一个带固定名称前缀的参数里使用 `[a-z0-9-]+` 等字符组。旧白名单中的精确条目迁移一次，通配条目需重新审核。

在同一页点击「查询」查看本版本开始记录的工具调用。可按工具、计划执行的命令、IP 或堡垒机 ID 搜索，点击「更早的记录」翻页。本机历史记录保存命令、状态、退出码和前 4096 个字符的输出。当前 MCP 未提供 FTP 或 SFTP 目录查询、上传和下载。

Windows 默认在启用 MCP 后关闭主窗口时询问是否转入托盘。可在「设置 → 应用 → 窗口」调整。若已选择始终关闭到托盘，该选择优先。

## 执行命令

- `exec` 每次临时建立连接，执行完即断开。远程命令没有标准输入，退出码就是远程命令的退出码；被信号终止时是 128 加信号编号。
- `exec --terminal`（`exec --json` 里写 `"terminal": true`）不重新登录，而是把命令打进这台主机在 ShellRS 里已打开的远程终端，给只允许登录一次的堡垒机用（见「从堡垒机打开（外部连接）」），也给串口主机用：串口上没有别的办法执行命令，串口终端里要登录着 Linux 的 shell，引导程序（U-Boot）、交换机的命令行和登录提示都不行。它先发 Ctrl-C，打断终端里正在运行的程序、清掉输入行里没提交的内容，再输入一行探测和一行命令；这两行和命令的输出都显示在终端里。命令在终端当前的用户、目录和机器上执行（`su`、`sudo -i`、嵌套 `ssh` 之后也是），`--json` 的结果多一项 `context`（`user`、`host`、`cwd`、`shell`、`interp`）写明在哪里。命令的输出经管道，程序看不到终端：没有颜色和分页器，stderr 并进 stdout；命令没有标准输入，要密码的程序会停在终端里等。用哪个终端：右侧栏正对着的终端是这台主机的就用它，否则用这台主机最新的、已连接的终端。
  - 只支持 Linux 上的 bash、dash 和 busybox ash（否则报 `unsupported_shell`）。编码后的命令行，bash 和 dash 最多 4000 字节，busybox 最多 1000 字节（否则报 `too_long`）。
  - 以下情况报 `terminal_busy`，命令没有执行：全屏程序（vim、less、top、tmux 等）占着终端；上一条 `--terminal` 命令还没结束；终端正在用 ZMODEM、XMODEM 或 YMODEM 传文件；5 秒内 shell 没有回应（前台程序不理 Ctrl-C，如 python、mysql）；15 秒内 shell 没有开始执行（可能被堡垒机的命令过滤或复核拦下，这时会再发一次 Ctrl-C）。终端没打开或没连接报 `no_terminal`。
  - 执行过程中没有时限；命令行工具中途被结束时（如 Agent 超时），终端里的命令收到 Ctrl-C。
  - 那两行行首有空格，bash 设了 `ignorespace` 时不记进历史，否则会记下。停在不带提示的 `read -s`、或 vi 编辑模式的命令模式时认不出，会报「没有回应」。

## 传输与同步文件

- 上传和下载沿用 SFTP 标签的传输引擎（递归、`.filepart`、断线重连），目标路径按 scp 的规则：目标是已存在的目录就放进去并保留原名，否则目标就是副本自己的路径，其父目录必须存在。已存在的文件直接覆盖；新建的文件保留源文件的可执行权限。`~` 表示登录目录。
- `sync` 只从本机到主机：把本地目录里的内容同步进远程目录。远程目录不存在就新建（父目录必须存在），是文件就报错，不能是根目录 `/`。大小和修改时间都没变的文件、指向不变的链接跳过，摘要里计为「未变」，所以再同步一次只传改过的；其余文件直接覆盖，新文件保留可执行权限。`--delete` 先删掉远程目录里本地没有的、或类型不同的项（不跟随链接），但不删传输进行中留下的 `.filepart` 和 `.shellrs-….backup`，本地读不了的目录也不清理；删不掉的项计为失败。

## 管理主机与凭据

- `hosts` 和 `credentials` 管理保存的主机和凭据。`create`、`update` 从标准输入读一个 JSON 对象（`update` 只改给出的字段），字段见 `shellrs hosts create --help` 和 `shellrs credentials create --help`；`show --json` 的输出可以改了直接交回 `update`。校验和对话框一样，报错用对话框的说法：
  - 主机：`name`、`host`（地址）、`port`（默认 22）、`user`（默认 root）、`group`（分组路径如 `生产/数据库`，不存在就逐级新建；同一路径有不止一个分组时报错）、`auth`（`password` / `credential` / `no_password`）、`credential`（凭据 ID）、`password`、`route`（直接连接、按 ID 列出的跳板主机，或 HTTP / SOCKS5 代理；不能设置代理命令，`hosts show` 照样显示它，`update` 不给 `route` 时保持原样）、`notes`。跳板只能是保存的 SSH 主机，不能是自己。改了地址、端口或用户而没给密码时，保存的密码跟着搬过去，同对话框。
  - 串口主机：`protocol` 是 `serial`（默认 `ssh`），用 `serial` 代替 `host`、`port`、`user`、`auth`、`credential`、`password` 和 `route`。`serial` 里有 `device`（新建时必填）、`baud`、`data_bits`、`parity`（`none` / `odd` / `even`）、`stop_bits`、`flow_control`（`none` / `rts_cts` / `xon_xoff`）。只给 `serial` 时就是串口主机。`exec`、`upload`、`download` 和 `sync` 对串口主机报 `not_ssh`，`exec --terminal` 可以用（见上文）。
  - Telnet 主机：`protocol` 是 `telnet`，`port` 默认 23，`user` 可以为空；`auth` 是它的自动登录：`password` 输入自己的用户名和密码，`credential` 用一条密码凭据，`no_password` 不自动登录（默认；给了 `user` 或 `password` 而没给 `auth` 时打开自动登录）。`telnet` 里是两个提示文本 `user_prompt`、`password_prompt`（`null` 或空串用常见提示），只给 `telnet` 时就是 Telnet 主机。Telnet 主机不能当跳板；`exec`（含 `--terminal`）、`upload`、`download` 和 `sync` 对它同样报 `not_ssh`。
  - 凭据：`name`、`kind`（`password` / `key` / `agent`）、`user`、`password`、`key_path`（本机私钥文件）或 `private_key`（私钥全文，同对话框的「粘贴」，存进数据目录的 `keys/`）、`passphrase`。凭据的 ID 是 16 位随机串，`credentials list` 里有。
  - 密码、口令和私钥只写不读：写进系统钥匙串或 `keys/`，任何命令都不输出，`show` 只说有没有保存；ShellRS 保存的私钥连路径也不显示。
  - `update` 也能改 `protocol`：沿用名称、分组和备注（SSH 与 Telnet 之间还有地址和连接方式，端口不是默认值时也沿用），其余是新协议的默认值，可以在同一个请求里一起给（改成串口时要给 `serial.device`）。SSH 主机被别的主机当作跳板、或有端口转发经由它时，只能是 SSH。
  - 临时连接和外部连接能 `show`，不能修改或删除。
  - `hosts delete` 不确认，连同主机的端口转发规则一起删；它在 ShellRS 里打开的标签不关（`--force` 仍然可以写，已不起作用）。经它跳转的主机，那一跳变成「已删除的主机」。`credentials delete` 也不确认，用它的主机改为自己登录（同界面）。
  - 改动由 ShellRS 一条一条执行：10 秒内没轮到就撤回、不做；开始执行后会等到完成。

## 错误与退出码

- 失败时在标准错误输出 `shellrs: [错误码] 说明`，退出码 255。错误码有 `not_running`（ShellRS 未运行）、`not_enabled`（未启用外部 CLI）、`host_not_found`、`credential_not_found`、`host_key_unknown`（还没在 ShellRS 里连过这台主机）、`host_key_changed`、`missing_credential`（没有保存密码或口令）、`connect_failed`、`transfer_failed`、`bad_request`、`save_failed`（改动已做，但没能全部写进数据库或钥匙串）、`version_mismatch`（命令和正在运行的 ShellRS 版本不同，或 ShellRS 太旧、不认识这个命令），以及 `exec --terminal` 才有的 `no_terminal`、`terminal_busy`、`unsupported_shell`、`too_long`。CLI 不弹任何询问：陌生主机、缺少密码都直接失败，请先在 ShellRS 里连接一次。传输完成但有项目失败时退出码为 1。

## JSON 输出与 PowerShell

- `exec --json` 从标准输入读 `{"host": "<ID>", "command": "<命令>"}`，命令结束后输出 `{"exit_code", "stdout", "stderr"}`，出错时输出 `{"error": {"code", "message"}}`，退出码和不加 `--json` 时一样。输出只含 ASCII，中文等字符都转成 `\uXXXX`；不是 UTF-8 的输出换成 U+FFFD。命令不经过本机 shell 的引号处理，控制台的代码页也不会把输出弄乱，适合 Windows PowerShell 和需要分开读标准输出、标准错误的 Agent。
- 支持 macOS、Linux 和 Windows。Windows 的 PowerShell 里执行命令优先用 `exec --json`（`@{ host = '<ID>'; command = '…' } | ConvertTo-Json -Compress | shellrs exec --json`）；要边执行边看输出时（长时间构建、大量日志），改用 here-string 经 `--stdin` 传入（`@'…'@ | shellrs exec <ID> --stdin`），并和 `list`、`upload`、`download` 一样，先执行 `$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new()`，否则中文会变成问号或乱码。命令文本会去掉开头的 BOM、把 CRLF 换成 LF，远程 shell 不会看到多余的回车符。
