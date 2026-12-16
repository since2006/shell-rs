---
title: "从堡垒机打开（外部连接）"
description: "将 ShellRS 配置为堡垒机的 SSH 或 SFTP 客户端，核对 Xshell 和 WinSCP 参数，处理一次性令牌及单通道限制。"
sidebar:
  order: 80
---

在 JumpServer 等堡垒机的本地客户端中，将 SSH 或 SFTP 客户端设为 [ShellRS 可执行文件](#调用-shellrs)，按 Xshell 或 WinSCP 的格式传入参数。`ssh://` 打开终端标签，`sftp://` 打开 SFTP 标签。

**通过命令行参数传入的密码会出现在本机进程列表中。** 以下示例中的用户名、密码、地址和标签名均为占位符。

```sh
ShellRS ssh://用户[:密码]@地址[:端口]
ShellRS -url ssh://用户[:密码]@地址[:端口] -newtab 标签名
ShellRS -newtab 标签名 会话文件.xsh
ShellRS sftp://用户[:密码]@地址[:端口]
ShellRS /sessionname=标签名 sftp://用户[:密码]@地址[:端口]
ShellRS /ini=… 用户@地址[:端口] /rawsettings PasswordPlain=密码
```

## 参数与会话文件

链接仅支持 `ssh://` 和 `sftp://`，端口默认为 22。参数名不区分大小写。

| 来源 | 参数 | 处理方式 |
| --- | --- | --- |
| Xshell | `-url` | 指定链接 |
| Xshell | `-newtab` | 指定标签名，省略时使用地址 |
| Xshell | `-newwin` | ShellRS 只使用一个窗口，忽略此参数 |
| WinSCP | `/sessionname=标签名` 或 `-sessionname=` | 指定标签名 |
| WinSCP | `/newinstance`、`/ini=nul` 等 | 忽略 |

**链接中的特殊字符**

用户名和密码可以使用 URL 转义，例如将 `@` 写成 `%40`。用户名也可直接包含 `@`，最后一个 `@` 之后才是地址。

- `ssh://` 兼容 Xshell。用户名和密码中的 `/`、`?`、`#` 可以不转义，例如 `ssh://账号@域名/目标地址/root/client:密码@堡垒机:端口`。
- `sftp://` 兼容 WinSCP。第一个 `/` 开始表示路径，用户名中的 `/` 必须写成 `%2F`。目前 ShellRS 忽略链接指定的远程目录，仍打开主目录。

**省略协议的 WinSCP 地址**

绿盟 OSMS 等堡垒机会传入 `用户@地址:端口`，并在 `/rawsettings` 后通过 `PasswordPlain=` 传入密码。ShellRS 按 SFTP 打开，用户名按原文使用，可包含 `#`。

如果地址中已有密码，优先使用该密码。否则，`PasswordPlain` 是 Base64 且解码结果为文本时，按 OSMS 格式解码。其余情况按 WinSCP 格式使用原值。

ShellRS 忽略 `/ini=`、`/hostkey=` 和 `/rawsettings` 的其他设置。首次连接仍需确认主机密钥，之后沿用信任记录。

**Xshell 会话文件**

绿盟 OSMS 等堡垒机也可以通过 `ShellRS -newtab 标签名 C:\…\会话.xsh` 打开 SSH 终端。ShellRS 在调用时立即读取 `.xsh` 文件，之后堡垒机可删除文件。同时提供链接和文件时，优先使用链接。

- 只支持 SSH 会话。仅读取协议、地址、端口、用户名和密码。端口默认 22，用户名可包含 `#` 等字符，终端类型和配色沿用 ShellRS 设置。
- OSMS 写入的密码按 Base64 解码。ShellRS 无法读取 Xshell 自己加密保存的密码，服务器要求时会提示输入。

## 外部连接

打开外部连接时，左侧主机列表自动收起。双击标签或按 ⌘B（其他平台 Ctrl+Shift+B）可展开。

外部连接不写入主机列表、开始页的「最近连接」或数据库。关闭全部关联终端和 SFTP 标签后，连接即被移除。标签菜单保留复制会话、打开 SFTP 和重新连接，不提供「编辑主机…」。

**连接和认证**

链接中的密码只保存在内存里，重连时可以复用，不写入钥匙串。未提供密码时，服务器要求密码才会弹出对话框。首次连接堡垒机时需要确认主机密钥，信任记录保存在 ShellRS 自己的 `known_hosts` 中。

部分堡垒机只支持[旧算法](hosts.md#旧算法)，例如只支持 aes128-cbc 的绿盟 OSMS。**允许旧算法的记录按堡垒机的「地址:端口」保存在本机，不参与同步，目前没有删除入口。** 确认需要兼容后，在首次连接提示中点击「允许旧算法并重新连接」。此后连接同一地址和端口时不再提示。标题栏的「临时连接」也遵循这条规则。

**单通道限制**

部分堡垒机会在同一连接打开第二个通道时断开整个会话。外部连接只使用一个通道。

- SFTP 标签本身只需一个通道。
- 终端不探测主机系统，标签显示名称首字母。右侧栏只提供「命令片段」和「AI 助手」。助手只能在终端中执行命令，无法读取文件。
- 历史命令、文件、tmux、Docker、Kubernetes、系统服务、进程管理、网络连接、系统监控和 GPU/NPU 需要额外通道，因此不可用。

## 调用 ShellRS

| 系统 | 堡垒机应调用的程序 | 注意事项 |
| --- | --- | --- |
| Windows | 安装目录中的 `shellrs.exe`（默认 `%LOCALAPPDATA%\Programs\ShellRS\shellrs.exe`），或便携版目录中的 `shellrs.exe` | 不要使用 PATH 中的 `shellrs.exe`，包括便携版 `bin` 中的副本。这些是外部 CLI |
| macOS | `/Applications/ShellRS.app/Contents/MacOS/shellrs` | 不要使用 `open -a ShellRS --args …`，程序已运行时系统会丢弃参数 |
| Linux | AppImage 本身，或便携版目录中的 `shellrs` | 直接调用对应程序 |

如果 ShellRS 已在运行，链接会交给已有窗口打开，窗口回到前台。协议不支持、缺少用户名或地址、端口无效、会话文件无法读取或文件中不是 SSH 会话时，通知会说明原因。

## 外部 CLI

运行 `shellrs hosts list` 可查看外部连接。JSON 中标记为 `"temporary": true`，表格的分组栏显示「（未保存）」。关联标签打开期间，Agent 可以使用同一个 ID 执行命令和传输文件。关闭所有关联标签后 ID 失效。即使再次打开同一台资产，也会分配新 ID。

默认情况下，每条命令都会使用链接中的用户名和密码重新登录。堡垒机只提供一次性令牌时，再次登录会被拒绝。此时可以用 [`shellrs exec --terminal`](external-cli.md#执行命令) 在已打开的终端中执行命令。
