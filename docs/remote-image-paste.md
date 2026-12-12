# 远程终端粘贴图片开发计划

issue #181 的后续，arshow 2026-12-12 的回复：Windows 上的 ShellRS，按 Ctrl+Shift+V 粘贴截图，Claude Code 提示 `no image over SSH · copy the file over, paste its path`。

本文是开发计划，写的是：
- 背景和原因
- 实现前要确认的事
- 行为、架构、测试和文档

**状态：还没开始实现。** 先向 arshow 确认他的情况就是下面说的，再照本文实现。实现时做法有变，先改本文。

## 背景

#181 第 2 点已经做了（0.1.23）：剪贴板里只有图片、没有文字时，粘贴替用户按 Ctrl+V，Claude Code、Codex 收到后自己读剪贴板里的图片（`src/terminal/terminal_view.rs` 的 `pasted`）。这只在本地终端里有用：

- Claude Code 跑在服务器上（经 SSH 登录）时，它读的是服务器的剪贴板，读不到用户电脑上的截图。它检测到 SSH 就提示「把文件传过去，再粘贴路径」，见它的更新日志：「Fixed pasting an image over SSH to a Linux machine doing nothing silently; the prompt now says to copy the file over and paste its path」。
- 能出这条提示，说明 ShellRS 的 Ctrl+V 已经送到了。ShellRS 这边没出错。
- 终端协议现在帮不上：有人请 Claude Code 支持 kitty 的剪贴板协议 OSC 5522，让终端把图片交给远程程序（anthropics/claude-code#42712），已关闭；它的更新日志里也没有支持。ShellRS 实现了这个协议也没人用。

所以照 Claude Code 自己的提示替用户做：在远程 SSH 终端里粘贴图片时，经这个终端自己的连接把图片传到服务器上，再把路径粘贴进终端。Claude Code 认出图片路径就显示成 `[Image #1]`（本地终端拖入文件时已经靠这一点），Codex 等也认路径。第三方工具 clipssh、sshshot、claude-paste 都是这么做的。

## 实现前先确认

### 向 arshow 确认

1. Claude Code 是在 ShellRS 的**远程终端标签**里跑的（从主机列表连上的），不是本地终端里自己敲 `ssh`、也不是 WSL。本地终端里敲 `ssh` 的，这个方案帮不上（ShellRS 不知道那条连接）。
2. ShellRS 版本、服务器系统（Linux 发行版）。
3. 服务器上能不能用 SFTP（「文件」右侧栏或 SFTP 标签能不能打开）。

### 要用户定的

下面带「倾向」的是计划里的默认做法，实现前请用户确认或改掉：

1. **默认开、不设开关。** 倾向如此：在远程终端里粘贴一张图片，除了传上去也没有别的有用的结果（Ctrl+V 只会换来 Claude Code 那条提示）。代价是普通 shell 里会多出一个路径和服务器上的一个文件。
2. **放在 `~/.cache/shellrs/clipboard/`。** 文件夹 0700，只有自己能读；比 `/tmp` 稳妥（多用户共用，还有符号链接的坑）。不读 `$XDG_CACHE_HOME`（SFTP 读不到环境变量）。
3. **每次上传时顺手删 7 天前的。** 只删这个文件夹里名字是 ShellRS 起的那种、修改时间早于 7 天的普通文件。Claude Code 粘贴时就把图片读进对话了，之后删掉不影响。
4. **Windows 服务器照旧发 Ctrl+V。** 已探测到系统是 Windows 的不上传：路径写法不同，Claude Code 在 Windows 上也不用 Ctrl+V。没探测到系统的（刚连上、探测失败）当 Unix。
5. **传完先用 exec 核对 shell 看得见这个文件。** 有的堡垒机 SFTP 和 shell 看到的不是同一个文件系统（如 JumpServer 的 SFTP 是虚拟目录），粘一个 shell 里不存在的路径没用。核对不了（exec 被拒）就不核对。

## 行为

### 什么时候上传

同时满足才上传，否则照现在发 Ctrl+V：

- 是远程终端标签，主机是 SSH：保存的主机或临时连接。外部连接、勾了「网络设备 / 受限 Shell」的主机（都只开一个通道）、Telnet、串口不算。
- 探测到的系统不是 Windows。
- 剪贴板里没有文字、有图片（`ClipboardEntry::Image`），格式不是 SVG。
- 粘贴的入口都算：⌘V / Ctrl+Shift+V（`paste_clipboard`）、右键菜单「粘贴」、系统输入法的粘贴（`InputHandler::paste`）。三处都经 `pasted()`。

本地终端不变，仍发 Ctrl+V（Windows 上见下面「Windows 本地终端的 Alt+V」）。

### 用户看到什么

1. 状态栏左边显示「正在把图片传到服务器…」，一直显示到传完。
2. 传完、核对过，把路径加一个空格粘贴进这个终端（括号粘贴，不回车）：同拖入文件，Claude Code 认出后显示 `[Image #1]`。
3. 状态栏改成「已上传图片，粘贴了它的路径」，3 秒后消失。

出错时：

- 传不上去（服务器不给 SFTP、没有权限、文件夹是符号链接、连接断了）：弹通知写原因，终端里什么也不输入。不再退回 Ctrl+V，那只会换来 Claude Code 的提示。
- 核对时 shell 里看不到这个文件：删掉它，通知说服务器上的 shell 看不到上传的文件。
- 传的过程中终端重新连接了（`generation` 变了）、关了或不收输入了：不粘贴，状态栏的提示收掉。文件留在服务器上，下次清理时删。
- 图片超过 20 MB（转换后）：不上传，通知说太大。

### 格式和文件名

- PNG、JPEG、GIF、WebP 原样传（Claude Code 收这几种）。BMP、TIFF、ICO、PNM 等先转成 PNG：Windows 截图在剪贴板里常常只有 `CF_DIB`，GPUI 读成 BMP（`gpui-pre-windows` 的 `clipboard.rs`）；macOS 上可能是 TIFF。SVG 不传，照旧 Ctrl+V。
- 文件名 `年月日-时分秒-4 位随机十六进制.扩展名`（本地时间，如 `20261212-153045-1a2b.png`），独占创建，撞名就换一个随机后缀再试一次。

### 广播

开着命令广播时，图片只传到当前终端、路径只粘贴到当前终端，不发给别的终端（路径只在这台服务器上有）。

## 架构

### SSH 核心：`crates/shellrs-ssh/src/sftp/paste.rs`（新）

```rust
pub struct PastedImage { pub bytes: Vec<u8>, pub extension: &'static str }

/// 传到 ~/.cache/shellrs/clipboard/<name>，返回完整路径。
pub async fn put_pasted_image(
    opener: &dyn SftpChannelOpener,
    image: PastedImage,
    name: String,          // 应用起的文件名（含扩展名）
    now: SystemTime,       // 清理旧文件用，测试好固定
) -> Result<RemotePath>
```

- 经 `SftpClient::on_channel(opener)` 开在终端自己的连接上，同右侧栏「文件」：走 `ssh/transport.rs` 的 `side_queue` 和 `answer_sftp`，通道带凭证（`outlive_shell` 认它），受「网络设备 / 受限 Shell」的拒绝（`ChannelError::ShellOnlySftp`）。
- 主目录：`canonicalize(".")`。
- 文件夹：`.cache`、`.cache/shellrs`、`.cache/shellrs/clipboard` 逐级 `lstat`，没有就 `mkdir`；最后一级新建后 `setstat` 成 0700。已有的最后一级必须是文件夹、不能是符号链接，否则报类型化错误。
- 清理：`read_dir` 这个文件夹，删名字符合上面格式、普通文件、修改时间早于 `now - 7 天` 的；单个删不掉不算失败。
- 写入：`open(path, create = true)`（`CREATE | EXCLUDE | WRITE`），按块 `write`，`close`。
- **只发 WinSCP 也发的请求**：REALPATH、LSTAT、MKDIR、SETSTAT、OPENDIR / READDIR、REMOVE、OPEN、WRITE、CLOSE，不用任何扩展、不用 `fsetstat`。在 `src/sftp/protocol_tests.rs` 的 `bastion_server` 上跑一遍守着。
- 失败是类型化的叶子错误（不产出文案），桌面在 `sftp/describe.rs` 翻译。

### 应用

- **注入**：`SftpTransportProvider` 加一个方法 `put_pasted_image(&self, channels: TerminalChannels, image, name) -> 回答`。真实现在后台线程上起单线程 tokio 运行时跑核心函数（同 `SshSftpTransport::run`），结果经通道交回；UI 定时轮询取结果（后台线程不直接唤醒前台任务）。UI 测试的替身只记下请求、回一个给定的路径或错误。
- **`TerminalView`**：加一个字段说图片怎么粘贴：`ImagePaste::Key`（默认，发 Ctrl+V）/ `ImagePaste::Upload`。`pasted()` 在 `Upload` 时交出图片，`TerminalView` 发 `TerminalEvent::PasteImage(图片)`，自己不发任何输入。再加一个只往这个终端粘贴文字的方法（经 `receive_input`，不发 `Input` 事件，所以不广播、也不触发「已粘贴 N 个字符」）。
- **`TerminalPanel`**（远程终端）：按上面的条件设 `ImagePaste`；收到 `HostOsDetected` 时重算（探测到 Windows 改回 `Key`）。收到 `PasteImage`：
  1. 在后台转换格式、查大小，起文件名；
  2. 记下 `generation`，经 provider 上传（`terminal.channels()`）；
  3. 核对：`TerminalView::exec` 跑 `sh -c 'test -f <路径>'` 一类的单行命令（经得过 bash、zsh、fish、csh，路径用单引号转义；用本机 `sh` 真跑的测试）；
  4. `generation` 没变、还收输入，就粘贴路径加一个空格。
  - 状态栏提示经新的面板事件交给工作区：`StatusNote::UploadingImage`（一直显示到下一条）、`StatusNote::ImageUploaded`（3 秒），文案在 `locales/workspace.yml`；失败的通知文案在 `locales/terminal.yml`。
- **路径的写法**：用 `terminal/local_shell.rs` 的 `dropped_path` 的 **Posix** 规则，在所有平台上都按 Posix 写：远程是 Unix，Windows 上的 ShellRS 也不能用本机的 Windows 规则（`QUOTING` 随本机平台）。要把那段拆出来给远程用。
- **格式转换**：直接依赖 `image`（0.25，`default-features = false`，开 `png`、`bmp`、`tiff`、`ico`、`pnm`）。它已经经 GPUI 编进来了，不多编新 crate；加之前核对 `Cargo.lock` 里的版本和特性。

## Windows 本地终端的 Alt+V（另一件事）

查这个问题时发现：Claude Code 在原生 Windows 上粘贴图片的键是 **Alt+V**（官方快捷键表 `code.claude.com/docs/en/interactive-mode`：`Ctrl+V` or `Cmd+V` (iTerm2) or `Alt+V` (Windows and WSL)；WSL 上两个都绑了）。所以 Windows 的本地终端里直接跑 Claude Code 时，ShellRS 替按的 Ctrl+V 多半没用。Codex 在 Windows 上有人说是 Ctrl+Alt+V（未核实）。

可以改成 Windows 本地终端发 Alt+V，但改之前要在 Windows 上实测 Claude Code 和 Codex 各收哪个键（开发机是 Mac，试不了）。和上传方案分开提交。

## 测试

- **核心**（`shellrs-ssh`，对本机 `sftp-server`，同其他 SFTP 协议测试）：
  - 第一次建好三级文件夹、最后一级 0700，第二次沿用；
  - 最后一级是符号链接或文件时拒绝；
  - 撞名时独占创建失败、报错；
  - 清理只删符合格式、早于 7 天的普通文件，留下别的文件、文件夹和新的；
  - 在 `bastion_server` 上跑一遍，没发它不收的请求。
- **应用单元测试**：
  - `pasted()` 在 `Key` / `Upload` 下的结果，有文字时都照常粘贴文字；
  - 远程路径在各平台都按 Posix 写（空格、引号、中文）；
  - BMP、TIFF 转成 PNG，PNG、JPEG 原样，SVG 不传；
  - 超过 20 MB 拒绝；
  - 核对命令用本机 `sh` 真跑（存在 / 不存在 / 路径带单引号）。
- **UI 测试**（`tests/ui/`，替身 provider）：
  - SSH 远程终端粘贴图片：provider 收到请求，终端的假传输收到「括号粘贴的路径 + 空格」，状态栏先后两条提示；
  - 本地终端、Telnet、外部连接、「网络设备 / 受限 Shell」、探测到 Windows 的主机：照旧收到 Ctrl+V（`0x16`），provider 没被调用；
  - 上传失败：弹通知，终端什么也没收到；
  - 上传期间重新连接：终端什么也没收到；
  - 开着广播：只有当前终端收到路径。
- **手动**：从 macOS 和 Windows 上的 ShellRS 连一台装了 Claude Code 的 Linux，截图后粘贴，看到 `[Image #1]`，Claude Code 能描述图片内容；再连一台 Codex 试一次。

## 文档

- 三份手册 `docs/manual/{zh,en,ja}/terminal.md` 的「剪贴板与 Shift+Enter」里「粘贴图片」一条：分本地终端（替你按 Ctrl+V）和远程 SSH 终端（传到 `~/.cache/shellrs/clipboard/` 再粘贴路径，7 天后删），写明不上传的情况（外部连接、网络设备、Telnet、串口、Windows 服务器）和本地终端里敲 `ssh` 帮不上。
- `CLAUDE.md` 的「拖文件到本地终端」（issue #181）那条加上这个决定。
- 更新日志由改版本号的提交写。
