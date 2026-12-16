---
title: "下载与更新"
description: "按系统和处理器选择安装包，检查和安装更新。使用 Windows 或 Linux 便携版时，了解哪些文件可以迁移、哪些凭据留在本机。"
sidebar:
  order: 140
---

从 [GitHub Releases](https://github.com/since2006/shell-rs/releases) 下载与操作系统和处理器匹配的安装包。Linux 的 AppImage 和便携版都要求 glibc 2.31 或更高版本（如 Ubuntu 20.04、Debian 11 及更新版本），x64 和 ARM64 的要求相同。

| 系统 | 首次安装 | 自动更新 |
| --- | --- | --- |
| macOS（Apple Silicon、Intel） | 选择对应处理器的 DMG，打开后将 ShellRS 拖入「应用程序」 | 支持 |
| Windows x64 | 运行安装程序，按当前用户安装到 `%LOCALAPPDATA%\Programs\ShellRS`，无需管理员权限 | 支持 |
| Windows x64 [便携版](#windows-便携版) | 将 zip 解压到可写文件夹后运行，数据保存在同目录的 `data` 中 | 支持 |
| Linux x64 | AppImage | 支持 |
| Linux ARM64（aarch64） | AppImage | 支持 |
| Linux [便携版](#linux-便携版)（x64、ARM64） | 将 tar.gz 解压到可写文件夹，运行其中的 `shellrs`，数据保存在同目录的 `data` 中 | 支持 |

**检查和安装更新**

默认情况下，ShellRS 在启动 30 秒后检查更新，之后每 6 小时检查一次。发现新版本时，ShellRS 会在后台下载并校验安装包。校验通过后，标题栏右上角会出现绿色更新按钮。

**重启会断开连接，停止传输和端口转发。** 传输的续传进度会保留。请先核对对话框中列出的连接、传输和转发，再确认安装。

1. 点击绿色更新按钮。选择「查看更新内容」可打开官网更新日志。
2. 选择「重启并安装」。确认后，ShellRS 会安装新版本并重新打开。

在「设置 › 关于 › 应用更新」中可以手动检查更新或更改更新方式。

| 选项 | 用途 |
| --- | --- |
| 当前版本 | 查看版本号和更新状态。悬停在版本号上可查看构建号和平台。点击「检查更新」手动检查，下载完成后按钮变为「重启并安装…」 |
| 更新渠道 | 稳定版适合日常使用。Beta 渠道同时接收测试版和稳定版。切换渠道后立即检查更新，关闭自动升级后则需要手动检查 |
| 自动升级 | 关闭后，只有手动检查更新时才会连接更新服务器。发现新版本后可自行决定是否下载 |

ShellRS 使用发布密钥验证更新清单的签名，再按清单核对安装包大小和 SHA-256。macOS 还会检查开发者签名。任一步校验失败都不会安装。

检查更新只发送 ShellRS 的版本号、操作系统和 CPU 架构，不发送能识别电脑或用户的信息。匿名使用统计见[隐私](privacy.md)。

**无法自动更新时**

先查看「关于」页显示的原因。以下情况需要手动更新，有新版时可点击「前往下载页」。

- macOS 直接从 DMG 运行，或应用没有放在「应用程序」文件夹。
- Windows 使用安装版和便携版以外的构建，或 Linux 使用 AppImage 和便携版以外的构建。
- 当前账户没有安装位置的写权限，或正在运行自行编译的开发构建。

**退回旧版本前请保留当前数据库。** 数据库结构升级前，ShellRS 会创建备份 `shellrs.db.v<旧版本>.bak`。旧版拒绝打开新版结构的数据库。需要退回时，退出 ShellRS，保存好当前数据库，再将对应备份改名为 `shellrs.db`。恢复后只能看到备份时已有的数据。

## Windows 便携版

下载 `ShellRS-<版本>-windows-x86_64-portable.zip`。压缩包包含 `shellrs.exe`、`shellrs-cli.exe`、本地终端使用的 `conpty.dll` 和 `OpenConsole.exe`，以及空的 `data` 文件夹。

**请先解压整个压缩包。** 直接在 zip 内运行 `shellrs.exe` 时，程序找不到旁边的 `data`，会将数据写入 `%APPDATA%\shellrs`。

1. 将压缩包解压到可写目录，例如 `D:\Tools\ShellRS` 或 U 盘。不要使用 `Program Files` 或 OneDrive 等自动同步的文件夹。
2. 保留 `data` 目录和原程序名，运行 `shellrs.exe`。将指针悬停在「关于」页的版本号上，确认显示「便携版」。

主机、凭据、设置、`known_hosts`、粘贴和生成的私钥、窗口位置及下载的更新都保存在 `data` 中，不写入 `%APPDATA%`。删除 `data` 后程序将不再以便携版运行。不要在安装目录中创建 `data` 来转换版本，安装版不会因此变为便携版，卸载还会删除整个安装目录。

**迁移安装版数据**

同一个便携版文件夹同一时间只能由一个 Windows 账户使用。便携版和安装版可以同时运行，各用独立的数据目录，任务栏显示两个按钮。

1. 退出安装版和便携版 ShellRS。
2. 将 `%APPDATA%\shellrs` 中的文件复制到便携版的 `data`。粘贴和生成的私钥会自动指向 `data\keys` 中的副本，同一台电脑上保存的密码仍可使用。

**留在本机的数据**

- 密码和私钥口令保存在 Windows 凭据管理器中，换电脑后需要重新输入。在他人电脑上使用时，如不希望留下密码，请将密码留空，每次连接时再输入。
- 安装版和便携版共用凭据管理器。在其中一版删除主机或凭据、更改地址或用户名，可能清除另一版仍在使用的密码。下次连接时需要重新输入。
- 安装外部 CLI 时添加的用户 PATH 条目和用户目录中的 Agent Skills 不随文件夹迁移。
- Windows 首次发送系统通知时，会在注册表中记录通知身份（`HKCU\Software\Classes\AppUserModelId\com.shellrs.ShellRS.Portable`）。

**更新便携版**

更新程序按原文件名替换文件，请勿重命名 `shellrs.exe`。便携版在后台下载并校验更新。选择「重启并安装」或退出时，程序替换 `shellrs.exe`、`shellrs-cli.exe` 等文件，保留 `data` 和 `bin`。旧文件会临时改为 `.shellrs.exe.old-…` 这样的隐藏名称，新版本启动后删除。

目录不可写时无法自动更新。「前往下载页」提供便携版 zip。

## Linux 便携版

无法使用 AppImage 时，可以选择无需 FUSE 的便携版。x64 使用 `ShellRS-<版本>-linux-x86_64-portable.tar.gz`，ARM64 使用 `ShellRS-<版本>-linux-aarch64-portable.tar.gz`。两个版本都使用系统的显卡驱动和字体，其他系统要求与 AppImage 一致。

在可写目录（如 `~/Apps/ShellRS` 或 U 盘）中解压。以下示例适用于 x64，请将 `<版本>` 替换为实际版本号。

```sh
tar -xzf ShellRS-<版本>-linux-x86_64-portable.tar.gz
./ShellRS/shellrs
```

解压后的 `ShellRS` 文件夹包含程序 `shellrs` 和空的 `data` 文件夹。将指针悬停在「关于」页版本号上，确认显示「便携版」。

保留原程序名和旁边的 `data` 文件夹。更新程序依赖原文件名，删除 `data` 会使程序不再以便携版运行。主机、凭据、设置、`known_hosts`、粘贴和生成的私钥、窗口位置及下载的更新都保存在 `data` 中，不写入 `~/.local/share/shellrs`。

**迁移 AppImage 数据**

同一便携版目录同一时间只能由一个用户使用。便携版与 AppImage 可以同时运行，各用独立的数据目录。

1. 退出 AppImage 和便携版 ShellRS。
2. 将 `~/.local/share/shellrs` 中的文件复制到便携版的 `data`。粘贴和生成的私钥自动指向 `data/keys` 中的副本，同一台电脑上保存的密码仍可使用。

**留在本机的数据**

- 密码和私钥口令保存在系统钥匙串（Secret Service）中，换电脑后需要重新输入。在他人电脑上使用时，如不希望留下密码，请将密码留空，每次连接时再输入。
- 便携版和 AppImage 共用钥匙串。在其中一版删除主机或凭据、更改地址或用户名，可能清除另一版仍在使用的密码。下次连接时需要重新输入。
- Agent Skills 保存在用户目录中。安装外部 CLI 时创建的 `~/.local/bin/shellrs` 链接指向这份便携版的 `shellrs`。移动文件夹后需要重新安装 CLI。

**更新便携版**

ShellRS 在后台下载并校验更新。选择「重启并安装」或退出时，只替换 `shellrs`，保留 `data`。旧程序临时改名为 `.shellrs.old-…`，新版本启动后删除。目录不可写时无法自动更新，「前往下载页」提供便携版 tar.gz。
