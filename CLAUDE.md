# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## 项目是什么

ShellRS（crate 与二进制都叫 `shellrs`）是 Xshell / WinSCP 式的 SSH 主机管理工具，基于 `gpui-kit` 0.12.0（GPUI + gpui-base + gpui-component）。界面有简体中文、英文和日文（中文是源语言），标识符用英文。功能说明见使用手册 `docs/manual/zh/` / `docs/manual/en/` / `docs/manual/ja/`（一章一个文件，就是官网 shellrs.com/docs，写法见 `docs/manual/README.md`）；开源首页 `README.md`（英文）/ `README.zh-CN.md` / `README.ja.md`，三份说的要一样，改一份就三份一起改；截图在 `docs/screenshots/`（日文 README 暂用英文界面的 `en/`）。

- **术语**：保存的一项叫「主机」（量词「台」），代码里叫 host（`Host`、`HostStore`、`hosts` 表）；以前叫「会话」/ `Session`，别再用。IP / 域名字段叫「地址」。SSH 协议层的 session 照旧叫 session。
- **两种不保存的连接**：「外部连接」是堡垒机用 `ssh://` / `-url` / `sftp://` / 不带 scheme 的 WinSCP 地址 / Xshell 会话文件（`.xsh`）拉起 ShellRS，只开一个标签；「临时连接」从标题栏打开，功能齐全。代码里统称 temporary。
- **全是真的**：SQLite（默认在系统数据目录，`SHELLRS_DATA_DIR` 可覆盖，便携版在程序旁的 `data`）、本地终端、SSH（`russh`）、Telnet（自己写）、串口（`serial2`）、SFTP、端口转发、凭据、右侧栏工具、编辑器、外部 CLI、在线升级、匿名统计。密码和口令只进系统钥匙串，**数据库里永远不出现秘密**。

做 UI 之前先读 `gpui-kit` 与 `gpui-kit-design-guides` 两个技能，里面的 Coding Guides 和 Design Guides 在本仓库是规范。不要凭记忆臆造 gpui-kit API，以 `~/.cargo/registry/src/*/gpui-component-0.12.0/`、`gpui-base-0.12.0/` 的源码为准。

## 已定的产品决定

用户定过的事，不要改回去。细节以使用手册和代码为准。

- **界面语言**：跟随系统（默认）/ 简体中文 / English / 日本語，即时生效；用 gpui-kit 自带的 `rust-i18n`。跟随系统时系统语言是中文用简体中文、日语用日语，其他都用英文。日语（2026-12，用户定的：Aptabase 里日本是第三大用户群体）界面、手册、安装程序（Inno Setup 自带的 `Japanese.isl`）、macOS 的 `ja.lproj` 都有；AI 助手照界面语言用日语回答；更新日志链官网的 `/ja/changelog`（内容仍是英文）。
- **SFTP**：Dock 标签，每次打开新开一个、各自连接；操作对标 WinSCP Commander，本地、远程两侧对称，本地删除进废纸篓。传输在标签底部的队列里排队，不弹前台进度框；小文件按 WinSCP 并行传，共用标签那条 SFTP 会话（不另登录，堡垒机上也能用）。队列里进行中的批次下面，同时在传的每个文件一行、各有进度条，传得最久的在上，只有一个文件的批次不单列（issue #209 的建议，同 FileZilla；批次照旧按 WinSCP 一批一批排，用户让按 Claude 的判断做）：核心的 `TransferProgress::files`。右侧栏「文件」的窄队列每批分行写：传什么和短状态（重连原因、无法开始的原因另起一行）、目标，进行中的加总进度条和「已传 / 总量 · 速度 · 剩余」。文件行不另算速度和剩余时间（引擎只算整批的，用户让按 Claude 的判断不加）。队列高度拖过就记住，SFTP 标签和「文件」各一份（设置的 `queue_heights`，不同步）；窗口缩放时队列高度不变、双栏跟着变（`ResizablePanel::fixed`）。文件图标默认彩色，设置里可换单色；彩色只分文件夹（不看名字，一律黄色，黄色只给文件夹）和 11 类文件，不按语言、工具各画一个，只有 Docker 的文件保留鲸鱼图标（issue #227，用户定的：原来一百多种太花，分不清文件夹和文件；Windows 风格的「彩色经典」试过，和彩色看不出多大区别，不做），类型表和图标由 `scripts/file_icons.py` 生成。「查找文件」只在远程侧，规则同 WinSCP，是单独的非模态窗口。远程一侧按 ⌘V / Ctrl+V（非 macOS 另有 Shift+Insert）或右键空白处「粘贴」，把在资源管理器、访达、IDE 里复制的文件上传到当前目录，同拖放（issue #129，用户定的）；本机一侧不做粘贴。本地、远程两侧可在「设置 › SFTP › 文件列表 › 左右分栏顺序」里对调（issue #61，PR #167 及其后续），同 WinSCP 的 Swap panels：已打开的标签立即整块换边、各自保持宽度，传输队列和右侧栏「文件」不动。传输状态（issue #133，PR #166 及其后续）：传输队列顶部栏和 SFTP 标签标题后面各显示一份，「正在传输」（排队等着的也算）/「已停止」（队首停了，或断开连接后排队的在等重连）/ 全部结束后这一轮的「传输完成」或「部分失败」（一轮是队列空闲后加进来的批次，以前几轮的失败不算）；标签上的结果看过就消失（结束时焦点在这个标签里，或之后焦点回来），顶部栏留到「清除已完成」或下一轮；标签上的图标有提示。Windows 快捷方式（`.lnk`）在本机一侧当链接（issue #144，用户定的）：指向文件夹的双击进入目标文件夹，指向文件的编辑、预览打开目标文件；删除、重命名、上传作用于快捷方式本身。「同步浏览」（issue #61，用户定的）同 WinSCP 的 synchronized browsing：一侧进子目录、上级、根目录、后退前进、点上面某一级，另一侧做同样的相对移动（按共同上级算，`explorer/sync_browsing.rs`），「主目录」两侧各回各的；书签、「打开目录」里输入的、「目录列表」的其他位置、Windows 快捷方式、只共用根目录的跳转都只动这一侧；另一侧没有对应文件夹就问「创建」（连上级一起建，SSH 核心的 `CreateDirectories`）或关闭，跟不过去就自动关闭并通知；开关在两侧导航工具栏「前进」后面和标签右键菜单，按主机记住（主机表的 `sync_browsing`，不同步），快捷键默认不设（WinSCP 的 Ctrl+Alt+B 在这里是右侧栏）。书签绑定本地和远程目录（WinSCP 的 Location Profiles，#61 的另一半）还没做。「设置 › SFTP › 本地目录 › 默认打开目录」（issue #199）：新开的 SFTP 标签本地一侧从它开始，不设或打不开就是主目录；「主目录」按钮、右侧栏「文件」不受影响。下载确认框记住上次选的目录（同一个设置结构 `LocalFolders`，SFTP 标签和右侧栏「文件」共用，存设置里、不同步）：只有换了目录（「浏览…」或输入）并确认才记；本地一侧换过目录后照 WinSCP 跟着本地一侧（`ExplorerPanel::download_target`），拖放总是到拖到的目录，记住的目录没了就用本地一侧的。暂不做目录同步、过滤、目录树。「下载并删除」「上传并删除」（PR #238，确认框里也能勾，默认不勾）：下载的每个文件放好后先核对服务器上的大小和修改时间，和扫描时一样才删，断在删除那一步的重连后不重下；上传的整批传完再核对，没变的经 `UploadRequest::trashing_sources` 给的 `Trash` 进废纸篓（核心没有废纸篓，`src/sftp/local.rs` 的 `TRASH`），目录里的都传了就整个目录一起移；变过的、跳过的、失败的留着，变过的记成失败（`SourceChangedKept`）。文件名按主机的「编码格式」读写（见下）；和它不符的（主机留在 UTF-8、名字是 GBK，issue #117，用户定的）：浏览目录时照样列出、带 U+FFFD、颜色浅，只能看——双击提示去改「编码格式」、右键菜单的操作不可用，`RemotePath::new` 拒绝带 U+FFFD 的路径兜底；传输、删除、查找这些自己读目录的照旧遇到就停（`SftpClient::list` 宽容，`RemoteFs::read_dir` 严格）。
- **标签各自记着打开时的主机**（同 Xshell、SecureCRT）：编辑、删除主机或分组都不碰已打开的标签（不重连、不改标题、不关）；没有主机级的连接状态，状态栏显示当前标签自己的连接。
- **询问后输入的密码按标签记**（issue #156，同 Xshell）：主机没存密码（或存的被拒）时，连接询问、输入后服务器接受的密码（私钥口令也一样）只记在这个标签的内存里（`RememberedSecrets`），不进钥匙串；这个标签重新连接、复制会话、从它打开 SFTP（终端标签和终端里的右键菜单、⌘⇧S，SFTP 标签的菜单）时不再问，新标签拿一份副本、之后各记各的。从主机列表新开的连接照旧问；被拒的、键盘交互里像验证码的回答不记。
- **主机树**：搜索匹配主机和分组名；分组可任意嵌套；删除分组连同子分组和主机。首次启动是空库。搜索框右边的「显示主机详情」开关（issue #116，用户定的）：默认关；打开后主机行在名称下面写 `用户@地址:端口`（同其他地方，Telnet 不写用户），有备注再加一行备注，分组仍一行。开关记在设置里；多行备注接成一行、放不下截断；开着时不弹行提示。行高不一，所以树是按量好的行高排的 `v_virtual_list`，不是 gpui-kit 的 `Tree`（它要求行等高）。树跟着当前标签选中它的主机（issue #135，PR #161；用户定的）：只在那一行显示着时选中、滚到，不展开折叠的分组、不清搜索；折叠着的用远程终端和 SFTP 标签右键菜单的「在主机列表中定位」（`RevealHost`）：左侧栏切到主机列表，上层分组展开（只在这次运行，不写进库），筛掉它的搜索清空。
- **多选主机**（issue #201，用户定的）：主机树里 ⌘ / Ctrl 点击加减一台、Shift 点击连选，只选主机不选分组，连选跨过分组只取显示着的主机，折叠或筛掉的不再选中（`host/tree_selection.rs`）；右键选中的任意一台是批量菜单：连接（Enter 也行，超过 10 台先确认）、复制地址、复制 ID（每行一个）、删除（只确认一次，一个事务）。第一版不做整组拖动和键盘 Shift+↑↓：普通按下选中的一台就立即变回单选，拖动只移动那一台。
- **导入主机**（issue #1；别的客户端 issue #117，用户定的）：从 `~/.ssh/config` 和 `~/.ssh/known_hosts` 导入，也从 Tabby（`config.yaml`）、Xshell（会话文件夹的 `.xsh`）、MobaXterm（`MobaXterm.ini` 或导出的 `.mxtsessions`）、SecureCRT（会话文件夹的 `.ini`）、electerm（「设置同步」里「导出」的全部数据 JSON，导出时 electerm 问存在哪，所以默认读「文档」「下载」和桌面里最新的一份；PR #215 外部贡献，用户定的）导入：只读 SSH 和 Telnet（Telnet 导成 Telnet 主机、不设自动登录），分组照它们的文件夹或分组带过来，密码一律不读（它们加密或存在自己的密码库），跳板不导入（同 ProxyJump），iTerm2 不做（主机多在 ~/.ssh/config）；MobaXterm 的格式没有公开文档，照 Ruzgfpegk 的逆向说明读（`src/host/import/mobaxterm.rs`）。electerm 导出里的密码是明文，照样不读；分组的 `bookmarkGroupIds` 列的是子分组（不是上级），照 electerm 的 `bookmark-group-tree.js` 读（`src/host/import/electerm.rs`）；electerm 的「默认」分组（id `default`，名字随 electerm 建它时的语言）当作没有分组，它里面的分组从路径开头算起（用户定的）。
- **导出为 SSH 配置**（issue #197，用户定的，先只做这一种）：主机列表「…」菜单、空白处和分组右键菜单，把 SSH 主机写成 OpenSSH 配置文件（`host/export.rs`），保存对话框起始在「下载」。别名由名称来、重名加 `-2`；用户名、密钥凭据的 `IdentityFile`、`ProxyCommand`、`ProxyJump`（跳板不在范围里也一起导出），HTTP/SOCKS 代理写成注释；分组写成 `# ShellRS group: 路径` 注释，ssh_config 导入读回来；密码、Telnet 和串口主机不导出。设置的导出导入、ShellRS 自己的完整导出文件、YAML 先不做（合并多台电脑用云同步）。入口在主机侧栏的「…」菜单和空白处右键菜单（用得少，不占工具栏）。先预览再导入，只追加、不改已有主机；每行可改名称、分组、用户名和认证，状态写「新增」/「已存在」。ProxyCommand 导入成「代理命令」（用户定的），ProxyJump 不导入；known_hosts 用户名填 root；非默认私钥建密钥凭据，私钥复制进 `keys/`（再导入同一个文件认得出那份副本），其余默认「无密码」。
- **主机对话框**：说明文字尽量短，用户有专业知识，细节写在手册里（用户定的）。协议 SSH / Telnet / 串口，编辑时也能换（被当跳板或有转发经由的 SSH 主机除外）。认证三选一：密码（留空就每次问）/ 使用凭据 / 无密码（试 Agent 和默认私钥，不问密码）；主机自己没有私钥文件，要用私钥就建凭据。「测试连接」是真登录。连接方式：直接 / SSH 跳板（只走列出的链）/ HTTP 或 SOCKS5 代理 / 代理命令；跳板主机自己的连接方式里只有第 1 台的代理或代理命令生效（从本机连它，issue #175，PR #178），后面几台的不生效（它们由前一台去连，本机的代理地址在那边没有意义），跳板的跳板也不展开。「代理命令」（issue #103，PR #134 外部贡献）同 OpenSSH 的 ProxyCommand：只 SSH 主机有；跟着同步（用户定的）；手机上不能运行；外部 CLI 不能设置、改主机时不给 `route` 就保持原样（命令在本机执行，CLI 是给 Agent 用的）；经它登录的握手等 2 分钟（cloudflared、SSM 要先在浏览器登录）。备注下面是「高级设置」（默认折叠，编辑用了其中一项的主机时展开；SSH 主机有下面这几项，Telnet 主机有登录后执行的命令（规则表）和退格键发送，串口主机只有退格键发送）：「启用动态验证码」按「交互认证识别文本」（留空用常见说法，包含即可、不分大小写）匹配 keyboard-interactive 问题，自动提交当前 6 位 TOTP 码；OTP 密钥按主机记（`totp:<主机 PublicId>`），只进钥匙串、跟着同步（`secret.totp`）；同一个码被拒就等下一个码再试；外部 CLI 不设这一项（用户定的）。「登录后执行的命令」（issue #138，用户定的）：SSH 的是这里的文本框，Telnet 的是规则表（见「Telnet 主机」）；每次连上（含重连）逐行打进终端，每行等输出停 0.5 秒再发、最多等 3 秒（终端解析线程的 `login_commands.rs`）；跟着同步（`login_commands`）；复制会话时恢复目录排在它们之后；外部 CLI 不设、改主机时保持原样，手机端编辑时保留、不执行。「允许旧算法」（issue #4，用户定的，按主机、不做全局开关）：只 SSH；勾上后把 CBC 加密和 SHA-1 密钥交换加在算法列表最后（SSH 核心的 `algorithms.rs`；双方的列表经服务器签名，降级不了），跳板每一跳用自己的；跟着同步（`legacy_algorithms`）；外部 CLI 不设、手机端编辑时保留。连接因服务器只有旧算法失败时（终端和 SFTP 标签），通知带「允许旧算法并重新连接」：保存的主机替它勾上（终端在原标签重连，SFTP 在原位置新开一个标签）；临时连接、外部连接按「地址:端口」记在本机数据库的 `legacy_servers`（不同步，第一版不做删除，用户定的），之后再连那里自动带上。
- **凭据**：侧栏第三个列表（密码 / 密钥 / SSH Agent），带用户名；主机用凭据时可以另填用户名，不填就用凭据的、跟着凭据变（issue #112，用户定的）。密钥来源本机文件 / 粘贴 / 生成，私钥一律存成 `keys/` 下的文件（Windows 凭据管理器装不下 RSA 私钥）：粘贴和生成的直接写进去，选本机文件的复制一份进去，不出勾选框；原文件只读这一次、从不改动，用户改了原文件、连不上时自己重新选（用户定的）。同步只同步 `keys/` 里的私钥；升级前只记路径的旧凭据不动。删除在用的凭据要确认，那些主机改回自己登录。
- **串口主机**：默认 115200 8N1；连接是普通远程终端标签，Unix 上独占；没有 SFTP、跳板、转发，右侧栏只有命令片段，有「发送 Break」。
- **Telnet 主机**：协议自己写，不引第三方库。可选自动登录（手动或密码凭据）；连接方式同 SSH；服务器不回显时在本地编辑一行；不做 `telnet://` 外部连接；右侧栏只有命令片段。「登录后执行的命令」（issue #188，#102 的 enable 密码，用户定的）照 SecureCRT、Xshell 的期待 / 发送做成规则表，不用 SSH 的文本框、不去猜登录有没有成功：每条「等待」（包含即可、不分大小写；留空等输出停 0.5 秒、最多 3 秒）和「发送」（后面加回车，留空只按回车），从自动登录答完密码（没存密码的从出现密码提示；没开自动登录的从连上）开始依次执行，每条只看上一条发送后的输出，等文字的最多 30 秒，等不到就放弃后面的、在终端里写一行；勾「密码」的内容只进钥匙串（`login_rule:<主机 PublicId>:<规则 id>`），跟着同步（`secret.login_rule`）。在 Telnet 传输里跑（`telnet/login_rules.rs`，密码在传输自己的线程上读），不走终端解析线程。外部 CLI 不设、手机端保留不执行。「退格键发送」（issue #102，用户定的）：按主机选 DEL（默认）/ Ctrl+H，选 Ctrl+H 时 Ctrl+退格发 DEL（同 xterm）；SSH、Telnet、串口都有，跟着同步，外部 CLI 不设、手机端保留。
- **编码格式**（issue #117，用户定的，同 Xshell、SecureCRT 按主机设）：主机「高级设置」里「退格键发送」右边的下拉，UTF-8（默认）/ GBK / Big5 / Shift_JIS / EUC-JP；管终端和 SFTP 的文件名（下面写的是终端；SFTP 在协议边界转换：`Charset` 在 `crates/shellrs-ssh/src/charset.rs`，随 `HostLogin.charset` / `SftpRoute::Channel` 到 `SftpClient`，`RemotePath` 仍是 `String`；russh-sftp 要开 `raw-string` 特性才保留原始字节；解码再编码和原字节相同的名字才能操作，编码里没有的字报 `NameNotInCharset`、不发 `?`；续传记录的端点在非 UTF-8 时带上编码；终端上报目录的 OSC 7 百分号编码也按它解）。改了要重新打开标签才生效。SSH、Telnet、串口都有，跟着同步（`charset`，不认识的值读成 UTF-8，以后好加编码），外部 CLI 不设、手机端保留，临时连接没有。终端输出在 ZMODEM 之后、交给模拟器之前解码（`terminal/charset.rs`，解析线程上），发往服务器的 `Write` 经一个转发线程统一编码（键盘、粘贴、查询的回答、登录后执行的命令、`exec --terminal` 都走同一个通道），编码里没有的字发 `?`；ZMODEM 的 `WriteData` 原样；UTF-8 主机不经转发、不解码。Telnet 本地行编辑的退格按 UTF-8 删字，GBK 下删多字节字不对，先不管。
- **发送延迟**（参考 PR #55 的思路，用户定的）：主机「高级设置」里的「行延迟」「字符延迟」（毫秒，同 Xshell、SecureCRT 按主机设，不做全局，也不做「等回显」），给粘贴时丢字的交换机等用；SSH、Telnet、串口都有，跟着同步（`line_delay_ms`、`character_delay_ms`），外部 CLI 不设、手机端保留。都是 0 时照旧一次发出（括号粘贴）；否则粘贴和 `TerminalView::enter_command`（撰写窗格、命令片段、历史命令）逐行逐字发、不用括号粘贴，行延迟在每行回车之后（PR 里在回车之前，设备刚开始执行命令下一行就到了），不运行的多行照旧一次粘贴（`terminal/send.rs`）。在终端里按键停止发剩下的，重连、关闭时也停；键盘输入不受影响。PR 的会话日志由「录制当前终端」代替，「发送命令…」与撰写窗格重复，都没收。
- **空闲保活**（issue #128；间隔和发送内容用户定的，其余细节按 Claude 的判断）：主机「高级设置」最下面，关闭（默认）/ 1 / 5 / 10 / 20 / 30 分钟，选了才出现「发送内容」：回车、空字符（NUL）、`uptime`（存成命令 ` uptime`，前面的空格为了不记入历史；用户定的，换掉了防不住 bash `TMOUT` 的「空格 + 退格」）、自定义命令（一行，后面加回车，开头的空格保留）。给按输入算空闲的堡垒机（JumpServer）和 `TMOUT` 用，SSH 自己的 keepalive 在那里不算；实测 zsh 的 `TMOUT` 收到任何字节都重新计时，bash（3.2、4.2、5.2）只认回车。空闲是用户这么久没往这个终端输入（按键、粘贴、片段、广播都算，输出和自动回答不算），之后每隔同样时间再发。没人看着，所以只在空的提示符后发选的内容（`terminal/idle.rs`）：输入了一半、停在提问（`[Y/n]`、以 `:` `?` 结尾）、程序在跑（光标在空行）、全屏程序里都改发不留痕迹的（程序开了括号粘贴就发空粘贴，全屏程序开了焦点上报就重报一次，都没有时发空格 + 退格；全屏程序两样都没开就不发）。输入了多少按按键数（只数个数、不记内容，可能是密码）；用过历史、补全、移动光标后，那次回车可能只是在 fzf、zsh 菜单里选中，所以再看光标那一行像不像提示符。传输中、`exec --terminal` 时不发。跑在解析线程上（同登录后执行的命令），不算用户输入：不广播、不动选区。SSH、Telnet、串口都有，跟着同步（`idle_keepalive`，不认识的 `send` 读成关闭），外部 CLI 不设、手机端保留不执行，临时连接没有。
- **X11 转发**（用户定的：「高级设置」里「网络设备 / 受限 Shell」下面的复选框「启用 X11 转发」，第一版不设「X 显示位置」；其余细节按 Claude 的判断）：只 SSH 主机有，跟着同步（`x11_forwarding`），外部 CLI 不设、改主机时保持原样，手机端保留不执行，临时连接、外部连接没有。只有远程终端标签的 shell 通道在 pty 之后、shell 之前发 `x11-req`（SSH 核心的 `SshConnector::connect_terminal` 和 `open_shell`），SFTP、exec、状态页、端口转发、AI 助手都不发；X 服务器按本机的 `DISPLAY` 找，Windows 上没有就用 `localhost:0`（`x11.rs` 的 `X11Location`）。照 OpenSSH / PuTTY：给服务器的是这次连接随机生成的假 MIT-MAGIC-COOKIE-1，每个 `x11` 通道先连本机 X 服务器、再读程序的握手包，核对假 cookie 后换成 `~/.Xauthority`（或 `XAUTHORITY`，自己解析，不起 `xauth`）里的真 cookie，没有就不带认证；对不上的照 X 服务器回拒绝。没请求过 X11 的连接一律拒绝 `x11` 通道（russh 默认是接受）。服务器拒绝（或 10 秒不答）、没有 `DISPLAY`、连不上 X 服务器都不影响终端，写进连接日志（`LogEvent::X11*`），每次连接只弹一次警告通知（`workspace/x11.rs`，带「连接日志」按钮）。服务器同意后状态栏右侧显示「X11」，有程序在转发时写「X11 · N」，提示里写本机的显示（用户定的，来自 PR #235；显示不放进标签，XQuartz 的是一长串路径）：核心的 `X11Forwarding::carrying`，核对过 cookie 的程序才算。shell 结束或断开时 X11 窗口一起关，不像 OpenSSH 那样等它们。PR #235（sdhanru）同时做了这项，以 main 上的实现为准合并（它不核对假 cookie、察觉不到服务器拒绝、Windows 编不过），收下了状态栏、对真 OpenSSH 的 Docker 测试（`x11_docker_tests.rs`，CI：`ssh.yml`）和手册的排查。
- **端口转发**：侧栏第二个列表，每条规则经由一台保存的主机、自己建连接，和主机的标签无关。「创建」只保存不启动，可设随 ShellRS 自动开启；断线自动重连三次，不弹问答。
- **临时连接与外部连接**：临时连接的密码只在内存；外部连接只认命令行参数，不注册系统链接，打开时收起左侧栏。OSMS 调 WinSCP 时地址不带 `sftp://`（`/ini=… 用户#令牌@地址:端口 /rawsettings PasswordPlain=<Base64> Utf=1`）：`cli/link.rs` 认出它、读 `/rawsettings` 里的 `PasswordPlain`（解成文字就按 OSMS 解码，否则同 WinSCP 原样），转成编码好的 `sftp://` 链接；`/ini`、`/hostkey=*` 忽略。Xshell 会话文件（issue #3，绿盟 OSMS 的 `-newtab 名称 x.xsh`）由被拉起的那个 ShellRS 当场读（`host/xshell_session.rs`），文本随链接交给正在运行的那个；只读 `[CONNECTION]` 的协议、地址、端口和 `[CONNECTION:AUTHENTICATION]` 的用户名、密码，只认 SSH；密码按 OSMS 的写法当 Base64 读，解出来不是文字（Xshell 自己加密的）就当没有、登录时问，不去解 Xshell 的加密；同时给了链接时用链接。
- **外部 CLI**（给 AI Agent 用）：`hosts` / `credentials` 的增删改查，加 `exec`、`upload`、`download`、`sync`；对象叫 host；不做交互式 shell、不做 MCP。秘密只写不读。删除不确认、不关已打开的标签。`exec --terminal` 把命令打进已打开的终端（给只许登录一次的堡垒机），先发 ^C，不做忙碌检测（用户定的）；串口主机只能用 `exec --terminal`（issue #108），Telnet 主机不行（本地行编辑下没试过）。
- **本地终端**：Shell 设置是输入框加常用 shell 下拉；留空自动检测（Windows 优先 PowerShell 7）。标题栏「新建本地终端」右边有个窄的 ⌄（issue #82、#203、#232，用户定的）：列出本机装着的 shell，Windows 上有 PowerShell、命令提示符、Git Bash 和每个 WSL 系统，选哪个用哪个开一个，重新启动仍用它（`LocalTerminalPanel::shell`）；按钮本身、⌘T、「项目」照旧用设置里的。每次打开菜单都在后台重新检测（`workspace/local_shells.rs`），不放进主机列表、不保存也不同步：别的电脑不一定有同样的 shell。WSL 系统从注册表读（同 Windows Terminal；没装 WSL 时 `wsl.exe` 会弹出安装提示），去掉 Docker Desktop、Rancher Desktop 自己用的，用 `wsl.exe ~ -d 名称` 开（`--cd` 要较新的 WSL）。WSL、Git Bash 的目录跟随和浏览 WSL 文件先不做，有人要再说。
- **从访达打开文件夹**（issue #146，用户定的）：macOS 上 `Info.plist.in` 声明能打开文件夹（`public.folder`，`LSHandlerRank` 为 Alternate，绝不当打开文件夹的默认程序），系统交来的文件夹（`app/opened_folders.rs`，GPUI 的 `on_open_urls`）由工作区按时取走，各开一个本地终端（同 ⌘T，不进「项目」）；只认文件夹，文件不理；应用锁着时等解锁。Windows 资源管理器右键先不做。
- **开始页**：没有标签时显示「最近连接」和「快速连接」；只有列表滚动，标题和按钮固定。底部有一小块官网推荐（`promotion/`，用户定的）：有内容才显示，服务端 `enabled` 可整体关掉，客户端不设开关，最多每 3 小时读一次，单独一项靠左；格式、上限见模块文档和网站 README。
- **右侧栏**：只跟着终端出现，工作区级一份；开没开、开哪个工具按主机记（存在主机表里，切标签也跟着变，issue #46），没开过的主机收起，本地终端共用一份（存设置里）；分屏时跟最近在前的终端，本地远程都算（用户定的）。本地终端旁有「命令片段」「项目」「文件」（和远程共有的放在远程的同一位置：命令片段第一、文件第三，「项目」在中间，切换时不用重新找，用户定的；片段打进本地终端，Windows 上不清行，同 Windows 主机；「文件」是 SFTP 标签的本机一侧单独一份（PR #153 外部贡献，`ExplorerPanel::new_local_files`），不连接、没有上传下载和书签，每个终端一份、随终端关，「目录跟随」默认开、不记，跟着终端的 `WorkingDirectory` 走，用户定的）；远程终端旁十二个工具：命令片段、历史命令、文件、AI 助手（只在 SSH 终端旁）、tmux、Docker、Kubernetes、系统服务、进程管理、网络连接、系统监控、GPU/NPU；在「设置 › 终端 › 侧栏功能」里切换显示（GPU/NPU、Kubernetes 默认不显示），只在设置里改；顺序也在那里拖动排（PR #208，用户定的）：设置页两行里的顺序就是远程终端旁右侧栏的顺序，拖到某个图标前或后就插到那里，拖到自己这一排的空白处排到末尾，拖到另一排的空白处只切换显示、不动顺序；拖动时的竖线画在图标之间的空隙上、图标不让开（让开时指针瞄着两个图标之间就落到空隙里，松手跑到末尾），松手在空隙里也落到竖线处，指针离开图标和它两边的空隙竖线就消失，只在拖动中画（拖到别处松手不留下）；本地终端旁固定是命令片段、项目、文件，不跟着拖的顺序变（用户定的）；拖回默认顺序就不落盘（`SidebarTools.order`，key 列表，未知 key 忽略、缺的工具按 `ToolKind::ALL` 补在后面，恢复默认连顺序一起清）。按主机系统过滤工具。工具在终端自己的连接上执行命令；危险操作先确认，非 root 用 `sudo -n`；列表默认不自动刷新，定时读的只在显示时读。「文件」开在终端自己的连接上、随终端走；服务器结束 shell（`TMOUT` 空闲登出、`exit`）时「文件」还有传输在跑，连接留到队列传完再断（issue #209，用户要的超时后最佳做法，同 ssh 在 shell 退出后等转发的连接结束）：SSH 传输的 `outlive_shell` 等这条连接上开出的 SFTP 通道都关掉才挂断、期间不再开新通道，「文件」队列没东西可跑了才放手（`ExplorerPanel::shell_exited`），这期间终端重连了就传完再换到新连接，队列里写一行说明；在终端上断开、关标签照旧立即断；目录跟随靠 OSC 7，经用户同意才往服务器写配置；「目录跟随」开关同右侧栏按主机记（主机表的 `directory_follow`，没切换过的照设置），只管之后打开的「文件」（用户定的）。「历史命令」读 bash、zsh、fish 的历史文件（issue #194，用户定的）：默认读登录 shell（`$SHELL`）的（zsh 有几个时取排在前面的），没有就读最近改过的；主机上有不止一个历史文件时，文件名是下拉，可以换一个读，按主机记住选的文件（主机表的 `history_file`，存显示的路径如 `~/.zhistory`，不存 shell 名：同一种 shell 可能有两个文件；跟着同步，临时连接只记到退出）；选的文件没了就回到默认。这个值经同步从别的设备来、又进在主机上执行的命令，所以只收 `is_history_file` 认的写法（`~/` 或 `/` 开头，只有字母数字和 `._-/`，没有 `..`），库、同步读写、拼命令前都查；命令里也只拿它和找到的候选文件比对，对上才读。在 `.zshrc` 里改了 `HISTFILE` 的读不到（要跑用户的 `.zshrc` 才知道，慢且有副作用）。zsh 的历史文件是 metafy 过的（0x83 加原字节 ^ 0x20，汉字里常有），要先还原再按 UTF-8 解码，所以 exec 的回答是字节（`ExecOutput`，要文字的经 `exec_answer`，要字节的经 `exec_output`）。
- **状态页**（issue #220，用户定的：读法三端共用 `shellrs-monitor`，桌面先对齐手机的「状态」，第二版加 GPU/NPU 和 Docker，手机以后再加）：中间区单例标签「状态」，标题栏三个列表按钮右边、新建本地终端左边的按钮（图标是 Lucide 的 `monitor-activity`，提示写「系统状态」，用户定的）、快捷键（默认不设）、主机右键菜单（单台、多选）的「在状态页显示」打开；开着退出的下次启动还在（设置的 `status.open`）。放哪些主机记在主机表的 `status_shown`（只在本机，不同步），只收 SSH 且没勾「网络设备 / 受限 Shell」的（`Host::can_show_status`），顺序照主机树（`hosts_in_tree_order`）。页头右边「选择主机…」左侧三个图标切换视图，说明在悬停提示里（issue #229，用户定的；记在设置的 `status.view`，默认紧凑）：「紧凑」是卡片平铺，每张至少 20rem，不按分组分节（小分组一节一排，一页只放得下几张，所以不是默认）；「分组」每个第一层分组连同子分组一节（用户定的：子分组再各分一节太细，一节一台也占一整行），标题写台数、红色告警数，子分组写在卡片名称后（`groups::in_sections`），没有上面的标签、显示全部主机；「表格」给主机多的用，一台一行（`status/table.rs`，`DataTable`，只画看得见的行），点行、右键菜单同卡片，点列标题排序（从大到小、从小到大、主机列表的顺序；没有读数的总在最后；不保存），有主机用到才有分组、GPU/NPU、容器这几列；表格不拿焦点（按下时交给状态页，否则点行进详情后 Esc、← → 失灵），详情开着时行的顺序不动（`sync_table`），← / → 照它走。issue 里提的「默认只连接第一个分组」没做。紧凑和表格在主机分在不止一个分组里时上面一排标签（全部 / 每个第一层分组连同子分组 / 未分组，写台数和红色告警数，`status/groups.rs`），选的记在设置（`status.group`，存第一层分组的同步 id，分组没了或不在页上就是全部），卡片名称后淡色写分组（选了分组时只写子分组），页头的汇总只数当前标签的。卡片三个圆环（CPU↔负载、内存↔交换、磁盘空间↔I/O），点一下所有卡片一起换、记在设置（`status.rings`）；70% / 90% 变色，90% 加警告图标。每台主机一条状态页自己的 SSH 连接（`status/worker.rs`，同时最多 6 台在登录），不复用终端的；第一次登录的问答不自己弹，留在卡片上，点卡片才问（`PromptOwner::Status`），输入的密码按卡片记在内存（`RememberedSecrets`），从卡片开终端、SFTP 时带过去；重连不问，网络错误隔 15 / 30 / 60 / 120 秒重试，别的错误停下等点击。显示时每 3 秒读一次（磁盘 30 秒），进程、TCP、失败的服务只在详情显示时读；切走就停读，5 分钟后断开、卡片留着最后的数值（变淡），关标签立即断开（`status/monitors.rs`）。点卡片看详情，Esc 返回；详情在状态页里原地换掉卡片，不另开标签（用户定的：排查是点进去看一眼、Esc 回来看下一台，中间区的标签留给终端这类干活的会话，开成标签会越积越多、关掉前一直按详情的频率读服务器；以后要并排对比再加「在新标签页中打开」）。详情里不用返回就能换主机：标题的主机名是菜单，右上角 ‹ 第几台 › 和 ← / → 切上一台、下一台，都只在当前视图显示的（紧凑、表格是当前分组标签下的）、点卡片会打开详情的主机里走（`card::opens_details`，同卡片的点击），不循环。GPU 和容器（第二版，方案按 Claude 的判断）：三个圆环不动；容器不另占一行（用户定的：几个字占一整行，同一排没有容器的卡片空着一行），Docker 图标加运行中的个数和黄色 ⚠ 有问题的个数排在右边网速、负载下面，那一列行高 1rem、四行不高过圆环（有测试量）；有 GPU 的主机才在圆环下面加一行「GPU ×N」，每个设备一根按利用率高的柱子（超过 16 个只写数字）、显存和最高温度；没有 Docker 或没权限（root、docker 组、`sudo -n`，同右侧栏）就不显示。利用率、显存不变色（训练本来就满），温度 80 °C 黄、90 °C 红；算主机告警的只有 GPU：温度 ≥ 90 °C、ECC 不可纠正错误或昇腾 Health 不是 OK、比这次连接里读到过的少了设备、工具出错或 3 秒没回答（没回答就停读到重连，免得在驱动里卡住更多进程）；容器有问题（不健康、重启中、退出码不是 0 / 130 / 137 / 143）只是黄色提示。点那一行的 GPU 或容器打开详情并滚到那一节（`status/details.rs` 的 `section`：在 prepaint 里量到自己才滚，不用 `ScrollAnchor`，它在下一帧开头滚、那时这一节还没排版）。详情左栏 CPU 下面是 GPU/NPU（每个设备一行、占显存的前 10 个进程），右栏最上面是容器（有问题的在前写原因，其余按 CPU、点「内存」按内存，正常停止的只计数）。各用连接上单独的通道读，不拖慢负载（`worker.rs` 的 `read_gpu`、`read_containers`）：GPU 卡片每 10 秒、详情每 3 秒（从上次读完算）；容器 `docker ps` 每 30 秒，详情时 `docker stats` 每 10 秒，`docker` 10 秒没回答停读到重连。
- **AI 助手**（计划见 `docs/ai-assistant.md`，用户定的）：右侧栏工具，排在「文件」后面、默认显示，只在 SSH 远程终端旁（外部连接也有，功能少一些：命令只能在终端中执行或插入终端、不读文件）；本地、Telnet、串口终端旁没有。核心在 `crates/shellrs-assistant`（MIT，桌面和手机共用）：自己写 loop 和三种协议（Anthropic Messages、OpenAI Chat Completions、OpenAI Responses），不用 agent 框架，不做 MCP。「设置 › AI 助手」第一项是「启用 AI 助手」开关（同「启用外部 CLI」，出厂关；关着时 SSH 终端旁照样有按钮，面板只提示去设置配置和启用，「打开设置」直接到那一页）。模型服务（接口类型、地址、模型列表、上下文大小）和 API Key 跟着同步（记录 `ai_provider`、秘密 `secret.ai_key`，钥匙串账户 `ai_key:<PublicId>`）；对话框依次是名称、预设（下拉，十一家常用服务加「自定义」，只帮着填接口类型和地址，不保存、不同步，按地址认出是哪家）、接口类型（下拉），地址下面写出请求发到哪里（地址加 `/v1/messages`、`/v1/chat/completions`、`/v1/responses`，地址已有版本号时不再加 `/v1`）；一个服务多个模型，可添加、删除，「刷新模型」从 `/v1/models` 预填，「测试连接」用第一个；模型列表下面是「高级设置」（默认折叠，设过的服务打开时展开；issue #171，用户定的），目前只有「上下文大小」：按服务设、跟着同步（`ai_provider` 的 `context_window`），写 `128K`、`1M` 或整数，1K–100M，留空按地址估算（`ProviderConfig::estimated_context_window`），手机端的表单没有这一项、保存时保留原值；新对话用「默认模型」，对话里可换。对话可单独删除（标题栏的垃圾桶，删当前对话、先确认，回答中不能删；issue #171）；对话存数据目录单独的 `assistant.db`（不放进 `shellrs.db`：那个整库读进内存、升级前整库备份），不同步。终端内容由模型需要时自己读（`read_terminal`），不随消息附带。命令两种执行方式：后台执行（终端连接上另开通道，`OpenExec` 只经 `side_queue` 开通道，读在助手线程上）和在终端中执行（同 `exec --terminal`）。批准方式三种，设置里全局、对话里可单独改，出厂「帮我批准」（危险的才问：命令里出现 `rm`、`stop`、`delete` 这类关键字、写文件、交给 shell 执行的就问，不按参数细分，宁可多问，用户定的），「完全访问权限」切换前先确认。对话里显示 tokens 用量，不显示费用。Markdown 不加载图片，链接先确认再开。面板比别的工具宽（默认 420，宽度另记）；输入框照 Codex：圆角框里是输入框，下面左边是批准方式（菜单里每项带说明），右边是选模型和圆形发送，框下面是执行方式和用量（用户定的）。
- **命令片段**：分类像主机分组一样任意嵌套、拖动排序（片段拖到片段旁或分类上，分类拖到中间成为子分类，拖到空白处回最外层），没有分类的片段在最外层、分类后面，不再有「未分类」；每行只显示名称，悬停在行左边显示命令；同一层级的分类不能重名（同主机分组）；顺序和嵌套跟着同步（用户定的）。
- **项目**（本地终端）：右侧栏「项目」像主机一样保存本地终端，可以不分组；分组只有名字、不嵌套，和磁盘目录无关，分组和终端都能拖动排序，新建按钮在标题栏；删除终端连标签一起关，开着的才确认（用户试过「项目=目录+启动命令」和「目录列表」两版，都不要）。分组的「+」直接开一个终端、不填东西；关掉标签终端还在（变灰），点一下重开。每个终端自动记住 shell 最后所在的文件夹（Windows 上 PowerShell 在会话里包一层 prompt 写进临时文件、命令提示符读进程的当前目录，`terminal/local_pty.rs`；别的 shell 读不到就回主目录），退出时开着的（顺序、在前的）随时写库，下次启动在原文件夹重开；「保留终端内容」（默认开）关标签和退出时记下最后 1000 行输出，重开时先显示。列表和标签上的名字跟 shell 和程序设的标题走（关标签、重启后记着最后一个），手动改过名的固定用那个名字（用户定的）。⌘T 的本地终端和分屏不恢复。
- **同步**（核心在 `crates/shellrs-sync`，方案见设计文档）：「设置 › 云同步」选一个文件夹（网盘同步的文件夹）、连接 WebDAV（坚果云、Nextcloud 等，地址是服务器上的文件夹）或 S3（AWS、R2、MinIO、OSS、COS 等兼容的，桶要用户先建好），没有同步就创建（同步密码至少 12 个字符）、已有就加入；第一次加入时的去重预览放下一轮（用户定的）。WebDAV 密码或 S3 的 Secret Key 只进钥匙串（`sync:login`），被拒时停下请用户重新登录，不弹框问。密码、口令和 `keys/` 里的私钥一律跟着同步，不设开关；对安全有要求的人不开同步就是（用户定的）。串口主机不同步，只留在本机（串口号是这台电脑的）。启动、窗口回到前台（每分钟最多一次）、改动后停 5 秒、「立即同步」、退出前（最多等 3 秒）各同步一次，不定时轮询；出错只写在设置页，要用户处理的（别处改了密码、被重置、被移出、一次删很多）才弹通知，自动同步等用户处理完。「更换同步密码」总是连数据密钥一起换，只有这一个入口（用户定的）。关闭同步时本机数据不动。配置码（issue #95，用户定的）：开着同步的设备在「显示配置码…」里给出同步位置和登录密钥，用同步密码加密，是一段文本加同一段文本的二维码；别的电脑在「输入配置码…」里粘贴它、再输入同步密码就加入，手机扫二维码。导出不问密码（用钥匙串里的包裹密钥派生），要读一次 `vault.json`；文件夹同步没有配置码；换同步密码后旧配置码作废。设置页里配置码单独成组，不和开启方式、同步位置放在一个框里（用户定的）。
- **在线升级**：后台检查并下载，校验完才在标题栏亮按钮；对话框只有「查看更新内容」（打开官网更新日志）和「重启并安装」；不点也在退出时装好。检查只发 User-Agent。
- **撰写窗格**：中间区底部一个（Xshell 式），发给在前的终端（本地远程都算，同右侧栏），Enter 发送、Shift+Enter 换行；快捷键和终端右键菜单开关，开没开记在设置里。
- **命令广播**：开关是标签栏最左边的按钮，同 ⌄ 是 24px 的按钮配 16px 的图标（用户定的：原来 12px，很多用户找不到广播在哪）；标签图标前出现复选框，勾满两个自动排成分屏，撰写窗格改为发给全部（广播时它就是命令栏）；命令原样发出、不先清行；同步按键默认关。
- **应用代理**（issue #204，用户定的）：「设置 › 应用 › 网络 › 代理」，跟随系统（默认）/ 不使用代理 / 手动设置（HTTP、SOCKS5，可带用户名密码），管 ShellRS 自己的全部 HTTP 请求（更新、WebDAV 和 S3 同步、AI 助手、统计、开始页推荐），不管主机连接，不同步。都经 `network/` 的 `AppProxy` 建客户端，新加的 HTTP 请求也要走它；「跟随系统」就是 reqwest 默认的（PAC、要认证的代理、Linux 桌面的设置跟随不了，macOS 的「忽略这些主机」不读）。手动时本机和局域网地址直连（`is_local`，不查 DNS），SOCKS5 用 `socks5h` 由代理解析；没有服务器时选「手动设置」先弹对话框，保存才切换。密码在钥匙串单独的账户 `app-proxy`，用到才读、读一次；「测试」经代理读更新清单并验签名。第一版不做 PAC 和自定义直连名单；手机端没有。
- **便携版**：Windows 一个 zip、Linux 每个架构一个 tar.gz（issue #195，用户定的：给运行不了 AppImage 的麒麟、统信等，`ShellRS` 文件夹里是 `shellrs` 和空的 `data`），既是首次下载也是升级包；程序旁有 `data` 才算便携版。密码仍进系统钥匙串（凭据管理器 / Secret Service）、和安装版（AppImage）共用（用户定的）。
- **软件渲染**：CPU 渲染时终端少画几帧、光标不闪、关动画。
- **匿名使用统计**（Aptabase）：默认开、可关；只发版本、系统、设置快照和功能次数，不发内容和任何标识。不用定时器（用户明确不要），只有发布构建发。
- **编辑器**：中间区 Dock 标签，内置编辑器是默认，「编辑」、F4、双击文本文件都用它；上限 5 MB。编码（issue #159，用户定的）：UTF-8 优先，不是 UTF-8 的由 `chardetng`（Firefox 的识别库）猜，`encoding_rs` 读写（`crates/shellrs-ssh/src/sftp/edit.rs`）；解码再编码和原文件逐字节相同才打开，保存后没改的部分不变；原编码存不下的字（GBK 里的 emoji）拒绝保存、说明是哪个字，不写成 `&#…;`；不做「以其他编码重新打开」，猜错再说。远程文件原地改写，保存前核对是否被改过。保存时保留 BOM 和换行：全 CRLF 的照旧写 CRLF，纯 LF 的把粘贴进来的 CRLF 换成 LF（Windows 剪贴板的 CRLF 会让脚本的 `\` 续行失效，issue #129），本来就混着的原样写。语法高亮按文件路径选（`editor/model.rs` 的 `language_for`）：gpui-kit 没有的 XML、`.properties`、INI、nginx 由 `editor/languages.rs` 注册（issue #142）；`.conf` 只认 nginx 的（`nginx.conf`、nginx 目录里的 `.conf` 和站点），其余 `.conf` 保持纯文本（用户定的）。
- **预览**：图片和 Markdown，快速查看式的大对话框，不是标签。
- **用其他程序打开**（issue #168、#187 第 2 点，用户定的，照 WinSCP 的「打开」和外部编辑器）：SFTP 列表里文件右键「用默认程序打开」（系统为这类文件设的程序）和「用外部编辑器编辑」（「设置 › SFTP › 打开文件 › 外部编辑器」，一个程序加参数、文件路径放最后；不设就没有这一项，第一版不做按扩展名分别设）；双击内置编辑器打不开的文件（不是文本；本机的还有超过 5 MB 的）交给默认程序，远程的大文件照旧拒绝、给「下载…」。本机文件就地打开、不再管；远程文件复制到本机再打开，每次保存自动写回（不问，成功只发一条按文件替换的通知），原地改写、核对服务器上的文件，被改过才问「覆盖」，断线时保存的重新连接后再传。ShellRS 不在前台时（用户在那个程序里），等重连、写回失败、被改过这三种另发系统通知（照终端通知，tag `sftp:<标签>:<远程路径>`，点了回到那个 SFTP 标签），上传成功只在窗口里提示（用户定的）。写回不进传输队列：队列是引擎一次一个的批次，写回要立即、和传输并行。远程的 SFTP 标签和右侧栏「文件」都有（「文件」原先没有，issue #218 用户要做，细节按 Claude 的判断：习惯左边终端右边目录）：「文件」的副本经终端自己的连接复制、写回，随终端；副本随标签（或终端）删除，没上传的改动在关标签、关终端（一个和批量都算）、退出时同「未保存的修改」一起问；「文件」的系统通知标题用终端的名字，点了回到终端。副本放在「设置 › SFTP › 打开文件 › 临时文件夹」（同一个 issue，同 WinSCP 的临时目录；留空用系统的，`LocalFolders::temporary`，不同步）里 ShellRS 自己的子文件夹，改了只影响之后新建的副本。
- **文件列表的命令**（issue #198，用户要做这四项，细节按 Claude 的判断）：「复制名称」在「复制路径」后面，多个每行一个。在终端打开：SFTP 标签两侧是「在新终端中打开」（同 WinSCP 的「在 PuTTY 中打开」；远程新开这台主机的终端标签，带上标签询问后输入的密码，在登录后执行的命令之后 `cd` 过去，同「复制会话」的 `TerminalCopy`；本机新开本地终端，在那个文件夹启动）；右侧栏「文件」不另开终端，是「在终端中打开」（往旁边的终端打 `cd -- '…'` 并回车）和「插入路径」（转义、空格分隔、不回车），同命令片段、全屏程序时不打（`workspace/file_terminals.rs`）；本地终端的「文件」只有「插入路径」（cmd、PowerShell 的 cd 写法不同）；Windows 主机的远程侧都没有（看主机的 `os`）。符号链接只在远程侧：「新建 › 符号链接…」（核心的 `CreateSymlink`，同名就拒绝，目标可以不存在）和「转到链接目标」（服务器的 `realpath`，核心的 `Resolve`；指向文件的进它的文件夹并选中，同「定位」；算跳转，同步浏览不跟）。「移动到…」只在远程侧：填目标文件夹（默认当前，可相对、`~`），核心的 `Move` 先查目标是文件夹、遇到同名就停，用普通 rename，跨磁盘由服务器拒绝；不做剪切 / 粘贴（远程侧的 ⌘V 已是上传）。服务器内复制、压缩解压不做（要 shell 或 SFTP 扩展）。修改所有者 / 组（用户随后要做，细节按 Claude 的判断）在远程侧的「属性」里：两个输入框加菜单，填名称或数字 ID；SFTP 只认数字，名称只从当前文件夹列表里出现过的对应（同 WinSCP，列表里的 uid / gid 存在 `DirectoryEntry::ids`），别的名称要填数字；字段被输入或从菜单选过才算要改（再选一次同一个名称能把里面不一样的改回来），否则各项保持原样；一个 SETSTAT 同时带权限和 uid+gid（核心的 `SetProperties`、`OwnerEdit`，只改一个时用每项自己的另一个，已经一样的不发），递归和权限共用一个勾选，递归改所有者或组先确认；链接跳过（SETSTAT 会改到它指向的）。
- **标题栏**（issue #170，用户定的）：左边是「ShellRS」、主机 / 端口转发 / 凭据三个列表按钮、状态页和新建本地终端（这两个在列表的按钮组外面，不会高亮；新建本地终端在最右，用户定的；它的 ⌄ 见「本地终端」）；右边是快速连接、临时连接、有更新时的更新按钮、主题和设置（侧栏底部不再有「设置」）。列表按钮同右侧栏的工具按钮：点正在显示的那个收起左侧栏（提示写「隐藏侧栏」和 ⌘B），没有单独的「隐藏侧栏」按钮；⌘B / Ctrl+Shift+B 照旧只开关侧栏、展开时恢复上次的列表。左侧栏收起前焦点在里面的，交给中间区（同右侧栏），否则快捷键都失灵。端口转发按钮不显示运行数量（只在无障碍标签里说）。按钮用默认的 medium 档（图标 1rem，同右侧栏的工具按钮；small 档图标太小，用户反映过多次，用户定的）。标题栏和右边的工具栏算窗口外框，固定按 16px 的 rem 排（`title_bar.rs` 的 `CHROME_REM`，经 `FixedRem` 和 `window.with_rem_size`），不跟用户调的界面字号走：各平台都是 32px 按钮配 16px 图标，大字号也不超出 34px 的标题栏（用户定的）；整个 `TitleBar` 都包在里面，含 gpui-kit 在 Windows / Linux 画的窗口按钮。Windows 曾是 28 / 14（试过 32 / 16 觉得偏大），PR #182 后改回同 macOS，嫌大的打开「外观 › 常规 › 紧凑模式」（PR #182 外部贡献，用户定的，默认关）：标题栏 28px、状态栏上下边距 1px（默认字号下 22.5px，原来 28.5px）、工具栏变窄，标题栏和工具栏用 small 按钮（24 / 14）；关着时尺寸一点不变。macOS 的三个窗口按钮跟着标题栏居中：创建窗口时按设置定位置（`window_options`），切换时工作区立即挪过去（GPUI 的 `Window::set_traffic_light_position`），位置都取 `title_bar.rs` 的 `traffic_light_position`。侧栏宽度不受它影响（能拖动、会记住）；状态栏不写死像素，照样跟界面字号走。
- **标题栏功能**（issue #228，用户定的）：「设置 › 外观」里「常规」后面单独一组，照「终端 › 侧栏功能」两排图标（显示在标题栏 / 不显示），点一下移到另一排，不拖动排序（标题栏的位置是定好的），有「恢复默认」。能隐藏的是左边六个（主机、端口转发、凭据、状态页、新建本地终端，旁边的 ⌄ 单独一个，提示叫「更多本地终端」）和右边三个（快速连接、临时连接、主题）；「设置」总是显示（回来的入口），更新按钮照旧有更新才出现。存的是隐藏的按钮（设置的 `title_bar.hidden`，`TitleBarButton::key`，不认识的原样留着），`settings::apply` 放进全局量，标题栏照它画（同紧凑模式）；列表的按钮组按显示着的按钮对应点击。隐藏后靠快捷键和别的入口（手册写明），临时连接、更多本地终端只有标题栏这个入口。
- **Linux 窗口装饰**（issue #196，用户定的）：Linux 上主窗口和「查找文件」窗口默认要客户端装饰（`WindowDecorations::Client`，同 Zed）：标题栏、窗口按钮、阴影、圆角、拖动边缘调大小全由 gpui-kit 画（`TitleBar`、`Root` 的 `window_border`），标题栏跟主题。以前没设、GPUI 默认要系统装饰，KDE、麒麟这类给系统装饰的桌面上（Wayland、X11 都有）系统标题栏压在 ShellRS 的标题栏上面、不跟主题；GNOME 本来就不给系统装饰。「外观 › 常规 › 使用系统标题栏」（只 Linux 有，默认关）改回系统装饰，ShellRS 的标题栏排在下面一行；改了立即对已打开的窗口 `request_decorations`，不用重启（`app/window_decorations.rs` 的 `SystemTitleBar` 全局量，`settings::apply` 设）。桌面说了算：没有合成器的 X11 总是系统装饰，GNOME 打开开关也没变化，gpui-kit 照窗口实际拿到的画。其他平台不设（`None`）。
- **窗口**：默认记住大小和位置：只在点关闭按钮（Windows / Linux 上在窗口被销毁之前，macOS 上在隐藏之前）和退出时从窗口读一次、写进 `window.json`，不跟踪移动（Windows 上关闭按钮先销毁窗口，途中报的位置不对，用户定的）；Linux 上窗口默认自己画装饰（见「Linux 窗口装饰」），标题栏的 ✕ 是 gpui-kit 画的，默认直接 `remove_window`、不经 should-close，所以主窗口的标题栏（工作区、启动失败页、锁屏）都用 `on_close_window` 交给 `app::close_main_window`，同系统关窗：先记位置、再问退出确认（issue #172）；打开时那块屏幕不在就在主屏居中，还在但窗口有一部分出了屏幕就挪回屏幕内。左右侧栏拖动后的宽度记在设置里、下次启动照旧（左默认 280 最窄 180，右默认 320 最窄 220；右侧栏显示 AI 助手时默认 420，宽度另记，用户定的），「设置 › 应用 › 窗口 › 侧栏宽度」恢复默认（用户定的）。「退出前确认」（issue #152，用户定的，默认开）：⌘Q、托盘「退出」、Windows / Linux 关窗口时，中间区有标签（不只是开始页）就先问「退出 ShellRS？打开的会话和标签都会关闭。」，不分辨标签里有没有在跑的（用户定的，规则好懂）；端口转发不算；关掉开关后不再因标签而问，没保存的文件总会问；确认后照常先同步一轮再退出。程序坞退出、注销关机不问。macOS 菜单栏只有「ShellRS」和「窗口」两个菜单，同其他 Mac 应用（issue #88）；⌘H、⌥⌘H、⌘M 是固定键，不进快捷键设置，也不能设给别的功能；不做「编辑」菜单（终端的 ⌘C、⌘V 有自己的规则）。
- **终端交互**：选中复制默认关；右键默认显示菜单；「中键行为」（PR #180 外部贡献）默认无动作，选项同右键、共用 `ClickAction`；程序要鼠标时右键、中键都交给程序（弹程序自己的菜单，如 tmux、herdr），按住 Shift 才照设置（同 xterm、Ghostty，issue #89，用户定的；以前右键从不交给程序）；Alt（Mac 上 Option）+拖动是矩形选区（issue #186，同 PuTTY、Windows Terminal、终端.app），程序要鼠标时 Alt 照旧交给程序、Shift+Alt 才是矩形选区（用户定的；Linux 上有的桌面拿 Alt+拖动移窗口，先不另设键）；Shift+单击把选区延伸到点击处，滚动、翻页后也行，从上次单击处开始也行（issue #233，同 Xshell，用户定的），程序要鼠标时只有 Shift+单击延伸、Shift+拖动照旧重新选（那里只有它能选文字）；粘贴的是剪贴板，Linux 上选中写进 PRIMARY、中键粘 PRIMARY 先不做，有人要再说。远程终端断开后按 Enter 在原标签重连，按 Space 关闭标签页。重连保留断开前的内容（issue #162，用户定的）：旧模拟器的回滚历史和屏幕（带颜色）先画进新的模拟器（`kept_output.rs` 的 `output_for_reconnect`），不复用旧的，否则旧程序开着的鼠标上报、括号粘贴等模式会带进新连接；全屏程序的画面不留，留它下面的；不设开关。Windows / Linux 上终端里 Shift+Insert 固定是粘贴、不发给程序，别的终端快捷键不能占它（issue #145，用户定的）；Ctrl+Insert 同样固定，选中了文字时复制（选区留着）、没选中时发给程序，同 Windows Terminal（issue #158：飞书、元宝的划词选中后按它取文字，原先发给 shell 打出 `5~`，用户定的）；Mac 键盘没有 Insert，照 xterm 发给程序。F3 / Shift+F3（其他平台的查找下一个 / 上一个）只在查找条开着时算查找，关着时交给程序（mc 的「查看」）。Shift+PageUp / PageDown 是「向上翻页」「向下翻页」快捷键，三个平台一样（issue #148，用户定的），一次翻一屏回滚历史；全屏程序没有回滚历史，交给程序。在终端里粘贴文字后状态栏左边显示「已粘贴 N 个字符」3 秒（PR #214 外部贡献：往不回显的 `sudo` 密码提示里粘贴时有反馈），复制（快捷键、右键菜单、Ctrl+Insert、选中复制）后同样显示「已复制 N 个字符」（用户定的）：按字符数、换行不算，只显示数量、不显示内容，不设开关；拖入文件的路径也走粘贴所以也显示，广播到别的终端的、断开没收下的、程序经 OSC 52 复制的不算。状态栏左边这块是工作区一份的提示（`StatusNote`，`Workspace::show_status_note` 给一段时间或一直显示到下一条、`clear_status_note`），别的操作要在状态栏提示也加进它，存成类型、render 时翻译。
- **关闭标签前确认**（issue #205，用户定的）：「设置 › 终端 › 终端交互」里的开关，默认开（`terminal_interaction.confirm_close`）；关闭终端（远程、本地）和 SFTP 标签前先问，×、中键、快捷键、右键菜单、「项目」里的「关闭」都算，断开的也问（同「退出前确认」，规则好懂）；批量关闭只问一次；设置、编辑器标签不问。断开的远程终端里按 Space 关标签不问（`CloseEndedTerminal`）；已经要问传输中、没保存、删除的只问那一个，关掉开关它们照问（`workspace/closing.rs` 的 `Ask`）。UI 测试的夹具关着它，`tests/ui/closing.rs` 打开。
- **终端录制**（issue #121，用户定的）：终端右键「录制当前终端…」/「停止录制当前终端」，系统的保存对话框选文件，默认名 `ShellRS-日期-时间.log`，起始在「下载」、之后是本次运行上一次的文件夹。写纯文本：屏幕显示的行（颜色、控制符去掉，回车覆盖、折行已合好），输入按回显记，不回显的密码不写，全屏程序不记；边录边写，重连接着录，关标签也保存，停止时补上光标所在行。右上角「录制中」带闪烁的红点（减少动态效果时不闪），和查找条同在右上角、在它下面；右键菜单的「停止录制当前终端」用同一种红色（文字和图标），好一眼找到（用户定的）。文件由录制自己的线程写（`terminal/recording.rs`），解析线程只把写完的行放进通道，结束的结果由窗口定时问。
- **标签连接状态**：标签图标彩色就是在线，连接中、断开时变灰（不用小圆点）。只在标签上变灰。
- **登录横幅与连接日志**（issue #212，用户定的；Tailscale SSH 要另行认证时把登录链接放在横幅里）：服务器的 SSH 横幅（`SSH_MSG_USERAUTH_BANNER`，跳板的也算）同 OpenSSH 显示在远程终端里、shell 的输出之前（解析线程直接交给模拟器，不经编码转换和 ZMODEM），SFTP 标签显示在远程一侧「正在连接 SFTP…」下面，链接可点；照 OpenSSH 去掉转义序列和控制字符（核心的 `safe_banner`），不设开关。调试信息照 PuTTY 的 Event Log 做成「连接日志」，不做全局的调试日志文件：SSH 终端和 SFTP 标签的右键菜单（`ShowConnectionLog`），按标签记在内存（最多 2000 行，重连接在下面，关标签就没了），打开时跟着更新，可复制；核心经 `SshPrompts::logging` 交出类型化的步骤（`LogEvent`：经过的代理和跳板、连到的地址、服务器版本、算法、主机密钥、横幅、认证方式和每次的答复），文案在 `ssh/log.rs`；不记秘密（密码、口令、键盘交互的回答，只记问题）。手机端、测试连接、端口转发、外部 CLI 暂时不显示横幅和日志。
- **标签放不下时的列表**（issue #210，用户定的，同 JetBrains）：中间区的标签放不下时，标签栏右边那组的最前面（延迟前面）出现 ⌄，列出没有完整显示的标签（露一半的也算），按标签顺序，点一个切过去、滚进视野；都放得下时没有，分屏时每栏各一个。它放在每种中间区标签的 `title_suffix` 里（`shared::tab_bar_suffix`）：gpui-kit 只给面板留了 `title_suffix`、`toolbar_buttons`（只收普通 `Button`）、`dropdown_menu` 这几个口子，「…」是它画的、去不掉。放没放下由标题在 prepaint 时对着裁剪区量（`shared/tab_list.rs` 的 `TabStrip`），标签栏下一帧照着画；`title_suffix` 在 TabGroup 自己 render 时调用、读不了 TabGroup，所以工作区的标签栏画之前先把这一栏有哪些标签记进去（`set_group`）。⌄ 是 24px 的按钮配 16px 的图标（同标题栏；gpui-kit 工具栏按钮的 12px 太小，medium 的 32px 按钮又撑满 33px 的标签栏，用户定的）。中间区标签栏不放面板自己的按钮（远程终端、SFTP 标签的「SFTP」「重新连接」，本地终端的「重新启动」；用户定的：占地方，标签右键菜单、终端里的右键菜单、「…」里都有）。
- **主机图标一律彩色**：没有品牌色的按地址从固定调色板取色，跨版本不变；绝不能是灰（灰留给离线）。
- **ZMODEM（rz / sz）**：用 `zmodem2`（钉死版本），自动识别、不设开关；进度写在终端里；可以拖文件到远程终端上传。
- **XMODEM / YMODEM**（issue #108，用户要做，细节按 Claude 的判断）：给 U-Boot（`loadx`、`loady`）这类没有 ZMODEM 的设备。开头没有能认出的标记，不自动识别：终端右键「传输文件」里四项（XMODEM、YMODEM 各有发送、接收），先在对方运行接收或发送的命令再选，同 Xshell、SecureCRT。XMODEM 发一个文件，接收时用户在保存对话框里起名（不传名字和大小，按 128 字节补齐 `0x1A`）；YMODEM 发多个，接收到选的文件夹（同 ZMODEM 不覆盖）。自己写的（`terminal/xmodem.rs`），作为 `Zmodem` 的一个状态跑在解析线程上，进度、Ctrl+C、断线、计数同 ZMODEM；所有终端都有（同 ZMODEM），拖放仍是 ZMODEM。不转义控制字符，XON/XOFF 流控下传不了（手册写明）。等最后一个 ACK 时来了文字就当对方已结束：lrzsz 的 `rx`、`rb` 退出时 `tcflush` 会丢掉自己刚发的 ACK，再发 EOT 就是给 shell 按 Ctrl+D。
- **拖文件到本地终端**（issue #181）：同终端.app，把完整路径当粘贴输入（括号粘贴，不回车）：Unix 上特殊字符前加反斜杠、带换行的整段加单引号，Windows 上有空格或特殊字符的加双引号；空格分隔、末尾一个空格；终端拿到焦点（`local_shell.rs` 的 `dropped_paths`）。Claude Code 认得粘贴进来的图片路径，显示成 `[Image #1]`。远程终端照旧 ZMODEM 上传。同一个 issue：剪贴板里只有图片、没有文字时，粘贴（⌘V、右键「粘贴」）替用户按 Ctrl+V（按终端当前的键盘模式编码，同真按），Claude Code、Codex 收到它自己读剪贴板里的图片；不发空的括号粘贴（只有 Claude Code 认），用户定的。
- **终端通知**：只做程序请求的（OSC 9 / 777）和响铃，不做 OSC 133。
- **字号**：界面字号在「外观」里，默认 16、Windows 14（对齐系统 9pt 正文）；⌘= / ⌘- / ⌘0 在终端里调终端字号，在终端外调界面字号。
- **主题**：浅色、深色各选一套，每套都能从全部主题里选（issue #223，用户定的，同 Xshell、iTerm2：浅色界面配深色终端）：每栏先列自己这边的、下面小标题后是另一边的；「界面跟随主题」开着时，选了另一边的主题界面不跟随、只有终端用它（`TerminalThemeSettings::app_theme`）；「界面跟随主题」默认关，界面是中性灰、只有终端配色（用户试过，别改回去）。内置编辑器（和 Kubernetes 的 YAML，别的代码块的语法颜色）的底色、文字和语法高亮跟终端的主题走，「界面跟随主题」开不开、浅色选没选深色主题都一样（issue #231，用户定的：提问者开着 Solarized 终端，打开的文件却是黑底白字）：语法颜色按色相换成主题的 ANSI 色，同界面的其他颜色（`settings/app_theme.rs` 的 `recolor_highlight`）。gpui-kit 把底色和语法颜色放在主题的 `highlight` 里、全局一份，文字、行号、光标和选区用界面的颜色，所以两个编辑器自己设 `editor.foreground` 为文字色；行号、光标、选区仍是界面的。画编辑器时临时换掉整个全局主题能让它们也跟着走，用户嫌绕，不做。默认深色用炭灰，不用近黑。只有内置主题，只收宽松许可的配色。
- **终端背景图**（issue #43、#113）：只铺在终端里，不铺整个窗口；「外观」里浅色、深色各一组「启用」「图片」「透明度」，跟着外观切换；「透明度」是终端底色盖在图上那层遮罩的透明度，越高图越清楚。选的图复制进数据目录的 `backgrounds/`，设置里只记文件名，便携版整个搬走也认得（用户定的）。
- **键盘快捷键**：设置里单独一类，只收主要功能；冲突就拒绝。终端里只按 Ctrl 加字母的通用快捷键让给 shell，所以「关闭标签」在 Windows / Linux 默认 Ctrl+Shift+W（同 Windows Terminal；不把 Ctrl+W 从 shell 抢过来，用户定的），ShellRS 自己的快捷键在 Windows / Linux 上默认用 Ctrl+Shift 加字母（同 Windows Terminal、GNOME Terminal；不用 Xshell 的 Alt，Alt 是 shell 的 Meta 键，用户定的）：macOS 的 ⌘ 在这两个平台换成 Ctrl+Shift（issue #163：Ctrl+T 在终端里发给 shell，开不了第二个），⌘⌥ 换成 Ctrl+Alt；⌘N 新建主机、⌘⇧N 新建分组撞了，分组用 Ctrl+Shift+G；快速连接 ⌘P / Ctrl+Shift+P（同 VS Code 的 ⌘P、Windows Terminal 的 Ctrl+Shift+P，在终端里也能按），原来的「聚焦搜索」快捷键（`focus-search`，⌘K 和终端清屏共用）去掉了，用户定的；同一个键在终端里另有意思的只留字号的 ⌘= ⌘- ⌘0（守卫测试查）；默认键里不留 Ctrl 加字母（守卫测试查），用户自己设的，设置页在下面注明「在终端里这个键发给 shell」；「显示或隐藏 ShellRS」是系统级快捷键，默认不设键。远程终端标签的命令（issue #137）作用于在前的远程终端：复制会话 ⌘⇧D / Ctrl+Shift+D（同 Windows Terminal），打开 SFTP ⌘⇧S / Ctrl+Shift+S（Ctrl+Shift+F 是查找），重新连接 ⌘⇧R / Ctrl+Shift+R（issue #151，连着的也断开重连；不用 ⌘R / Ctrl+R：文件列表的刷新、shell 的历史搜索），显示或隐藏「文件」 ⌘⌥F / Ctrl+Alt+F（Xshell 的文件传输键，⌥ 同右侧栏）。
- **关键字高亮**：设置里单独一类；规则是正则、颜色任意；总开关默认关。预置 11 条是 issue #113 用户分享的方案，颜色保留色相、调到默认浅色和深色背景上都约 4:1；它的「独立纯数字」用了环视，`regex` 不支持，改成 `\b\d+\b`。旧版三条示例一条没改过的，读设置时换成新预置（用户定的）。

## 常用命令

```bash
cargo run                                   # 启动应用（发布版开着时只会激活它：先 ⌘Q 或设 SHELLRS_DATA_DIR）
SHELLRS_SIGN_IDENTITY="Apple Development: …" cargo run   # macOS：先用固定证书签名（scripts/macos-run.sh），钥匙串点过「始终允许」后重新编译不再问
cargo test                                  # 单元测试 + tests/ui/（无头窗口 UI 集成测试）
cargo test --lib                            # 只跑单元测试
cargo test --test ui new_host -- --nocapture   # 按名称片段跑单个 UI 测试
cargo test --test cli_bin                   # shellrs-cli 的端到端测试
cargo test -p shellrs-sync                  # 只跑同步核心（不编 GPUI，快）
cargo test -p shellrs-ssh                   # 只跑 SSH 核心（不编 GPUI）；SFTP 引擎的协议测试用本机的 sftp-server
cargo test -p shellrs-assistant             # 只跑 AI 助手核心（不编 GPUI，不联网：脚本化的假模型）
cargo test -p shellrs-hosts                 # 只跑主机核心（数据库、HostData、同步一轮；不编 GPUI，快）
cargo test -p shellrs-monitor               # 只跑读主机负载的核心（命令和解析；用本机 sh 真跑命令，不编 GPUI，快）
cargo test -p shellrs-mobile                # 手机端的 FFI 层（不带 -p 的 cargo 命令不含它，clippy 也要单独跑）
scripts/build-ios.sh; scripts/build-android.sh   # 手机端的库和 Swift / Kotlin 绑定，产物在 target/mobile/；之后 crates/shellrs-mobile/tests/{swift,kotlin}/run.sh 编译并跑一遍绑定
cargo test -p shellrs-sync webdav -- --include-ignored  # WebDAV 后端对本机 Apache（macOS 自带；Debian 装 apache2）；设 SHELLRS_TEST_WEBDAV_URL/_USER/_PASSWORD 改测别的服务器
cargo test -p shellrs-sync s3 -- --include-ignored      # S3 后端对 SHELLRS_TEST_S3_ENDPOINT/_ACCESS_KEY/_SECRET_KEY 指的服务（CI 起 versitygw）；不设就跳过
cargo test --lib terminal::run -- --include-ignored     # exec --terminal 对 Docker 里的真实 shell
cargo test --lib terminal::zmodem -- --include-ignored  # ZMODEM 对 Docker 里的 lrzsz
cargo test -p shellrs-ssh totp -- --include-ignored     # 动态验证码对 Docker 里的 OpenSSH + Google Authenticator
cargo clippy --all-targets -- -D warnings   # 必须无警告
cargo fmt --check
```

工具链由 `rust-toolchain.toml` 固定；`Cargo.lock` 里的 `gpui-pre*` 和 `cc` 不要随手 `cargo update`。本终端的 `screencapture` 被拦，视觉检查靠 UI 测试或让用户看窗口。

## 架构

Cargo workspace，`cargo` 命令默认覆盖除手机端外的六个包：

- 根包是桌面应用 `shellrs`：单个二进制 crate，带 `src/lib.rs`，好让 `tests/ui/` 驱动生产环境的 `Workspace`。
- `crates/shellrs-sync` 是同步核心（MIT 许可，以后手机端也链接它）：不依赖 GPUI，也不依赖应用的类型；文件格式见它的 `FORMAT.md`。
- `crates/shellrs-ssh` 是 SSH 核心（MIT 许可，桌面和手机共用）：登录（`SshConnector`、known_hosts、认证、跳板、代理）、连接上的通道（pty + shell、exec、SFTP）、探测主机系统、SFTP 传输引擎。不依赖 GPUI 和应用的类型，不产出文案。
- `crates/shellrs-hosts` 是主机核心（MIT 许可，桌面和手机共用）：主机、分组、凭据、端口转发规则、命令片段、项目终端的模型，`HostDatabase`（结构与迁移）、`HostData`（内存为准、写穿 SQLite）、登录快照、`keys/` 里的私钥、秘密接口（`SecretStore`）和不碰钥匙串的实现；同步的导出和应用记录、一轮（`run_round`）、各任务的主体和建同步时的校验。不依赖 GPUI（模型的字符串用它单独的 `gpui-pre-shared-string`）、rust-i18n 和钥匙串，不产出文案。
- `crates/shellrs-assistant` 是 AI 助手的核心（MIT 许可，桌面和手机共用）：三种模型协议和请求地址的规则、SSE、一轮对话的 loop（重试、步数上限、上下文、停止）、工具的规则（批准、危险标记、截断、脱敏）、对话库 `assistant.db` 和模型服务对话框的预设表（名称由应用翻译）。不依赖 GPUI、主机核心和应用，不读钥匙串，不产出文案；时间和随机数只经 `Env` 取（守卫测试查）。工具调用以事件交给应用执行、`answer` 回来。
- `crates/shellrs-monitor` 是读主机负载的核心（MIT 许可，桌面和手机共用，issue #220 时从三份合成一份：手机两端的 `HostReading` 和桌面的「系统监控」「进程管理」，桌面的状态页也用它）：一条 `sh -c '…'` 只用 shell 内建命令读 `/proc`，加上它的解析、速率（`Tracker`，比上一次读数算，隔太久、计数回退不算，进程按 PID 加启动时间认）；`StatusReader` 管每次读什么（系统每次连接一次、磁盘和失败的服务每 30 秒、详情只在显示时）和 3 分钟的曲线，「进程管理」的读法在 `processes`；`history` 是「历史命令」读 bash、zsh、fish 历史文件的命令和解析（右侧栏和手机共用；主机记的历史文件能写成什么样的规则 `is_history_file` 也在这里，同步核心经它重新导出，所以 `shellrs-sync` 依赖它），`tmux`、`services`、`docker`、`connections` 是右侧栏「tmux」「系统服务」「Docker」「网络连接」的命令和解析（和手机共用，结束进程、读命令行在 `processes`），这几个改动主机的命令没做成时的原因是不带文案的 `Refusal`，Docker 的是 `docker::Complaint`；`gpu` 是 `nvidia-smi`、`npu-smi` 的命令和解析（右侧栏 GPU/NPU 和状态页共用）加状态页的 `GpuReader`，`containers` 是 `docker ps` / `docker stats` 的命令和解析加 `ContainerReader`（状态页用；右侧栏的 Docker 要的多，在 `docker`）；测试用的假工具在 `testing::Tools`（一个只放替身程序的 PATH）。只依赖 `serde_json`（Docker 回答的是 JSON），不起进程、不连网、不产出文案，时间由调用方传进来（守卫测试查不读时钟）；命令在应用自己的连接上跑，输出交回来。改命令要经得过各种登录 shell（单引号里没有 `'`、`!`、换行、`\\`，有测试查），并用本机 `sh` 在假的 `/proc` 上真跑一遍。
- `crates/shellrs-mobile` 是手机端的接口（MIT 许可，UniFFI 生成 Swift / Kotlin 绑定）：包着 SSH 核心、主机核心（主机、分组、凭据、命令片段、同步）、AI 助手核心和读主机负载的核心（`StatusReader`，手机的「状态」用；还有「历史命令」「tmux」「系统服务」「进程管理」「Docker」「网络连接」「GPU/NPU」的命令和解析），不在 `default-members` 里，要 `-p shellrs-mobile`；用法、构建和线程规则见它的 `README.md`。
- `design/mobile` 是手机端两个 App 共用的界面样式：规范、颜色和字号（`tokens.json`）、图标，`generate.py` 写出两端的代码（两个仓库检出在旁边时）。改样式从这里改，不改生成的文件；和电脑版的界面无关。

模块按能力划分：功能模块不依赖 `workspace`（窗口壳），也不碰彼此的内部。

- `app/`：全部用户动作（`actions.rs`）、快捷键、数据目录路径、图标、退出守卫。
- `host/`：重新导出主机核心，加上应用自己的：GPUI 外壳 `HostStore`（`Deref` 到 `HostData`）、标签和错误的文案（`describe.rs`）、标签的连接状态、主机树和对话框、导入（`import/`）、`ssh://` 链接、快速连接。
- `connection.rs`：测试连接（问答类型在核心，这里按原来的名字重新导出）。`ssh/`：重新导出核心，加上应用自己的：错误和问答的文案（`describe.rs`）、远程终端传输、测试连接的实现。`telnet/`、`serial/`：各自的终端传输。
- `terminal/`：本地 PTY、驱动 `alacritty_terminal` 的引擎、`TerminalView`、关键字高亮、目录报告、ZMODEM、`exec --terminal`、录制。
- `sftp/`：重新导出核心的传输引擎（批次、并行、断点续传、重连），加上本机侧（目录、废纸篓）、引擎事件的文案和接到 SSH 的胶水。`explorer/`：SFTP 标签和右侧栏「文件」的界面、查找文件、预览。`editor/`：编辑器标签。
- `network/`：ShellRS 自己的网络请求走的代理（「应用 › 网络」）。`forward/`：端口转发的运行和界面。`credential/`：凭据界面。`project/`：「项目」的树和对话框（模型在主机核心，打开、保存和恢复终端在 `workspace/projects.rs`）。
- `status/`：状态页（标签、卡片、表格、详情、选择主机、每台主机的连接和读取），读法在 `shellrs-monitor`，处理器在 `workspace/status.rs`。
- `monitor/`、`gpu/`、`netstat/`、`processes/`、`services/`、`docker/`、`kubernetes/`、`tmux/`、`history/`、`snippets/`：右侧栏工具，各自是「命令 + 纯解析模型 + 面板」；「系统监控」「进程管理」「GPU/NPU」的命令、解析和速率、「历史命令」的命令和解析在 `shellrs-monitor`，这里只有面板和文案（「tmux」「系统服务」「Docker」「网络连接」的命令和解析、结束进程和读命令行也在 `shellrs-monitor`，这里把 `Refusal`、`Complaint` 和 Docker 详情的标题、字段写成文案；GPU 的错误和健康状态的写法在 `gpu/model.rs`，状态页也用）。
- `secrets/`：系统钥匙串（`KeychainSecretStore`），接口和其余实现在主机核心。`settings/`：设置与设置页（「云同步」页在 `sync_page.rs`）。`cli/`：外部 CLI。`update/`：在线升级。`promotion/`：开始页底部的官网推荐。`analytics/`：匿名统计。
- `sync/`：重新导出主机核心的同步，加上应用自己的：`SyncService`（什么时候同步，以及创建、加入、改密码、移除设备、关闭这些任务）、对话框和错误的文案（`describe.rs`）；一轮怎么走在核心的 `sync/round.rs`，导出、应用记录在核心的 `data/sync.rs`，处理器在 `workspace/sync.rs`。
- `workspace/`：窗口壳，持有 store、`DockArea` 和**全部动作处理器**，按领域拆文件。`shared/`：多个功能共用的展示片段。

## 关键约定与坑

### 状态与持久化

- **内存说了算，写穿。** `HostData` 改内存 → 写库；`HostStore` 调完再 `settle`：失败发 `PersistFailed`、有改动才 `notify`。写失败时内存照样改，绝不静默吞掉。设置同理写穿 `settings.json`。
- **秘密只进钥匙串**，有守卫测试；`SecretStore` 是阻塞的，只在后台调用；秘密不放进派生了 `Debug` 的结构。ShellRS 保存的私钥在 `keys/`；用户自己的私钥文件从不改动或删除。
- **Linux 上读不到秘密先解锁 default 钥匙串再读一次**（`secrets/keychain.rs`，issue #190，用户定的）：Fedora 45 起的 Secret Service 是 oo7，它搜不了锁着的钥匙串，里面的秘密回的是「没有」而不是「锁着」，不会弹解锁框（linux-credentials/oo7#614）；自动登录时登录钥匙串开机后一直锁着，保存的 Key、密码看起来每次重启都丢了。解锁框是系统弹的，同保存秘密时。
- **登录快照在 UI 线程解析**：工作线程拿到的是查好凭据和跳板的 `HostLogin`，不读 store。
- **对外只给 `PublicId`**，不给内部 id。
- **改表**：升 `SCHEMA_VERSION`、加一步迁移和「旧库升级后与新库比对」的测试；表都是 `STRICT`；库只往前升，迁移前先备份。推到 main 的迁移步骤就当已发布、不再改（开发版的库已经跑过它），没发版也一样，再加列另起一步。
- **发布后不能改的标识**：更新清单地址和平台 key、开始页推荐的清单地址和字段名、统计计数的键和安装类型、凭据的 `keychain_id`、同步密钥和同步位置登录密钥（WebDAV 密码、S3 Secret Key）的钥匙串账户 `sync:keyring`、`sync:login`、`Shortcut` 的 `id`、`ToolKind::key`（含 `assistant`）、主题 key、界面语言的设置值（`system` / `zh-CN` / `en` / `ja`）、AI 助手模型服务的钥匙串账户 `ai_key:`、应用代理密码的钥匙串账户 `app-proxy`、Telnet 登录规则密码的钥匙串账户 `login_rule:`、主机「退格键发送」存的值（`delete` / `control-h`）、主机「编码格式」存的值（`utf-8` / `gbk` / `big5` / `shift_jis` / `euc-jp`）、主机「空闲保活」发送内容存的值（`enter` / `nul` / `command`）、批准方式和执行方式的设置值（`ask` / `approve_for_me` / `full_access`、`background` / `terminal`）、模型服务的接口类型（`anthropic`、`openai`、`openai_responses`）、`panel_name()`、目录跟随的标记文本、导出 SSH 配置里分组注释的写法（`# ShellRS group:`）、「标题栏功能」存的按钮名（`TitleBarButton::key`）；同步的一切（`crates/shellrs-sync/FORMAT.md`：远程目录和文件名、`SRSY` 信封、`vault.json` 字段、记录的 kind 和字段名、配置码的 `shellrs-sync:` 前缀和 `SRSC` 信封及其载荷的字段名）。
- **一个数据目录只跑一个 ShellRS**：启动时先连外部 CLI 的套接字，连得上就交给已在运行的那个。CLI 协议只加变体，不升版本。

### 多语言

- 文案在 `locales/<模块>.yml`，最外层写键的全名，下面 `zh-CN`、`en`、`ja` 并排。代码用 `crate::i18n::t!` / `tn!`（带数量，英文分 `.one` / `.other`，中文、日文只有 `.other`）。
- 键说用途，一句话一个键，不拼片段；插值写 `%{name}`。以 `%`、`{` 开头或含 `: ` 的值要加引号，否则那条文案会悄悄没了。
- 中文是源语言，改中文时英文、日文一起改，加文案就三种一起加。实体里不存翻译好的字符串，render 时翻译，语言切换即时生效。
- 英文按 Design Guides：sentence case、单字符 `…`、按钮写结果，不写 Please / successfully。
- 日文同官网的日文页：句子用です・ます，按钮、菜单、标题用短的名词短语（「保存」「名前を変更」）；日文和英文、数字之间加半角空格（「SSH ホスト」「%{count} 台のホスト」），全角标点（、。（）：？）旁边不加；引用界面文字和名称用「」；不用简体字（守卫测试查常见的几十个，还有中文的「，」）；长音照微软的写法（フォルダー、サーバー、ユーザー、エディター）。
- `src/i18n.rs` 的守卫测试检查三种语言齐全、占位符相同、键都被用到、`src/` 和 `crates/shellrs-ssh`、`crates/shellrs-hosts`、`crates/shellrs-mobile` 里测试以外没有中文字面量（语言名那种要留的加 `// i18n: keep`）。

用词表（新文案照此）：

| 中文 | English | 日本語 |
|---|---|---|
| 主机（台）/ 分组 / 地址 / 用户名 | host / group / address / username | ホスト（台）/ グループ / アドレス / ユーザー名 |
| 凭据 / 密码 / 密钥 / 私钥 / 口令 | credential / password / key / private key / passphrase | 認証情報 / パスワード / 鍵 / 秘密鍵 / パスフレーズ |
| 认证：密码 / 使用凭据 / 无密码 | Password / Credential / No password | パスワード / 認証情報 / パスワードなし |
| 连接方式：直接连接 / SSH 跳板 / 代理连接 | Direct / Jump hosts / Proxy | 直接接続 / 踏み台 / プロキシ |
| 跳板 / 堡垒机 | jump host / bastion host | 踏み台 / 踏み台サーバー |
| 临时连接… / 开始页「快速连接」 / 外部连接 / 最近连接 | Quick connect… / Find a host / external connection / Recent | クイック接続… / ホストを検索 / 外部接続 / 最近の接続 |
| 本地终端 / 远程终端 | local terminal / remote terminal | ローカルターミナル / リモートターミナル |
| 连接 / 断开连接 / 重新连接 | Connect / Disconnect / Reconnect | 接続 / 切断 / 再接続 |
| 目录、文件夹 | folder | フォルダー |
| 本机 | this computer | このコンピューター |
| 项目 / 新建本地终端 | Projects / New local terminal | プロジェクト / 新しいローカルターミナル |
| 删除 | Delete（不用 Remove） | 削除 |
| 正在读取… / 读取失败 | Loading… / Couldn’t load | 読み込み中… / 読み込めませんでした |
| 端口转发 / 命令片段 / 右侧栏 / 撰写窗格 / 命令广播 | port forwarding / snippets / right sidebar / compose pane / broadcast input | ポートフォワーディング / スニペット / 右サイドバー / 入力ペイン / ブロードキャスト入力 |
| 同步 / 配置码 / 钥匙串 / 便携版 | sync / setup code / keychain / portable | 同期 / セットアップコード / キーチェーン / ポータブル版 |

### GPUI / gpui-kit

- **等上游更新的事记在 `docs/upstream.md`**：问题、上游 issue / PR 地址、状态、临时办法和上游更新后要做什么。新遇到要等上游的就加进去，升级 gpui-kit 或 russh-sftp 时过一遍，了结的删掉。
- **`vendor/gpui-pre-linux` 是打了补丁的 GPUI Linux 平台**（issue #72）：X11 上和输入法的握手完成前窗口就拿到焦点时，GPUI 发出被拒的请求、随即永久丢掉输入法；补丁让它在握手完成前什么都不发。经根 `Cargo.toml` 的 `[patch.crates-io]` 替换，不是 workspace 成员；改动标 `ShellRS patch`，来龙去脉和复现办法在 `vendor/README.md`。升级 gpui-kit 换了它的版本时（cargo 警告 patch 没用上），照新版本重新复制、合补丁；上游修好就删掉。测试版经用户确认后再给 Zed 提 PR（用户定的）。
- **`vendor/zed-xim` 是打了补丁的 XIM 客户端**（issue #207）：fcitx 4（银河麒麟 V10、统信、搜狗输入法）经 XIM 交来的中文是 GB2312 段的 COMPOUND_TEXT，crates.io 上的 `zed-xim` 0.4.0-zed 用老 `xim-ctext` 0.3.0 解不了就 panic，一打中文 ShellRS 就崩；补丁把依赖换成 `xim-ctext` 0.5.1，解不了的记日志、丢掉那次的文字。同样经 `[patch.crates-io]`、标 `ShellRS patch`，细节在 `vendor/README.md`；升级时 cargo 警告它的 patch 没用上，就照新版本重新复制、合补丁，上游修好就删。
- **一个命令一个处理器**：按钮、菜单、快捷键都派发 `app/actions.rs` 里的动作，由 `Workspace` 处理，不写临时闭包改状态（对话框内部自己的状态除外）。
- **覆盖层归 `Root`**（gpui-kit 0.7 起）：对话框、抽屉、通知由 `Root` 画，是 `Workspace` 的兄弟，不在它的派发路径上。对话框里要交给工作区的命令，经持有者的 `FocusHandle` 派发（`dispatch.dispatch_action(..)`），不用 `window.dispatch_action`；对话框里的快捷键，`on_action` 和 `key_context` 挂在同一块区域上、再转给持有者（见 K8s 的 YAML）。模态对话框开着时工作区的快捷键不生效。
- **焦点**：`dispatch_action` 只到焦点路径上的处理器，工作区里必须有东西持有焦点；不要聚焦工作区根节点；中间区面板在 `set_active(true)` 里收下焦点；对话框关掉后焦点为空，要经工作区的 focus handle 派发。焦点监听器里改状态要 `defer_in`。
- **后台线程不直接唤醒前台任务**，由 UI 定时轮询事件。
- **渲染回调不读取实体**（树行、表格单元），只传快照。窗口还没挂上 `Root` 时不能弹通知（用 `notify_once_open`）。
- **对话框**：都要 `.overlay_closable(false)`；表单错误用 `form_error_notification`。底部的取消、确定用 `DialogClose`、`DialogAction` 包着（它们从对话框里面发 `Cancel`、`Confirm`，焦点在哪都行），不自己 `window.dispatch_action`。应用锁的锁屏用 `deferred` 画在所有覆盖层之上并自带焦点约束，上锁时开着的对话框留在下面，解锁后还在（用户定的）。
- **右键菜单挂在容器上，不挂在行上**；滚动条挂在不滚动的外层上；`Select` 要放进有尺寸的容器；`uniform_list` 的行必须等高。
- **右键菜单直接用 gpui-kit 的 `ContextMenuExt`**（gpui-kit 0.12 起，issue #154 的两处上游修复：longbridge/gpui-kit#4105、#4113）：builder 返回空菜单时不弹、焦点不动；嵌套的菜单里最内层的接住右键，它的菜单为空就交给外层在指针下的菜单，所以「这里没什么可做」就返回空菜单。`DataTable` 自带一个空菜单，带表格的列表把菜单挂在表格外面的容器上（`explorer/marquee.rs` 的 `list_menu`）；行和列标题在捕获阶段记下按在哪，右键点在空白处清选择要等它们记完（`defer_in`）。以前自己包的 `shared::RightClickMenu` 和表格上面那一层菜单都去掉了：空菜单时它延后交还焦点，会把焦点从接着打开的外层菜单上抢走。
- **按上一帧的尺寸重排**：render 拿不到布局尺寸，用 `canvas` 在 prepaint 记下、变了再重画。
- **颜色**：用主题 token 和 rem，`px` 只用在 API 要 `Pixels` 的地方；要彩色图标就不能用 `Icon`（它是单色遮罩）。
- **图标**：`CatalogIcon` 列着全部 lucide 名字，但只打包 `app/assets.rs` 的 `ExtraIcons` 里列出的（另加组件库默认的那些），漏列的编译得过、画出来是空的；新用一个就加进去（守卫测试查）。gpui-kit 带的 Lucide（1.43.0）里没有的，从新版 Lucide 原样复制进 `assets/icons/lucide/`（`assets.rs` 的 `LUCIDE_ICONS`，旁边放它的 ISC 许可），用 `Icon::path`；gpui-kit 的目录有了就改回 `ExtraIcons`、删掉副本。
- **快捷键改了要重建整个 keymap**（GPUI 删不了单条绑定），见 `app/shortcuts.rs`。键的文字（设置里存的 `cmd-shift-n`）用 `app::parse_keys` / `unparse_keys` 读写；`KeyBinding::new` 只收字面量（平台主键用 `primary!`），运行时拼的键用 `KeyBinding::load(…, cx)`。
- **标签页全部可关**，关闭走 `DockArea::remove_panel`。左右侧栏各是一个面板，不用 `set_dock` 换；当前标签只经 `Workspace::set_active_tab` 改。

### SSH

- 所有登录都走核心的 `SshConnector`；known_hosts 写在数据目录，不碰 `~/.ssh/known_hosts`。没人能回答的问答（测试连接、exec、重连）当场拒绝，不能挂住。
- 询问后输入、被接受的密码和口令经 `SecretSource::accepted` 告诉连接的秘密来源；只有标签的 `RememberedSecrets`（`SshConnector::remembering` 包在钥匙串外面、先读它）记下，钥匙串从不保存输入的东西。打开 SFTP 从标签出发的走 `OpenSftpFromTerminal` / `OpenSftpFromExplorer`，`OpenExplorer(HostId)` 只给主机列表这类不从标签出发的。
- 算法按 OpenSSH 默认（另加了老堡垒机要的 ECDH nistp 和 ≥ 2048 位的 DH；russh 默认去掉的 hmac-sha1 补回来，同 OpenSSH），列表在核心的 `algorithms.rs`；主机「允许旧算法」时再在最后加 CBC 加密和 SHA-1 密钥交换（3DES 要另开 russh 的 feature，没加）。
- 密码登录在服务器两种都支持时先走 keyboard-interactive、再走 password，同 OpenSSH、PuTTY（issue #4：绿盟 OSMS 只在键盘交互里认密码，password 方式输对了也拒，用户定的）；保存的密码每种方式各送一次，答它唯一的隐藏问题。没人能回答键盘交互问的别的（外部 CLI、转发）时，先用空答案结束这一轮（`close_unanswered`，中途另起一种方式服务器可能不回），再退回 password 方式，不至于从能连变成连不上。
- 只有网络类错误才自动重连。
- **关连接走核心的 `hang_up`**（issue #140）：先 ping 一次（服务器按顺序回答，回了就说明它之前发的都读过了；russh 自己关通道不等服务器回的 CLOSE，有没读的数据时关 socket 会发 RST，服务器就丢了 DISCONNECT），再发 DISCONNECT、等会话任务结束。只把 `disconnect` 放进队列不够：终端的单线程 runtime 随即被丢掉，消息根本发不出去。
- **连接中途断开不是退出码 0**：`channel.wait()` 返回 `None` 且没收到退出码时，终端报 `Lost`，原因从会话任务的结束结果取（`why_lost`，`describe_lost` 翻译）；退出码可能在 EOF 之后才到，读到 `Close` 才算结束。
- **Windows 上 SSH socket 设 `TCP_MAXRT` 150 秒**（`connection.rs` 的 `tune`）：系统默认重传 5 次、约 20 秒就中止连接，VPN 抖一下就断；由 keepalive（30 秒 × 3）决定何时放弃。
- 外部连接只开一个通道：用户的堡垒机多开通道就断会话。保存的 SSH 主机勾「网络设备 / 受限 Shell」（issue #102，用户定的；主机的 `shell_only`，跟着同步，外部 CLI 不设、手机端保留）也一样（`HostLogin::shell_only`）：不探测系统，右侧栏只留不执行命令的工具。探测系统的通道在终端主循环里开、10 秒超时（`ssh/transport.rs`），不在显示输出之前等：H3C 交换机 VTY 线路占满时不回应第二个通道，以前终端只剩光标。
- **代理命令**（`proxy_command.rs`）：Unix 上同 OpenSSH 跑 `sh -c "exec <命令>"`、自成进程组，连接结束先给整组发 SIGHUP、1 秒后还在就 SIGKILL（`Drop` 里同步发 SIGHUP，runtime 可能随之被丢掉）；Windows 上 `cmd /S /C "<命令>"` 用 `raw_arg`（`arg` 的转义 cmd 不认），放进关闭即结束的 Job Object；macOS 在 PATH 后补 Homebrew、MacPorts、`~/.local/bin`、`~/go/bin`（从访达启动只有系统目录，用户定的）。stderr 一直读空、留最后 4 KiB，登录失败时命令若已退出，错误换成 `ProxyCommandExited`（退出码和最后几行）。`%h`、`%r` 代入的值有空白或 shell 特殊字符就拒绝（同 OpenSSH 9.6）。手机上不启动进程，报 `ProxyCommandUnsupported`。
- 右侧栏工具的命令写成一行 `sh -c '…'`，要经得过 bash、zsh、fish、csh；各工具都有用本机 `sh` 真跑脚本的测试。

### SFTP

- 每个标签独立连接、独立传输引擎，批次排队。
- **只发 WinSCP 也发的请求**：用户的堡垒机收到 `fsetstat`、`fsync@openssh.com` 等会断会话，所以不用任何扩展；`bastion_server` 测试守着这条。
- 下载严格按偏移顺序写 `.filepart`（续传只信它的长度）。文件操作从不跟随符号链接。
- 选择归面板、不归表格；「名称」格才是项目，其余地方拖动是框选。
- 编辑器和预览先读后开，走 SFTP 标签自己的连接。
- 用其他程序打开的远程文件（`explorer/external_open.rs`）：副本在「临时文件夹」（留空是系统临时目录）的 `ShellRS-open-<数据目录的 FNV 哈希>/<随机>/<原名>`（0700；一个数据目录只跑一个 ShellRS，所以这次运行第一次用到某个 `ShellRS-open-…` 时清掉上次留下的，`sftp/local.rs` 的 `cleared_once`；只清这个子文件夹，用户选的文件夹本身和里面别的东西从不动），核心的 `FetchFile` 流式复制、`WriteFileFrom` 流式原地写回（`sftp/edit.rs`，同编辑器的核对和「写了一半」）。每秒看一次副本的大小和修改时间，两次一样才写回（照 WinSCP 轮询，不用文件通知：先写新文件再改名的编辑器会让通知断掉）；重新复制已有副本时原地改它（副本 `Drop` 时删文件夹）。启动程序和副本的位置在 `LocalDirectoryProvider` 的 `open_with`、`external_copies`：UI 测试的替身只记下、不启动程序；平台实现在 `sftp/open_with.rs`（macOS `open`、`open -a`，Linux `xdg-open`，Windows `ShellExecuteW` 不给动词，没关联时系统弹「打开方式」），不用 GPUI 的 `open_with_system`（它不交回失败）。
- Windows 快捷方式由系统 Shell 读（`IShellLinkW`，`sftp/shortcut.rs`），不用第三方 `.lnk` 解析库；目标是不是文件夹看快捷方式里记的属性，不去访问目标（断开的网络盘会卡住列表）。COM 用单线程套间、每次用完配对释放：`trash` 在同一批后台线程上也这样启动 COM，别的方式留下会让它 panic。

### 端口转发

- 规则在 store，运行状态在 `ForwardManager`；首次登录可以问，重连不问；发现断线靠处理器被丢弃。

### 外部 CLI、升级、发布、平台

- 外部 CLI 经正在运行的应用执行，命令本身不读钥匙串、不开数据库；改动在 UI 线程逐条做。Unix 套接字 0600 并核对 uid，路径超过 `sun_path` 的上限（便携版放得很深时）就改放 `$XDG_RUNTIME_DIR`、按数据目录的散列命名，否则绑不上、ShellRS 起不来；Windows 用带 DACL 的命名管道。exec 和传输都不许挂住。
- `exec --terminal` 的细节在 `terminal/run.rs`；真实 shell 的测试在 Docker 里（CI：`shells.yml`）。
- **Windows** 只在 CI 上编译和测试：`windows.yml` 按路径触发，新加 `cfg(windows)` 代码的文件要加进那个列表。发布版是 GUI 子系统，命令行由 `shellrs-cli.exe` 承担。C 运行库静态链接（`.cargo/config.toml` 的 `+crt-static`）：动态链接要 `VCRUNTIME140.dll`，LTSC 版和没装 VC++ 运行库的系统启动不了；`scripts/windows-runtime.ps1` 在 CI 里查两个 exe 的导入表。
- **Windows 的本地终端用随附的 ConPTY**（issue #189）：`conpty.dll`、`OpenConsole.exe` 放在 `shellrs.exe` 旁边，进安装程序和便携版 zip。portable-pty 优先加载程序旁的 `conpty.dll`，它再启动旁边的 `OpenConsole.exe`，不用系统的 conhost：系统的落后于 Windows Terminal 的，滚轮到了 Pi 这类全屏程序那里变成上下键，Pi 在本地 Git Bash、PowerShell 里滚不动，SSH 上和 Zed 里正常（用户把 Zed 的这两个文件拷过来就好了）。来自微软的 NuGet 包 `Microsoft.Windows.Console.ConPTY`（MIT），版本和 SHA-256 钉在 `scripts/windows-conpty.ps1`，换版本只改那里；`windows-runtime.ps1` 连它们的导入表一起查；windows CI 把它放进 `target/debug/deps`，测试里的本地终端也跑在它上面。`cargo run` 的开发构建没有，用系统的。
- 在线升级、统计和开始页推荐在 UI 测试里都没有真实服务，测试从不联网；统计新加计数要同步两份手册「隐私」一章（`docs/manual/{zh,en}/privacy.md`）的清单。
- **发布走 tag**（需人工批准）。更新日志由改版本号的提交写，中英两份（`CHANGELOG.zh.md`、`CHANGELOG.md`）都要有，功能提交不改。
- macOS 上关窗口是隐藏，⌘Q 才退出。

### 同步核心（`crates/shellrs-sync`）

- 时间和随机数只经 `Env` 取（守卫测试查），一轮的结果只取决于参数；测试用 `FixedEnv`。
- 一轮分两步：`pull` 什么都不写；应用在一个事务里应用改动并保存它返回的状态，期间记录有变就丢掉结果重来；之后才 `push`。
- 应用交出的每条记录带 `edited_ms`：只在用户改（或替用户改，如删凭据后主机改回自己登录）时变；同步写入的记录保持原值，新建的为 0。
- 秘密（`secret.*` 记录：登录密码、代理密码、凭据的密码、口令、私钥）一律同步，没有开关；明文只在加密的设备文件里：`SyncState` 里只有用数据密钥加密的密文（`to_bytes` 里找不到明文，有测试查），存进数据库的上传摘要也不哈希秘密内容；交给应用的 `Secret` 的 `Debug` 不显示内容、用完清零。
- 应用这一轮读不出秘密（钥匙串被锁、没有 Secret Service）要把 `secrets_read` 设成 false，读不出的单条（私钥文件）和一轮带来、还没写进去的秘密列进 `unreadable`：它们原样保留，绝不当成删除，`pull` 再交一次。没写进去的秘密按同步键记在数据库的 `sync_pending`（只有键），和改动同一个事务写下，写成功才删。
- 同步的密钥（`Keyring::to_bytes`，存在钥匙串的 `sync:keyring`）只带最新 8 代数据密钥：Windows 凭据管理器一条最多 2560 字节，约 25 代；更旧的在文件或状态用到时，用包裹密钥从 `vault.json` 取回，不用密码。`vault.json` 保留全部代。
- 钥匙串只读变过的秘密：编辑时间（`secret_edits`）等于 `SyncState::edit_seen` 的不读，列进 `unchanged`，由状态里存的那份顶上；用户删除秘密也要记编辑时间，否则删除传不出去。不然每轮读一遍全部秘密，未签名的开发版或点了「允许」而非「始终允许」的用户每轮都被钥匙串问一遍。
- 记录新加字段时，同时加进 `wire.rs` 的 `known_fields`：`write_into` 把不在列表里的字段当成别的版本的、从旧副本原样保留，本机的修改就被旧值盖回去（主机的代理命令 `command` 漏过，改了同步一轮就变回旧命令；守卫测试查）。
- 格式（`FORMAT.md`）发布后不能改；`testdata/v1` 的金样文件以后每个版本都要能读。发布前不留兼容旧数据的代码：每个字段都写出、读时缺了就算坏记录，不补默认值。发布后新加的字段（`FORMAT.md` 里标 ¹，如片段分类的 `parent`、`sort_order`）读时缺了按旧版本的样子补（`Reader::later`），旧版本靠「不认识的字段原样保留」带着它走；本机默认值要和补的一样，否则升级后每条都被当成过时的副本。
- 请求出错要说清楚（issue #120 只有一个裸的 HTTP 424）：WebDAV 的拒绝写明是哪个请求、哪个路径，加上服务器写的说明（去掉标记，最多 160 字）；TLS 拒绝了证书单独报 `StoreError::Certificate`（不信任、名字不对、过期、其他，桌面翻译成能照着做的话，群晖等 NAS 默认是自签证书；手机端的接口还没有这一类，暂时归 `Io`）；连接失败带上全部原因（`store::unanswered`，reqwest 自己只写地址）。
- WebDAV 后端（`store/webdav.rs`）只用 PROPFIND、GET、PUT、DELETE、MKCOL。ETag 不论强弱都当标签（Apache 给刚写的文件头一秒弱 ETag，`If-Match` 永远不匹配弱的），条件写被拒先 PROPFIND 核对再算冲突；服务器不给 ETag 就用修改时间加大小拼，离服务器的 `Date` 太近就带疑点标记；列目录不给、读文件却给 ETag 的（nginx），读写也改用时间加大小，否则每轮都把别的设备的文件重下一遍。测试起的 Apache 要在自己的进程组里（`process_group(0)`），它退出时会给整个进程组发 TERM，把 cargo 和 shell 一起杀掉。
- S3 后端（`store/s3.rs`）自己签名（SigV4，`hmac` + `sha2`，不引 SDK），有对照 AWS 官方示例的测试；它和本地文件夹后端是仅有的两处可以读系统时间的地方（签名要用，守卫测试里列着）。条件写（`If-None-Match: *`、`If-Match`）被服务回「未实现」就改成先 HEAD 再写；时钟偏差过大被拒时按服务的 `Date` 校正重签一次。
- 这个 crate 是 MIT：只放作者自己写的代码，不从别人贡献的 GPL 代码里复制。

### SSH 核心与手机端（`crates/shellrs-ssh`、`crates/shellrs-mobile`）

- **核心不产出文案。** 失败是 `anyhow` 链里的类型化叶子错误，链要留着：是不是网络错误、缺不缺凭据都沿链判断（SSH、SFTP 各一份 `is_network_error`，规则不同）。桌面端在 `ssh/describe.rs`、`sftp/describe.rs` 沿链逐节翻译、用「: 」连起来；手机端由 FFI 层把链归成扁平的 `FailureLink`，交给 App 翻译。核心类型不加 `#[non_exhaustive]`，加了变体 `describe` 编译就报错；FFI 的 `failure.rs` 也要跟着加，否则落到 `Other`。
- **核心不依赖应用。** 秘密经 `SecretSource` 读（阻塞，放进 `spawn_blocking`）；agent、默认私钥目录、NAT64 是 connector 的配置（手机上没有 agent 和 `~/.ssh`，要开 NAT64）。核心的 Rust API 在 workspace 里随时可改。
- **稳定的只有 `shellrs-mobile` 的接口**：改名、删字段就得和 App 一起改。导出的方法不能叫 `close`（Kotlin 的 `AutoCloseable` 占了，生成的代码编不过），结束用 `disconnect()` / `end()`。错误类型（`uniffi::Error`，在 Kotlin 里是异常）的字段不能叫 `message`、`cause` 这些 `Throwable` 的成员，同样编不过，Swift 却不报（守卫测试查）。生成的 Swift、Kotlin 要编得过、跑得通：`tests/swift/run.sh`、`tests/kotlin/run.sh`（CI：`mobile.yml`）。
- **FFI 层**：每个数据目录一个 `Core`，它持有多线程运行时；导出的方法里不直接用 tokio，一律 spawn 到 `Core` 的运行时、包一层 abort-on-drop（Kotlin 取消协程会中止后台任务；Swift 取消 `Task` 不会，UniFFI 还没传过去）。事件用拉（`next_event`）：终端泵一直把通道读空、放进合并缓冲区（russh 没有背压，读慢了会卡住整条连接），超出上限丢最旧的并报 `OutputDropped`；提问走无界队列。
- **手机端的主机和同步**：`HostData` 放在 `Mutex` 里（`store.rs` 的 `Shared`），每次写完照桌面的 `settle` 做：钥匙串任务按顺序放到阻塞线程池、事件进 `HostStore::next_event`；保存主机、凭据的方法等钥匙串写完才返回；`connect_host` 连上后照桌面探测主机系统（只许一个通道的堡垒机除外）。钥匙串是 App 实现的外部 trait `Keychain`（账户名同桌面，含 `sync:keyring`、`sync:login`），秘密只经 store 写，App 自己写进去的同步不知道。同步的位置存在数据目录的 `sync.json`，什么时候同步由 App 决定（规则写在 README）。Android 上 HTTPS 证书靠 JVM 校验：App 先调 `Tls.setUp(context)`（`src/android.rs`、`android/Tls.kt`），再加 `rustls-platform-verifier` 的 AAR。
- 测试用的 SSH 服务器在核心的 `testing` feature（`shellrs_ssh::testing`），只给别的 crate 当 dev-dependency。
- 续传记录（数据目录的 `upload-resume/`、`download-resume/`）的文件名有金样测试钉着，手机端和桌面用同一套。

### 主机核心（`crates/shellrs-hosts`）

- **核心不产出文案。** label 和错误都是类型（`ProtocolKind`、`HostDraftError`、`Failure`、`SecretError`、`JobError`、`LoginError` 等），桌面在 `host/describe.rs`、`sync/describe.rs` 用扩展 trait 翻译（`KindLabel::label()`、`ErrorMessage::message()`，调用处 `use … as _`）。要起名字的地方（复制主机的「副本」、新本地终端的默认名）由调用方把名字传进来。
- **`HostData` 不通知、不碰线程。** 写方法改内存、写库，失败、转发设置的变化和 `Changed` 放进 `take_events()`，钥匙串写入放进 `take_secret_jobs()`（`SecretJob` 跨线程跑，结果交回 `secret_done`）。外壳上同名带 `cx` 的写方法优先被找到，所以绕不过 `settle`；新加写方法要加进 `host/store.rs` 的 `settled!` 列表。经 `DerefMut` 只调读方法和 `*_unnotified`。
- **一轮同步经 `RoundHost`**：`run_round` 只经 `with_data`（短暂拿数据）和 `background`（阻塞的步骤）和外面打交道；桌面用 `WeakEntity<HostStore>` 加 `AsyncApp` 实现，每次用完数据都 `settle`，手机用 `Mutex<HostData>` 加 `spawn_blocking`。什么时候同步留在应用的 `SyncService`。`background` 收装箱的闭包（`Blocking<R>`）、打开的存储包成 `Remote`：不然 rustc 证不出这一轮的 future 是 `Send`，放不上多线程运行时。
- **核心不依赖应用。** `Host.sidebar_tool` 存 `ToolKind::key` 的字符串（不认识的原样留着）；品牌色和按地址取的颜色是 `u32`，应用用 `rgb()` 转；User-Agent 和设备信息由应用交给 `SyncServices::system`。
- 测试夹具：`HostDatabase::in_memory` 在 `testing` feature，应用只在 dev-dependency 里打开；`HostData::seed()` 留在普通构建里，因为 `tests/ui/` 链接的是正常编出来的库。

### 终端

- ZMODEM 先于 alacritty 拿到输出；传输期间键只认 Ctrl+C。
- **ZMODEM 上传比 zmodem2 多转义**（`zmodem.rs` 的 `Escaping`，issue #193）：NUL（busybox 的 telnetd 会丢）、LF（`rz` 前面还有一层 OpenSSH 客户端时，行首的 `~` 是它的转义，`~?` 被吞、`~.` 断开）；`rz -e` 时（它的 ZRINIT 带 ESCCTL，zmodem2 不读，这边自己读，同 lrzsz 的 `sz` 一旦要求就到会话结束）全部控制字符。zmodem2 自己原样写的不动：ZDLE、hex header 的行尾、取消序列。对方要回已发的部分时窗口减半（不当成链路快；没转义 LF 时实测窗口翻到 128 KB，一次发过去的数据里有更多转义，内层 ssh 被挂起，后面的数据全进了外层 shell）；连续 8 次要回同一位置就放弃：lrzsz 的 `rz` 20 次、zmodem2 的 10 次才放弃，抢在它前面，取消序列排在已发的数据后面。
- 按键照 xterm 编码（`terminal_view.rs` 的 `encode_named_key`），同 `xterm-256color` 的 terminfo：方向键、Home、End、编辑键和 F1–F12 带修饰键时发 `CSI 1;m X` 或 `CSI n;m ~`，Alt 算在 m 里、不另加 ESC（issue #145）；kitty 键盘协议下带修饰键的 F3 发 `CSI 13;m ~`（`CSI 1;m R` 会被当成光标位置的回答）。
- 查找条是终端 `div` 的兄弟，不是子元素，否则输入会发给 shell。
- **输入法候选框跟着光标**（issue #72）：终端有焦点、窗口在前台时，光标位置一变就调 `window.invalidate_character_coordinates()`（`terminal_view.rs` 的 `set_viewport`）。X11 上 GPUI 只在窗口获得焦点和预编辑变化时把位置报给输入法，fcitx5 经 XIM 把拼音画在自己的候选框里、不发预编辑，不主动报，候选框就停在窗口获得焦点时的位置。gpui-kit 的输入框自己会报，自己画的输入控件要照做。
- **鼠标上报照 xterm 是一个状态**（issue #150）：Alacritty 关 1000 / 1002 / 1003 只清各自那一位，旧 tmux（2.4–3.1）detach 时漏发 `?1003l`，shell 里一动鼠标就打出乱码。`mouse.rs` 的 `TrackingOff` 用同一个 vte 解析器在旁边读输出，在任何一个关闭序列后切开，交给 Alacritty `TRACKING_OFF` 三个一起关；放在输出里（不直接改 `Term`），同步更新时才跟着一起缓住。
- 程序的查询（光标位置、颜色等）在解析线程上按顺序回答，别交回 UI 线程。
- 同步更新（DEC 2026）超时要解析线程自己收尾，否则屏幕会冻住。
- 终端字体、颜色、背景图、高亮规则走全局量（终端模块不依赖 settings）。

## 测试约定

- **一个测试程序**：UI 测试都在 `tests/ui/`（`main.rs` 按功能分模块，共用的在 `support/`），不在 `tests/` 下另开文件（每个都要再链接一遍 GPUI）。
- **全部注入**：`Workspace::new_with_services` 注入假实现；测试不碰用户的服务器、钥匙串、设置文件、真实套接字和网络。`HostStore::seed()` 是夹具。
- 被查询的元素带稳定的 id，自定义 `div` 还要加 `.test_support()`。
- 不用右键菜单驱动测试，直接派发菜单会派发的动作；测试模块显式导入类型（`use gpui_kit::*` 会遮蔽 `#[test]`）。
- 动作和 `set_active` 是延迟执行的：先 `run_until_parked` 再 `render_frame`；工作线程的事件要推进时钟或 `cx.wait_for`。
- 对话框关闭要淡出约 0.25 秒，期间还挡着下面：要点它盖住的东西，先 `cx.wait_for` 到对话框不在了。`TestWindowExt::click` 会带上窗口记着的修饰键，`support` 里的 `click_at` 点完会松开。设置页下拉框的 `label()` 是「标题: 值」，取值用 `dropdown_value`。
- 看不见的换个法子查：密码查 `InMemorySecretStore`，按钮禁用看能否取得焦点。
- 单元测试起子进程一律经 `crate::testing`。

## 使用手册

`docs/manual/` 就是官网的使用手册（shellrs.com/docs）：`zh/` 中文，`en/` 英文，`ja/` 日文，一章一个文件。官网（shellrs-site 仓库）构建时读 `main` 上的这个文件夹，用 Starlight 生成页面、侧栏、「本页目录」和搜索。规则也写在 `docs/manual/README.md`（给人看的）。

- **改功能就改手册**：用户看得到的变化（新功能、设置项、快捷键、默认值、限制、报错）在同一个提交里改三种语言对应的章，三边说的要一样。`docs/manual.md`、`docs/manual.zh.md` 只是给旧链接的跳转说明，不往里写内容。
- **文件名就是网址**：`zh/hosts.md` 是 `/zh/docs/hosts`，`en/hosts.md` 是 `/docs/hosts`，`ja/hosts.md` 是 `/ja/docs/hosts`，`index.md` 是概览 `/docs`。不改文件名：旧地址会 404，官网文章链到的页没了，官网构建会失败。加一章就 `zh/`、`en/`、`ja/` 各加一个同名文件，三种语言的文件对不上，官网构建也会失败。
- **frontmatter** 三项：`title`（页面标题，也是侧栏里的名字）；`description`（一两句，用在搜索结果和链接预览里，中文、日文 90 字左右、英文 160 个字符以内，章的开头改了它也跟着改）；`sidebar.order`（侧栏顺序，按 10 递增，插到两章之间就取中间的数，三种语言一样）。
- **小节**：正文不写 `#`，从 `##` 开始，`##` 和 `###` 进页面右侧的「本页目录」。每章开头一两段引言，不加标题；后面按话题分 `##` 小节，一节通常是几段，或者一段加它的列表、表格；`###` 只用在长小节里明显的子部分。标题用短名词短语，不加标点和编号，英文句首大写（`Editing files` / `编辑文件` / `ファイルの編集`），三种语言的小节一一对应。新内容放进合适的小节，没有就加一节，三种语言一起加。
- **小节标题就是锚点**（`#editing-files`、`#编辑文件`、`#ファイルの編集`，同 GitHub 的规则），外面有人链：官网文章（shellrs-site 的 `src/content/articles/`，日文文章链日文的小节，构建时检查，链不到就失败）、`README.md` / `README.zh-CN.md` / `README.ja.md`（如 `#windows-portable`、`#windows-ポータブル版`）。改小节标题先搜一下谁在链，一起改。
- **链接和图片**：章与章之间写相对路径（`hosts.md#认证方式`），链到仓库里别的文件也写相对路径（`../../kubernetes.md`）。官网把它们换成本站的页或 GitHub 上的地址，GitHub 上也能直接点。不要写 `https://shellrs.com/docs/...` 指回手册自己。图片放 `docs/manual/images/`，用相对路径（`../images/xxx.png`）：官网构建时只取这个文件夹，放在别处（如 `docs/screenshots/`）构建会失败。只用普通 Markdown（GitHub 上也要能读），不用 Starlight 的 `:::note` 这类写法。
- **写法**：写用户看到什么、要怎么做，不讲实现。界面上的文字照界面原样引用，中文、日文用「」，英文用 “”；快捷键写成 `⌘B（其他平台 Ctrl+Shift+B）` / `⌘B (Ctrl+Shift+B on Windows and Linux)` / `⌘B（Windows と Linux では Ctrl+Shift+B）`。日文的写法同上面「多语言」一节。
- **上线和预览**：发版时发布流程调用官网的部署挂钩，官网重建后手册就上线，推送 shellrs-site 也会重建。推送之前想看效果，在 shellrs-site 里运行 `SHELLRS_DOCS_DIR=../shell-rs/docs npm run dev`。
