---
title: "从堡垒机打开（外部连接）"
description: "JumpServer 等堡垒机的本地客户端可以像调用 Xshell、WinSCP 一样调用 ShellRS 打开终端或 SFTP：支持的参数和会话文件、外部连接的特点和调用方式。"
sidebar:
  order: 80
---

JumpServer 等堡垒机的本地客户端可以像调用 Xshell 一样调用 ShellRS 打开终端，也可以像调用 WinSCP 一样调用它打开 SFTP：把 ShellRS 设成 SSH 客户端或 SFTP 客户端，参数照 Xshell 或 WinSCP 的写法填。ShellRS 收到 `ssh://` 链接就打开一个终端标签连过去，收到 `sftp://` 链接就打开一个 SFTP 标签：

```sh
ShellRS ssh://用户[:密码]@地址[:端口]
ShellRS -url ssh://用户[:密码]@地址[:端口] -newtab 标签名
ShellRS -newtab 标签名 会话文件.xsh
ShellRS sftp://用户[:密码]@地址[:端口]
ShellRS /sessionname=标签名 sftp://用户[:密码]@地址[:端口]
ShellRS /ini=… 用户@地址[:端口] /rawsettings PasswordPlain=密码
```

## 参数与会话文件

- 认得 Xshell 的 `-url`（链接）、`-newtab`（标签名，没给就用地址）和 `-newwin`（忽略：ShellRS 只有一个窗口），以及 WinSCP 的 `/sessionname=标签名`（也可以写成 `-sessionname=`），不分大小写；`/newinstance`、`/ini=nul` 等别的选项忽略。只支持 `ssh://` 和 `sftp://`，端口默认 22。用户名和密码里的特殊字符可以按 URL 的规则转义（`@` 写成 `%40`）；用户名里本身带 `@` 也行，最后一个 `@` 后面才是地址。`ssh://` 链接同 Xshell，用户名和密码里不转义的 `/`、`?`、`#` 也照收，如 `ssh://账号@域名/目标地址/root/client:密码@堡垒机:端口`；`sftp://` 链接同 WinSCP，第一个 `/` 起是路径，用户名里的 `/` 要写成 `%2F`。`sftp://` 链接里的路径（WinSCP 用它指定打开哪个目录）目前不认，远程一侧照常打开主目录。
- **不带 `sftp://` 的 WinSCP 地址**：绿盟 OSMS 等堡垒机调用 WinSCP 时只写 `用户@地址:端口`（WinSCP 默认按 SFTP 打开），密码放在 `/rawsettings` 后面的 `PasswordPlain=` 里。ShellRS 同样打开一个 SFTP 标签；用户名照原样用，带 `#` 也行。`PasswordPlain` 是 Base64 且解出来是文字时按 OSMS 的写法解码，否则同 WinSCP 原样当密码；地址里自己带了密码时用地址里的。`/ini=`、`/hostkey=` 等其他开关和 `/rawsettings` 的其余设置忽略，主机密钥照常第一次确认、之后记住。
- **Xshell 会话文件**：绿盟 OSMS 等堡垒机把要连的主机写进一个 Xshell 会话文件（`.xsh`），再调用 `ShellRS -newtab 标签名 C:\…\会话.xsh`。ShellRS 只读其中的协议、地址、端口、用户名和密码，打开一个终端标签，同 `ssh://` 链接；终端类型、配色等照 ShellRS 自己的设置。只支持 SSH 会话，端口默认 22；用户名照原样用，带 `#` 等字符也行。密码按 OSMS 的写法当 Base64 读；Xshell 自己保存的会话里的密码是加密的，读不出来，服务器要密码时弹框问。会话文件由被调用的 ShellRS 当场读，之后堡垒机删掉它也没关系；同时给了链接时用链接。

## 外部连接

- **标签占满窗口**：打开外部连接时，左侧的主机列表自动收起（同 ⌘B），双击标签即可展开，也可以按 ⌘B（其他平台 Ctrl+Shift+B）。
- **外部连接，不保存**：不进主机列表、开始页的最近连接和数据库；它的终端和 SFTP 标签都关掉后就没了。标签的菜单里没有「编辑主机…」，其余（复制会话、打开 SFTP、重新连接）和保存的主机一样。
- **只用一个通道**：很多堡垒机在同一条连接上又开一个通道时会结束整个会话。SFTP 标签本来就只开一个；终端则不探测主机系统（标签上显示名称的首字母），右侧栏只有「命令片段」和「AI 助手」（它的命令总是在终端中执行，也不能读文件），历史命令、文件、tmux、Docker、Kubernetes、系统服务、进程管理、网络连接、系统监控和 GPU/NPU 都要另开通道，这里不提供。
- 链接里的密码只留在内存里，不进钥匙串，重新连接时照样用它；没带密码时，服务器要密码就弹框问。第一次连到某台堡垒机要信任它的主机密钥，记在 ShellRS 自己的 `known_hosts` 里，下次不再问。
- **只支持旧算法的堡垒机**（如只支持 aes128-cbc 的绿盟 OSMS）：第一次连接会提示服务器只支持旧算法，点「允许旧算法并重新连接」即可连上（算法的说明见「主机列表」一节的「高级设置」）。允许按堡垒机的「地址:端口」记在本机，之后堡垒机再拉起 ShellRS 就直接连上，不再提示；不跟着同步，第一版没有删除的入口。从标题栏打开的「临时连接」也一样。

## 调用 ShellRS

- ShellRS 已经在运行时，链接交给正在运行的那个打开，窗口调到前面，不会再起一个 ShellRS。链接有问题（不是 `ssh://` 或 `sftp://`、没有用户名或地址、端口不对）或会话文件读不了、不是 SSH 会话时，ShellRS 弹通知说明原因。
- 堡垒机要调用的程序：
  - Windows：安装目录里的 `shellrs.exe`（默认 `%LOCALAPPDATA%\Programs\ShellRS\shellrs.exe`），便携版是便携版文件夹里的 `shellrs.exe`。不要用 PATH 里的 `shellrs.exe`（包括便携版 `bin` 里的那个）：那是外部 CLI 的副本。
  - macOS：`/Applications/ShellRS.app/Contents/MacOS/shellrs`。不要用 `open -a ShellRS --args …`：ShellRS 已在运行时，系统会把参数丢掉。
  - Linux：AppImage 本身，便携版是便携版文件夹里的 `shellrs`。

## 外部 CLI

- 外部 CLI 的 `shellrs hosts list` 也列出外部连接（JSON 里 `"temporary": true`，表格的分组一栏写「（未保存）」），标签开着时 Agent 可以用它的 ID 执行命令、传输文件，这期间 ID 不变，可以一直用。标签关掉后 ID 失效；堡垒机再拉起一次（即使是同一台资产）是新的外部连接，ID 也是新的。和保存的主机一样，每条命令都用链接里的用户名和密码重新登录一次；堡垒机给的若是只能用一次的令牌，这次登录会被拒绝，这时改用 `shellrs exec --terminal`，在外部连接已打开的终端里执行命令（见「外部 CLI」）。
- 命令行参数里的密码在本机的进程列表里看得到，这是堡垒机这样传参本身的问题。
