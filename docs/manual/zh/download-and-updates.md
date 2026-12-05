---
title: "下载与更新"
description: "ShellRS 启动 30 秒后检查一次有没有新版本，之后每 6 小时检查一次。有新版本就在后台下载并校验，完成后标题栏右上角出现绿色的更新按钮。"
sidebar:
  order: 140
---

安装包在 [GitHub Releases](https://github.com/since2006/shell-rs/releases)：

| 系统 | 首次安装 | 自动更新 |
|---|---|---|
| macOS（Apple Silicon、Intel 各一个包） | DMG，把 ShellRS 拖进「应用程序」 | 支持 |
| Windows x64 | 安装程序，按当前用户安装到 `%LOCALAPPDATA%\Programs\ShellRS`，不需要管理员 | 支持 |
| Windows x64 便携版 | zip，解压到任意可写的文件夹即可运行，数据在旁边的 `data` 里（见下文「Windows 便携版」） | 支持 |
| Linux x64 | AppImage | 支持 |
| Linux ARM64（aarch64） | AppImage | 支持 |
| Linux 便携版（x64、ARM64 各一个） | tar.gz，解压到任意可写的文件夹，运行里面的 `shellrs`，数据在旁边的 `data` 里（见下文「Linux 便携版」） | 支持 |

Linux 的 AppImage 和便携版都需要 glibc 2.31 以上（Ubuntu 20.04、Debian 11 及更新的版本），x64 和 ARM64 一样。

ShellRS 启动 30 秒后检查一次有没有新版本，之后每 6 小时检查一次。有新版本就在后台下载并校验，完成后标题栏右上角出现绿色的更新按钮。点开后，「查看更新内容」打开官网的更新日志，「重启并安装」换成新版本并重新打开。重启会断开已打开的连接、停止传输（续传进度保留）和端口转发，对话框里会写明具体有哪些。

「设置 › 关于」里的「应用更新」只有三行：

- **当前版本**：下面写着现在的状态（已是最新、正在下载、已下载等），右边是版本号和一个按钮：平时是「检查更新」，下载好之后变成「重启并安装…」。构建号和平台在版本号的悬停提示里。
- **更新渠道**：稳定版适合日常使用；Beta 可以提前收到测试版本，稳定版发布时也会收到。切换后马上按新渠道检查（关掉自动升级时等你手动检查）。
- **自动升级**：关掉之后只在手动检查时才联网，发现新版本时由你决定是否下载。

- **校验**：更新清单由 ShellRS 的发布密钥签名，安装包按清单里的大小和 SHA-256 核对，任何一步对不上都不会安装。macOS 上还会核对新版本的开发者签名。
- **隐私**：检查更新只发送 ShellRS 的版本号、操作系统和 CPU 架构，不发送任何能识别这台电脑或用户的信息。匿名使用统计见「隐私」一节。
- **不能自动更新的情况**：从 DMG 里直接运行、没有放进「应用程序」文件夹、对安装位置没有写权限、Linux 上既不是用 AppImage 运行、也不是便携版，Windows 上既不是用安装程序装的、也不是便携版，或者是自己编译的开发构建。这时「关于」页会说明原因，有新版本时给出「前往下载页」。
- **退回旧版本**：数据库在升级到新结构之前会备份成 `shellrs.db.v<旧版本>.bak`。旧版本打开新结构的数据库时会拒绝打开，以免把新版本保存的数据弄乱；需要退回时，把备份改名回 `shellrs.db`。

## Windows 便携版

便携版是一个 zip（`ShellRS-<版本>-windows-x86_64-portable.zip`），里面是 `shellrs.exe`、`shellrs-cli.exe`、本地终端用的 `conpty.dll` 和 `OpenConsole.exe`，以及一个空的 `data` 文件夹，解压后运行 `shellrs.exe` 即可，不用安装。`shellrs.exe` 旁边有 `data` 文件夹的就是便携版：主机、凭据、设置、`known_hosts`、粘贴和生成的私钥、窗口位置和更新的下载都在 `data` 里，不写 `%APPDATA%`。「关于」页版本号的悬停提示里写着「便携版」。

- 先解压再运行：在 zip 里直接打开 `shellrs.exe` 时旁边没有 `data`，会当成普通的一份，数据写进 `%APPDATA%\shellrs`。
- 放在自己能写入的文件夹里，比如 `D:\Tools\ShellRS` 或 U 盘；不要放进 `Program Files`，也不要放进 OneDrive 这类会同步的文件夹。文件夹不能写入时不能自动更新，「前往下载页」给的是便携版的 zip。
- 不要改 `shellrs.exe` 的名字（更新换的是这个名字的文件），也不要删掉 `data`（没有它就不再是便携版）。在安装版的目录里建 `data` 不会让它变成便携版（卸载会删掉整个安装目录）。
- 自动更新和安装版一样在后台下载、校验；「重启并安装」或退出时换掉 zip 里的那些文件（`shellrs.exe`、`shellrs-cli.exe` 等），`data` 和 `bin` 不动。换下来的旧文件改名成 `.shellrs.exe.old-…` 这样的隐藏名字，新版本启动后删掉。
- 同一个便携版文件夹同一时间只给一个 Windows 账户用。它和安装版可以同时运行，各用各的数据，任务栏上也是两个按钮。
- **从安装版搬过来**：退出两边的 ShellRS，把 `%APPDATA%\shellrs` 里的文件拷进便携版的 `data`。粘贴和生成的私钥自动改指向 `data\keys` 里的那份；在同一台电脑上，保存的密码照样能用。
- **留在这台电脑上的**：
  - 密码和私钥口令照旧存进 Windows 凭据管理器，不随文件夹走：换一台电脑要重新输入；在别人的电脑上保存过的密码会留在那台电脑上，不想留就把密码留空（每次连接时询问）。它和安装版共用一份：在一边删掉主机或凭据、改了地址或用户名，可能清掉另一边还在用的密码，那边下次连接时会再问一次。
  - 安装外部 CLI 时加进用户 PATH 的那一项，以及 Agent Skills（在用户目录下）。
  - 第一次发系统通知时，Windows 在注册表里记下的通知身份（`HKCU\Software\Classes\AppUserModelId\com.shellrs.ShellRS.Portable`）。

## Linux 便携版

便携版是一个 tar.gz（x64 的是 `ShellRS-<版本>-linux-x86_64-portable.tar.gz`，ARM64 的是 `ShellRS-<版本>-linux-aarch64-portable.tar.gz`），解开就能运行，不需要 AppImage 用的 FUSE，适合运行不了 AppImage 的系统。解开后是一个 `ShellRS` 文件夹，里面是程序 `shellrs` 和一个空的 `data` 文件夹：

```sh
tar -xzf ShellRS-<版本>-linux-x86_64-portable.tar.gz
./ShellRS/shellrs
```

`shellrs` 旁边有 `data` 文件夹的就是便携版：主机、凭据、设置、`known_hosts`、粘贴和生成的私钥、窗口位置和更新的下载都在 `data` 里，不写 `~/.local/share/shellrs`。「关于」页版本号的悬停提示里写着「便携版」。它和 AppImage 一样只带 ShellRS 自己，显卡驱动、字体这些用系统的，对系统的要求也一样。

- 放在自己能写入的文件夹里，比如 `~/Apps/ShellRS` 或 U 盘。文件夹不能写入时不能自动更新，「前往下载页」给的是便携版的 tar.gz。
- 不要改 `shellrs` 的名字（更新换的是这个名字的文件），也不要删掉 `data`（没有它就不再是便携版）。
- 自动更新和 AppImage 一样在后台下载、校验；「重启并安装」或退出时换掉 `shellrs`，`data` 不动。换下来的旧程序改名成 `.shellrs.old-…` 这样的隐藏名字，新版本启动后删掉。
- 同一个便携版文件夹同一时间只给一个用户用。它和 AppImage 可以同时运行，各用各的数据。
- **从 AppImage 搬过来**：退出两边的 ShellRS，把 `~/.local/share/shellrs` 里的文件拷进便携版的 `data`。粘贴和生成的私钥自动改指向 `data/keys` 里的那份；在同一台电脑上，保存的密码照样能用。
- **留在这台电脑上的**：
  - 密码和私钥口令照旧存进系统的钥匙串（Secret Service），不随文件夹走：换一台电脑要重新输入；在别人的电脑上保存过的密码会留在那台电脑上，不想留就把密码留空（每次连接时询问）。它和 AppImage 共用一份：在一边删掉主机或凭据、改了地址或用户名，可能清掉另一边还在用的密码，那边下次连接时会再问一次。
  - 安装外部 CLI 时建的链接 `~/.local/bin/shellrs`（指向这份便携版的 `shellrs`，移动文件夹后要再安装一次），以及 Agent Skills（在用户目录下）。
