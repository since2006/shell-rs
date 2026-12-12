# 打了补丁的上游 crate

这里是从 crates.io 原样复制、再改了几行的上游 crate，经根目录 `Cargo.toml` 的 `[patch.crates-io]` 替换原来的那个。它们不是 workspace 的成员（`exclude = ["vendor"]`），不跑我们的测试、clippy 和 fmt。改动处都标着 `ShellRS patch`，`grep -rn "ShellRS patch" vendor` 能找全。

升级 gpui-kit 时，如果它换了这里某个 crate 的版本，`[patch]` 会因为版本对不上而不再生效（cargo 会警告 `patch ... was not used`）：照新版本重新复制一份、把补丁合进去；上游已经修好的就删掉这个目录和 `[patch]` 那一行。

## gpui-pre-linux 0.3.15

GPUI 的 Linux 平台（Zed 的 `gpui_linux`，快照自 zed@a36d485），Apache-2.0，见 `gpui-pre-linux/LICENSE-APACHE`。

**X11 上有时完全用不了输入法（issue #72）。** GPUI 启动时就开始和输入法（fcitx5 等的 XIM 服务）握手，要来回好几次。桌面上窗口一出现就被窗口管理器给了焦点，握手还没完成时，GPUI 照样发「建输入上下文」（`enable_ime`），失去焦点时发「重置」（`reset_ime`），画每一帧时发「更新候选框位置」（`update_ime_position`），用的输入法和输入上下文的 id 都还是 0。服务器拒绝后，GPUI 的事件循环把整个 XIM 连接丢掉、不再重连，这一次运行里切换输入法、从托盘选拼音都没用。撞不撞上取决于时序：Zed 窗口出现得晚，通常碰不上；ShellRS 的窗口出现得快，换个窗口管理器、AppImage 还是解包运行，结果都可能不同。

补丁：`X11ClientState::xim_connected` 判断握手是否完成，上面三处在完成前什么都不发。握手前就拿到焦点的窗口不会漏掉：`FocusIn` 已经记下了窗口，握手最后一步（`handle_get_im_values`）给它建输入上下文。

在 Docker 里复现：X11（Xvfb）+ metacity + fcitx5，先起 fcitx5、再开 ShellRS，由窗口管理器给焦点，按 Ctrl+Space 打拼音；没打补丁时打出来的是字母，fcitx5 的日志（`--verbose='*=5'`）里 `XIM_CREATE_IC` 出现在 `XIM_GET_IM_VALUES` 之前，之后再没有请求。

上游（Zed）合并修复后删掉这一份。

## zed-xim 0.4.0-zed

GPUI 在 X11 上用的 XIM 客户端：Zed 发到 crates.io 的 xim-rs（原作者 Riey），MIT，见 `zed-xim/LICENSE`。复制时没带 `.github`、`.vscode`、`Cargo.lock` 这些。

**用 fcitx 4 输入中文时 ShellRS 崩溃（issue #207）。** 输入法经 XIM 交来的文字（上屏的、拼音的预编辑、重置时剩下的）是 COMPOUND_TEXT，zed-xim 用 `xim-ctext` 0.3.0 转成 UTF-8，转不了就 `expect`，整个程序 panic。0.3.0 只认 UTF-8 段和 JIS X 0208：fcitx5 交的是 UTF-8 段，不出事；fcitx 4（银河麒麟 V10、统信这些系统上的，搜狗输入法也基于它）交的中文是 GB2312 段（`ESC $ ( A`），一打中文就崩，打拼音的过程中也会。Zed 自己从 git 取它 fork 的 xim-rs，那份 2024 年起就认 GB2312；发到 crates.io 的 0.4.0-zed 却依赖了 crates.io 上的老 `xim-ctext`。

补丁：

- 依赖换成 `xim-ctext` 0.5.1（接口相同）：认 GB2312、KS C 5601、各 Latin 字符集，也认一次上屏里切回 ASCII 的 `ESC ( B`（中英文混着的词组，如搜狗的日期短语）。
- `client.rs` 的三处 `expect` 改成 `decode_text`：解不了就记一条 warn、丢掉这次的文字（上屏的不上屏，预编辑当成空的），照常回答服务器。

上游：Zed 2026-12-09 发了 `zed-xim` 0.3.0，代码同 0.4.0-zed，依赖换成它自己的 `zed-xim-ctext` 0.3.0（认 GB2312，但不认 `ESC ( B`，解不了照样 `expect`）。它的版本号比 0.4.0-zed 小，要 `gpui-pre-linux` 改了依赖才用得上。上游既不 panic、又认这些编码，并且到了我们用的 gpui-kit 时，删掉这一份。
