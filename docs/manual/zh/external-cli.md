---
title: "外部 CLI"
description: "启用 shellrs 命令，选择独立连接或已有终端，传输文件并管理主机和凭据。按错误码排查问题，或在 PowerShell 中使用 JSON。"
sidebar:
  order: 70
---

Codex、Claude Code、OpenCode 等 AI Agent 可以通过 `shellrs` 命令执行远程命令、传输和同步文件，或管理主机与凭据。支持 macOS、Linux 和 Windows。

使用时需要保持 ShellRS 运行。命令行工具通过本机进程间通信提交请求，由 ShellRS 使用保存的配置和系统钥匙串建立连接。命令行工具不直接读取数据库、密码或私钥。

## 启用与安装

**启用后，当前用户账户下的任何本机程序都可以使用已保存的主机，修改主机和凭据，还能通过 `exec --terminal` 向已打开的远程终端输入命令，包括已切换到 root 的终端。** 这些权限没有独立开关。

1. 打开「设置 › 外部 CLI」，开启「启用外部 CLI」。默认关闭时，ShellRS 仍监听请求，但会拒绝所有请求并提示开启。
2. 在「CLI 二进制」中点击「安装」，将 `shellrs` 加入 PATH。Windows 安装后需重新打开终端和 Agent。
3. 如需让 Agent 学习用法，在「Agent Skills」中选择通用目录 `~/.agents/skills`，或 Codex、Claude Code、OpenCode、WorkBuddy 各自的 skills 目录。内容与当前版本不同时会显示「更新」。点击「复制 skills」可复制全文。
4. 运行 `shellrs hosts list`，确认可列出主机。CLI 不会弹出认证对话框，请先在 ShellRS 中连接目标主机，确认主机密钥并按需保存密码或口令。

| 系统 | 安装位置和更新方式 |
| --- | --- |
| macOS | 创建 `/usr/local/bin/shellrs` 链接。目录不可写时，系统会要求授权 |
| Linux | 创建 `~/.local/bin/shellrs` 链接。便携版的链接指向所在文件夹的 `shellrs`，命令连接这份便携版。移动后需重新安装 |
| Windows 安装版 | 将与图形程序 `shellrs.exe` 同目录的控制台程序 `shellrs-cli.exe` 复制为 `%LOCALAPPDATA%\ShellRS\bin\shellrs.exe`，将目录加入当前用户的 PATH，无需管理员权限 |
| Windows 便携版 | 将副本放在便携版目录的 `bin\shellrs.exe`，把这个 `bin` 加入 PATH。命令连接这份便携版。移动文件夹或更改盘符后需重新安装。安装了两版时，以 PATH 中靠前的为准 |

在 Windows 上，ShellRS 升级后首次启动时会自动更新命令行副本，即使副本正在使用也可以更新。自动更新失败时，点击「更新」。点击「移除」会删除副本并从 PATH 移除目录。macOS 和 Linux 上「移除」只删除指向 shellrs 的链接，不改动其他同名文件。

**本机通信范围**

- macOS 和 Linux 使用数据目录中的 `cli.sock`。路径超过系统限制时，套接字改放在 `$XDG_RUNTIME_DIR`，以数据目录的散列命名。只有当前用户可读写，连接时还会核对用户身份。
- Windows 使用命名管道 `\\.\pipe\shellrs-cli-<数据目录的散列>`，只接受当前用户的本机连接。发送请求前，命令行工具还会确认管道属于当前用户或管理员，防止同名管道被抢占。

## 命令一览

运行 `shellrs --help` 可查看完整说明。**上传和下载会覆盖已有文件，`sync --delete` 会删除远程项目，删除主机和凭据时不会再次确认。** 执行前请先核对目标和下文的操作范围。

```sh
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

主机命令中的 `<ID>` 是 `shellrs hosts list` 返回的 16 位 `id`，也可以右键点击主机并选择「复制 ID」。列表包含标签仍打开的[临时连接](quick-connect.md)和[外部连接](opening-from-a-bastion-host.md)，JSON 中标记为 `"temporary": true`。凭据命令使用 `credentials list` 中的 16 位随机凭据 ID。

## 执行命令

默认使用 `exec`。每次执行都会临时建立连接，执行结束后断开。远程命令没有标准输入。CLI 返回远程命令的退出码，命令被信号终止时返回 128 加信号编号。

**使用已有终端之前，请先确认当前用户、机器和工作目录。** `exec --terminal` 会先发送 Ctrl-C，中断正在运行的程序并清除未提交的输入。命令在终端当前环境中执行，包括执行 `su`、`sudo -i` 或嵌套 `ssh` 后的环境。

堡垒机只允许登录一次时，可使用 `exec --terminal` 复用已登录的终端。使用 `exec --json` 时，传入 `"terminal": true`。串口主机只能用这种方式，且必须已经登录 Linux shell。U-Boot、交换机命令行和登录提示界面均不支持。

1. 如果右侧栏当前对应目标主机的终端，ShellRS 使用这个终端。否则使用该主机最新的已连接终端。
2. 发送 Ctrl-C 后，ShellRS 输入一行探测命令和一行待执行的命令。两行命令和执行结果都会显示在终端中。命令行以空格开头，bash 设置了 `ignorespace` 时不会记入历史，否则会记录。
3. 命令通过管道输出，程序看不到终端，不显示颜色或分页器。stderr 合并到 stdout。命令没有标准输入，需要密码的程序会在终端里等待。JSON 结果增加 `context`，包含 `user`、`host`、`cwd`、`shell` 和 `interp`。

命令开始执行后没有时限。如果 CLI 中途被终止（例如 Agent 超时），终端中的命令会收到 Ctrl-C。

| 错误码 | 检查项 |
| --- | --- |
| `no_terminal` | 目标终端是否已打开并连接 |
| `unsupported_shell` | 仅支持 Linux 上的 bash、dash 和 busybox ash |
| `too_long` | 编码后的命令行在 bash 和 dash 中最多 4000 字节，在 busybox 中最多 1000 字节。请拆成多条命令 |
| `terminal_busy` | 命令未执行。检查是否有全屏程序（vim、less、top、tmux 等）、上一条 `--terminal` 命令或 ZMODEM、XMODEM、YMODEM 传输占用终端 |

shell 在 5 秒内没有响应，或 15 秒内未开始执行命令，也会返回 `terminal_busy`。前台的 python、mysql 等程序可能忽略 Ctrl-C。堡垒机的命令过滤或复核也可能阻止执行，启动超时后会再发送一次 Ctrl-C。ShellRS 无法识别无提示的 `read -s` 和 vi 编辑模式中的命令模式，此时会报告「没有回应」。

## 传输与同步文件

**上传、下载和同步都会直接覆盖需要更新的目标文件。** 新文件保留来源的可执行权限。上传和下载与 [SFTP](resuming-and-replacing.md) 共用递归传输、`.filepart` 和断线重连机制。

`upload` 和 `download` 按 scp 规则解释目标路径。目标为已有目录时，将文件放入目录并保留原名。其他情况下，目标路径就是副本的完整路径，父目录必须存在。`~` 表示登录目录。

`sync` 仅将本地目录中的内容同步到远程目录。远程目标不能是文件或根目录 `/`。目录不存在时会自动创建，但父目录必须存在。大小和修改时间都没变的文件、指向不变的链接会被跳过，并在摘要中计为「未变」。

**使用 `--delete` 时，ShellRS 会先删除远程目录中本地没有或类型不同的项目。** 删除时不跟随链接。传输留下的 `.filepart` 和 `.shellrs-….backup` 会保留。本地无法读取的目录不会清理，删除失败的项目计为失败。

## 管理主机与凭据

`hosts` 和 `credentials` 管理已保存的主机和凭据。临时连接和外部连接只能用 `show` 查看，不能修改或删除。

**删除前请核对 ID。** 两条删除命令都不要求确认。

- `hosts delete` 会同时删除这台主机的端口转发规则，保留已打开的标签。其他主机经它跳转时，对应的一跳变为「已删除的主机」。仍可传入 `--force`，但该选项已无作用。
- `credentials delete` 会让使用它的主机改为自行登录，具体变化见[凭据的修改和删除](credentials.md#修改和删除)。

`create` 和 `update` 从标准输入读取一个 JSON 对象。`update` 只修改给出的字段，可以编辑 `show --json` 的输出后交给 `update`。字段说明见 `shellrs hosts create --help` 和 `shellrs credentials create --help`。校验规则和报错与界面对话框一致。

ShellRS 逐条执行改动。等待超过 10 秒仍未开始时撤回请求，不执行改动。已开始执行的请求会等到完成。

**主机字段**

| 字段 | 取值和行为 |
| --- | --- |
| `name`、`host`、`port`、`user`、`notes` | 名称、地址、端口、用户名和备注。SSH 端口默认 22，用户名默认 root。更改地址、端口或用户时，如未提供密码，已保存的密码会随之迁移 |
| `group` | 分组路径，例如 `生产/数据库`。缺失的分组逐级新建，路径对应多个分组时报错 |
| `auth`、`credential`、`password` | 认证方式可选 `password`、`credential`、`no_password`。按需提供凭据 ID 或密码 |
| `route` | 直接连接、按 ID 列出的 SSH 跳板或 HTTP / SOCKS5 代理。跳板必须是已保存的其他 SSH 主机。不能设置代理命令，`hosts show` 可以显示它，`update` 省略 `route` 时保持原值 |
| `protocol` | 默认为 `ssh`，也可选 `serial` 或 `telnet`。只提供 `serial` 或 `telnet` 对象时，自动识别对应协议 |

**串口主机**使用 `serial` 对象代替 `host`、`port`、`user`、`auth`、`credential`、`password` 和 `route`。字段包括 `device`（新建时必填）、`baud`、`data_bits`、`parity`（`none` / `odd` / `even`）、`stop_bits`、`flow_control`（`none` / `rts_cts` / `xon_xoff`）。`exec`、`upload`、`download` 和 `sync` 返回 `not_ssh`，可使用 `exec --terminal`。

**Telnet 主机**的 `port` 默认 23，`user` 可以为空。`auth` 控制自动登录。`password` 使用自行填写的用户名和密码，`credential` 使用密码凭据，`no_password` 关闭自动登录（默认）。提供 `user` 或 `password` 但未指定 `auth` 时，会开启自动登录。

`telnet` 对象中的 `user_prompt` 和 `password_prompt` 指定提示文本，`null` 或空字符串表示使用常见提示。Telnet 主机不能充当跳板。`exec`（包括 `--terminal`）、`upload`、`download` 和 `sync` 都返回 `not_ssh`。

**更换协议**时，`update` 保留名称、分组和备注。在 SSH 与 Telnet 之间切换还会保留地址、连接方式和非默认端口。其他字段使用新协议的默认值，也可在同一请求中指定。改为串口时必须提供 `serial.device`。正在充当跳板或供端口转发使用的主机只能使用 SSH。

**凭据字段**

凭据可填写 `name`、`kind`（`password` / `key` / `agent`）、`user`、`password` 和 `passphrase`。私钥可以通过 `key_path` 指定本机文件，或通过 `private_key` 提交私钥全文。后者与界面中的「粘贴」相同，私钥保存在数据目录的 `keys/` 中。

密码、口令和私钥只写不读。ShellRS 将其保存到系统钥匙串或 `keys/`。任何命令都不会输出这些内容，`show` 只显示是否已保存，也不会显示 ShellRS 管理的私钥路径。

## 错误与退出码

CLI 请求失败时，标准错误输出 `shellrs: [错误码] 说明`，退出码为 255。传输已完成但部分项目失败时，退出码为 1。远程命令自身的退出码见[执行命令](#执行命令)。

| 错误码 | 排查方法 |
| --- | --- |
| `not_running`、`not_enabled` | 确认 ShellRS 正在运行且已启用外部 CLI |
| `host_not_found`、`credential_not_found` | 重新列出主机或凭据并核对 ID |
| `host_key_unknown`、`missing_credential` | 先在 ShellRS 中连接一次，确认主机密钥，检查是否保存了所需的密码或口令 |
| `host_key_changed` | 主机密钥已变更，请核实服务器身份 |
| `connect_failed`、`transfer_failed` | 根据错误说明检查连接或传输失败的原因 |
| `bad_request` | 核对参数和 JSON 字段 |
| `save_failed` | 改动已经执行，但没有全部写入数据库或钥匙串。重试前先核对当前配置 |
| `version_mismatch` | CLI 与运行中的 ShellRS 版本不同，或 ShellRS 版本过旧、不支持该命令。检查版本并更新 |
| `no_terminal`、`terminal_busy`、`unsupported_shell`、`too_long` | 仅适用于 `exec --terminal`，见[执行命令](#执行命令) |

## JSON 输出与 PowerShell

`exec --json` 从标准输入读取 `{"host": "<ID>", "command": "<命令>"}`。执行结束后，结果包含 `{"exit_code", "stdout", "stderr"}` 三个字段。出错时返回 `{"error": {"code", "message"}}` 结构。退出码与未指定 `--json` 时相同。

命令不经过本机 shell 的引号处理。JSON 输出只含 ASCII，中文等字符转为 `\uXXXX`，无效的 UTF-8 序列替换为 U+FFFD。控制台代码页不会影响输出，适合 Windows PowerShell 或需要分别读取标准输出和标准错误的 Agent。

在 PowerShell 中，优先使用 `@{ host = '<ID>'; command = '…' } | ConvertTo-Json -Compress | shellrs exec --json`。

长时间构建或查看大量日志时，可以改用 here-string 和 `--stdin` 实时查看输出。使用 `list`、`upload`、`download` 或 `--stdin` 前，先运行 `$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new()`，避免中文显示为问号或乱码。然后按 `@'…'@ | shellrs exec <ID> --stdin` 的形式传入命令，正文放在起止标记之间的独立行上。

ShellRS 会移除命令开头的 BOM，将 CRLF 转换为 LF，避免远程 shell 收到多余的回车符。
