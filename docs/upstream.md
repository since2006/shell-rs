# 等上游更新的事

[返回 README](../README.zh-CN.md)

问题出在我们依赖的库里、要等它们修好或发版才能了结的事，都记在这里。每次升级 gpui-kit 或 russh-sftp 前后过一遍：上游发了版就跟进、验证，做完把那一节删掉，并回复对应的 issue。

状态核对于 2026-12-25，当时用的是 gpui-kit 0.12.0（gpui-pre 0.3.15）、russh-sftp 3.0.0。

| 事情 | 我们的 issue | 上游 | 上游状态 | 我们现在 |
|---|---|---|---|---|
| [Windows：从最小化恢复后内容被截断](#windows从最小化恢复后内容被截断) | [#236](https://github.com/since2006/shell-rs/issues/236) | [gpui#492](https://github.com/zed-industries/gpui/pull/492) | PR 未合并 | 没修，等上游 |
| [Linux X11：有时完全用不了输入法](#linux-x11有时完全用不了输入法) | [#72](https://github.com/since2006/shell-rs/issues/72) | [gpui#124](https://github.com/zed-industries/gpui/issues/124)、[gpui#895](https://github.com/zed-industries/gpui/pull/895) | PR 未合并 | 自己打了补丁 |
| [Linux X11：fcitx 4 输入中文时崩溃](#linux-x11fcitx-4-输入中文时崩溃) | [#207](https://github.com/since2006/shell-rs/issues/207) | [gpui#831](https://github.com/zed-industries/gpui/issues/831)、[gpui#220](https://github.com/zed-industries/gpui/issues/220) | 未修 | 自己打了补丁 |
| [SFTP：文件名不是 UTF-8 的项目只能看](#sftp文件名不是-utf-8-的项目只能看) | [#117](https://github.com/since2006/shell-rs/issues/117) | [russh-sftp#42](https://github.com/AspectUnk/russh-sftp/issues/42) | **4.0.0 已支持** | 可以做了，还没升级 |
| [「状态」的图标](#状态的图标) | [#220](https://github.com/since2006/shell-rs/issues/220) | gpui-kit 带的 Lucide 图标 | 1.1.0 里还没有 | 自己带了一份 |

## 升级 gpui-kit 时注意

gpui-kit 1.1.0 不再用 `gpui-pre`，改用 Zed 官方发布的 `gpui` 0.3.0，平台代码也换了 crate 名（`gpui-pre-linux` → `gpui_platform_linux`，`gpui-pre-windows` → `gpui_platform_windows`）。`[patch.crates-io]` 按 crate 名和版本匹配，升级后 `vendor/` 里的两个补丁都不会再生效，而 0.3.0 里这两个输入法问题都还在，要照新 crate 重新打。做法见 [`vendor/README.md`](../vendor/README.md)。

## Windows：从最小化恢复后内容被截断

- **现象**：窗口右侧或下方有一块没有内容，透出桌面；标题栏按钮看不见，文字从中间截断。
- **原因**：窗口最小化后以另一个大小恢复时，GPUI 只按新大小重新排版，没有调整画布（swap chain）的大小。代码在 `gpui-pre-windows` 的 `src/events.rs`，`handle_size_msg`。
- **受影响的版本**：`gpui-pre-windows` 0.3.15、0.3.16，`gpui_platform_windows` 0.3.0。
- **复现**：把窗口调成较小的普通窗口，最小化，按住 Shift 右键点任务栏图标，选「最大化」。
- **临时办法**：拖一下窗口边缘改变大小；最大化时先还原。只移动窗口没有用。
- **上游更新后**：升级到带这个修复的版本，按上面的步骤验证，回复并关闭 #236。

## Linux X11：有时完全用不了输入法

- **现象**：fcitx5 等输入法开着，ShellRS 里却切换不了，只能打出字母，重新打开才可能恢复。
- **原因**：和输入法的握手完成前窗口就拿到了焦点，GPUI 照样发请求，被拒后丢掉整个输入法连接，不再重连。
- **我们的补丁**：`vendor/gpui-pre-linux`，握手完成前什么都不发。原理和复现办法见 [`vendor/README.md`](../vendor/README.md)。
- **上游**：gpui#895 让 GPUI 出错后重新连接输入法。直接针对握手时序的是 [zed#63226](https://github.com/zed-industries/zed/pull/63226) 和 [zed#59665](https://github.com/zed-industries/zed/pull/59665)，也都没合并；GPUI 已经搬到 `zed-industries/gpui` 仓库，这两个 PR 未必还会合并。我们自己还没给上游提过 PR。
- **上游更新后**：去掉补丁，按 `vendor/README.md` 的办法复现，确认没问题再删 `vendor/gpui-pre-linux` 和 `Cargo.toml` 里对应的那一行。gpui#895 是另一种修法，不能只看它合并了就删。

## Linux X11：fcitx 4 输入中文时崩溃

- **现象**：在银河麒麟 V10、统信等用 fcitx 4 或搜狗输入法的系统上，一打中文 ShellRS 就退出。
- **原因**：输入法交来的中文是 GB2312 编码，GPUI 用的 `zed-xim` 0.4.0-zed 解不了，又直接 panic。
- **我们的补丁**：`vendor/zed-xim`，换成能解 GB2312 的 `xim-ctext` 0.5.1；仍解不了的只丢掉那次输入，不崩溃。
- **上游**：`gpui_platform_linux` 0.3.0 用的 `zed-xim` 0.3.0 已经认 GB2312，还差两处：解不了时照样 panic（gpui#831），中英文混着的词组会丢掉后面的英文字母（gpui#220）。
- **上游更新后**：两处都修好才能删 `vendor/zed-xim` 和 `Cargo.toml` 里对应的那一行。

## SFTP：文件名不是 UTF-8 的项目只能看

- **现象**：老堡垒机、老服务器上 GBK 编码的文件名显示成 `�`，只能看，不能打开、下载、改名或删除。主机的「编码格式」目前也只管终端，不管 SFTP。
- **原因**：russh-sftp 3.0.0 把文件名转成字符串时丢掉了原始字节，没法再用它向服务器指明是哪个文件。
- **上游**：russh-sftp 4.0.0（2026-11-21）的文件名和路径改用 `SftpString`，保留原始字节。**不用再等，也不用自己打补丁了。**
- **要做的**：根目录和 `crates/shellrs-ssh` 的 `Cargo.toml` 都锁在 `=3.0.0`，一起升到 4.0.0；这是大版本，接口有变。然后让 SFTP 的路径保留原始字节，并按主机的「编码格式」显示和输入文件名。

## 「状态」的图标

- **情况**：「状态」用的 Lucide 图标 `monitor-activity` 比 gpui-kit 带的 Lucide 1.43.0 新，所以自己带了一份（`assets/icons/lucide/monitor-activity.svg`）。不影响用户。
- **上游更新后**：gpui-kit 的图标里有了它，就改用 `ExtraIcons`，删掉自带的那份（`src/app/assets.rs` 的 `LUCIDE_ICONS`）。
