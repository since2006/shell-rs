# 更新日志

[English](CHANGELOG.md)

每个版本一节，标题写成 `## [版本号]`，可以在后面加日期。每一节同时写中文（这里）和英文（[CHANGELOG.md](CHANGELOG.md)），在同一次提交里。发布流程（`.github/workflows/release.yml`）把英文版里与 tag 同版本的那一节原样作为 GitHub Release 的说明；官网的更新日志英文和日文页显示英文版，中文页显示这一份（ShellRS 的更新对话框用「查看更新内容」打开官网的更新日志）。用 Markdown 书写，面向使用者。

## [0.1.26]

### 新增

- SSH 主机的「高级设置」新增「启用 X11 转发」：在终端里运行的图形程序（如 `xclock`、`virt-manager`）把窗口显示在本机，状态栏显示正在转发的程序个数。macOS 上要装 XQuartz，Windows 上要装 VcXsrv 或 Xming，Linux 桌面自带。同 `ssh -Y`，服务器上的程序可以完全使用本机的 X 服务器，只对信任的服务器开启。默认关闭。([#110](https://github.com/since2006/shell-rs/issues/110)、[#235](https://github.com/since2006/shell-rs/pull/235))
- 「设置 › 外观 › 标题栏功能」可以隐藏标题栏上用不到的按钮。([#228](https://github.com/since2006/shell-rs/issues/228))
- SFTP 新增「下载并删除…」和「上传并删除…」，传输完成后删除源文件：从按钮的下拉菜单或右键菜单里选，或在确认框里勾选。服务器上的文件会永久删除，本机的文件移到废纸篓（回收站）；跳过、失败和传输期间有变动的文件会保留。([#238](https://github.com/since2006/shell-rs/pull/238))
- SFTP 的文件名按主机的「编码格式」读写：旧系统的文件名是 GBK、Big5、Shift_JIS 或 EUC-JP 编码时，在主机的「高级设置」里选择对应的编码，再重新打开 SFTP，就能照常打开、传输、重命名和删除，以前只能查看。([#117](https://github.com/since2006/shell-rs/issues/117))

### 改进

- 内置编辑器的底色、文字和语法高亮跟随终端的主题。([#231](https://github.com/since2006/shell-rs/issues/231))
- 右侧栏的 tmux 跟随终端当前的用户：在终端里用 `sudo -i` 或 `su` 切换用户后，点刷新按钮就列出那个用户的会话，不再只有登录用户的。需要以 root 登录或可以使用免密码 sudo，否则会说明无权查看。

### 修复

- 右侧栏的 Docker 停止或重启较慢的容器时不再误报失败：等待时间从 10 秒加长到 30 秒，每个容器再加 10 秒；到时还没完成，会说明操作可能仍在进行。
- 在 Alpine 等使用 BusyBox 的主机上，右侧栏的 tmux 现在能认出终端所在的会话。

## [0.1.26-beta.1]

### 新增

- SSH 主机的「高级设置」新增「启用 X11 转发」：在终端里运行的图形程序（如 `xclock`、`virt-manager`）把窗口显示在本机，状态栏显示正在转发的程序个数。macOS 上要装 XQuartz，Windows 上要装 VcXsrv 或 Xming，Linux 桌面自带。同 `ssh -Y`，服务器上的程序可以完全使用本机的 X 服务器，只对信任的服务器开启。默认关闭。([#110](https://github.com/since2006/shell-rs/issues/110)、[#235](https://github.com/since2006/shell-rs/pull/235))
- 「设置 › 外观 › 标题栏功能」可以隐藏标题栏上用不到的按钮。([#228](https://github.com/since2006/shell-rs/issues/228))

### 改进

- 内置编辑器的底色、文字和语法高亮跟随终端的主题。([#231](https://github.com/since2006/shell-rs/issues/231))
- 右侧栏的 tmux 跟随终端当前的用户：在终端里用 `sudo -i` 或 `su` 切换用户后，点刷新按钮就列出那个用户的会话，不再只有登录用户的。需要以 root 登录或可以使用免密码 sudo，否则会说明无权查看。

### 修复

- 右侧栏的 Docker 停止或重启较慢的容器时不再误报失败：等待时间从 10 秒加长到 30 秒，每个容器再加 10 秒；到时还没完成，会说明操作可能仍在进行。
- 在 Alpine 等使用 BusyBox 的主机上，右侧栏的 tmux 现在能认出终端所在的会话。

## [0.1.25]

### 新增

- 主机的「高级设置」新增「空闲保活」，给按输入判断空闲的堡垒机（如 JumpServer）和设置了 `TMOUT` 的服务器用：终端 1、5、10、20 或 30 分钟没有输入时自动发送一次，之后每隔同样时间再发，直到重新输入。发送内容可选回车、空字符（NUL）、`uptime` 或自定义命令，只在空的提示符后发送，不会执行输入到一半的命令，也不会替你回答提问。bash 的 `TMOUT` 只认回车和命令。SSH、Telnet、串口主机都有，默认关闭。([#128](https://github.com/since2006/shell-rs/issues/128))
- 标题栏「新建本地终端」右边多了一个箭头，列出本机装着的 shell，选哪个就用哪个开一个，不用去改设置：Windows 上有 PowerShell、命令提示符、Git Bash 和每个 WSL 系统。图标本身和 ⌘T（其他平台 Ctrl+Shift+T）照旧用设置里的 shell，设置的 shell 下拉里也多了 Git Bash 和 WSL。([#82](https://github.com/since2006/shell-rs/issues/82)、[#203](https://github.com/since2006/shell-rs/issues/203)、[#232](https://github.com/since2006/shell-rs/issues/232))
- 状态页可以切换三种视图：「紧凑」是原来的样子；「分组」每个一级分组单独一节；「表格」每台主机一行，适合主机多的时候查看和比较，点列标题排序。([#229](https://github.com/since2006/shell-rs/issues/229))
- 终端里按住 Shift 单击，选区延伸到点击处：先选中开头几个字，滚动或翻页到结尾，再 Shift+单击，中间的内容全部选中，方便复制大段日志。([#233](https://github.com/since2006/shell-rs/issues/233))
- 本地终端的标签也能重命名：在标签的右键菜单里选「重命名标签…」。([#230](https://github.com/since2006/shell-rs/pull/230))
- macOS 上可以在终端里「查询」文字：用三指轻点或用力点按一个词，在旁边显示词典等结果。([#230](https://github.com/since2006/shell-rs/pull/230))

### 改进

- 文件列表的彩色图标更简洁，文件夹和文件一眼就能分清：所有文件夹都是同一个黄色图标，文件只按类型分（脚本和程序、代码、配置、Docker 文件、压缩包、图片等），不再给每种语言和工具各画一个。([#227](https://github.com/since2006/shell-rs/issues/227))
- 新建和编辑主机时的说明文字更短，细节在使用手册里。
- 「重命名标签」对话框打开时选中现有的标题，直接输入就能替换。([#230](https://github.com/since2006/shell-rs/pull/230))

## [0.1.24]

### 新增

- 新的「状态」标签页把选中的多台 Linux 主机并排显示，每台一张卡片：CPU、内存、磁盘的圆环，网络和负载，有的主机上还有 GPU / NPU（`nvidia-smi`、`npu-smi`）和 Docker 容器；占用达到 90%、GPU 出问题时标红。从标题栏主机、端口转发、凭据三个图标右边的「系统状态」按钮打开，或在主机上右键选「在状态页显示」；卡片上方的分组标签一次看一个分组。点卡片看这台主机的详情（各核、内存、网络、磁盘、进程、GPU、容器和失败的服务），按 ← → 换上一台、下一台。每台主机用状态页自己的连接读，只在状态页显示时读。([#220](https://github.com/since2006/shell-rs/issues/220))
- 用 XMODEM、YMODEM 发送和接收文件，给 U-Boot（`loadx`、`loady`）这类没有 ZMODEM 的设备：先在对方运行接收或发送的命令，再在终端右键的「传输文件」里选。外部 CLI 的 `exec --terminal` 现在也能用于串口主机。([#108](https://github.com/since2006/shell-rs/issues/108))
- 文件列表的新命令：「复制名称」；SFTP 标签里的「在新终端中打开」（同 WinSCP 的「在 PuTTY 中打开」），在那个文件夹打开终端；右侧栏「文件」里的「在终端中打开」和「插入路径」，把文件夹或路径交给旁边的终端。([#198](https://github.com/since2006/shell-rs/issues/198))
- 远程一侧加「新建 › 符号链接…」「转到链接目标」和「移动到…」；「属性」里能改所有者和组，也能连里面的文件和子文件夹一起改。([#198](https://github.com/since2006/shell-rs/issues/198))
- 右侧栏「文件」里的远程文件也能用默认程序或外部编辑器打开，同 SFTP 标签，每次保存自动上传。「设置 › SFTP › 打开文件 › 临时文件夹」选副本放在哪里。([#218](https://github.com/since2006/shell-rs/issues/218))

### 改进

- Linux 上窗口改由 ShellRS 自己画边框：标题栏跟随主题，窗口有圆角和阴影，拖动边缘就能调整大小。以前 KDE、麒麟等桌面会在 ShellRS 的标题栏上面再加一条系统标题栏。窗口在你的桌面上显示或拖动不正常时，打开「外观 › 常规 › 使用系统标题栏」。([#196](https://github.com/since2006/shell-rs/issues/196))
- 传输队列里同时在传的每个文件各有一条进度条（默认一批最多同时传 3 个），SFTP 标签和右侧栏「文件」都是。「文件」的窄队列重新排版：传什么和状态、目标位置、总进度（速度和剩余时间）各占一行，不再挤在一起。拖动调整过的队列高度会记住（SFTP 标签和「文件」各一份），窗口缩放时也不变。([#209](https://github.com/since2006/shell-rs/issues/209))
- 浅色界面可以配深色终端，反过来也行：「设置 › 外观 › 主题」的两栏各自都能从全部主题里选，先列自己这边的，另一边的在下面。这样选的主题只用于终端，开着「界面跟随主题」时也是。([#223](https://github.com/since2006/shell-rs/issues/223))
- 标签栏最左边的「命令广播」按钮变大了，更容易找到。
- 设置里「退出前确认」和「关闭标签前确认」的说明各写明了另一项在哪里设置。

### 修复

- 服务器结束 shell（`TMOUT` 空闲自动登出、`exit`）时，右侧栏「文件」里正在进行的传输不再中断：连接保留到传输完成再断开，队列里会写明。([#209](https://github.com/since2006/shell-rs/issues/209))
- Linux X11 上用 fcitx 4（银河麒麟 V10、统信 UOS 等系统的输入法框架）输入中文时，ShellRS 不再崩溃。([#207](https://github.com/since2006/shell-rs/issues/207))
- 右侧栏「系统监控」不再把挂载在 `/etc` 下的文件（如容器里的 `/etc/hosts`）当成磁盘。

## [0.1.24-beta.2]

### 新增

- 新的「状态」标签页把选中的多台 Linux 主机并排显示，每台一张卡片：CPU、内存、磁盘的圆环，网络和负载，有的主机上还有 GPU / NPU（`nvidia-smi`、`npu-smi`）和 Docker 容器；占用达到 90%、GPU 出问题时标红。从标题栏主机、端口转发、凭据三个图标右边的「系统状态」按钮打开，或在主机上右键选「在状态页显示」；卡片上方的分组标签一次看一个分组。点卡片看这台主机的详情（各核、内存、网络、磁盘、进程、GPU、容器和失败的服务），按 ← → 换上一台、下一台。每台主机用状态页自己的连接读，只在状态页显示时读。([#220](https://github.com/since2006/shell-rs/issues/220))
- 用 XMODEM、YMODEM 发送和接收文件，给 U-Boot（`loadx`、`loady`）这类没有 ZMODEM 的设备：先在对方运行接收或发送的命令，再在终端右键的「传输文件」里选。外部 CLI 的 `exec --terminal` 现在也能用于串口主机。([#108](https://github.com/since2006/shell-rs/issues/108))
- 文件列表的新命令：「复制名称」；SFTP 标签里的「在新终端中打开」（同 WinSCP 的「在 PuTTY 中打开」），在那个文件夹打开终端；右侧栏「文件」里的「在终端中打开」和「插入路径」，把文件夹或路径交给旁边的终端。([#198](https://github.com/since2006/shell-rs/issues/198))
- 远程一侧加「新建 › 符号链接…」「转到链接目标」和「移动到…」；「属性」里能改所有者和组，也能连里面的文件和子文件夹一起改。([#198](https://github.com/since2006/shell-rs/issues/198))
- 右侧栏「文件」里的远程文件也能用默认程序或外部编辑器打开，同 SFTP 标签，每次保存自动上传。「设置 › SFTP › 打开文件 › 临时文件夹」选副本放在哪里。([#218](https://github.com/since2006/shell-rs/issues/218))

### 改进

- 标签栏最左边的「命令广播」按钮变大了，更容易找到。
- 设置里「退出前确认」和「关闭标签前确认」的说明各写明了另一项在哪里设置。

### 修复

- 右侧栏「系统监控」不再把挂载在 `/etc` 下的文件（如容器里的 `/etc/hosts`）当成磁盘。

## [0.1.24-beta.1]

### 改进

- Linux 上窗口改由 ShellRS 自己画边框：标题栏跟随主题，窗口有圆角和阴影，拖动边缘就能调整大小。以前 KDE、麒麟等桌面会在 ShellRS 的标题栏上面再加一条系统标题栏。窗口在你的桌面上显示或拖动不正常时，打开「外观 › 常规 › 使用系统标题栏」。([#196](https://github.com/since2006/shell-rs/issues/196))
- 传输队列里同时在传的每个文件各有一条进度条（默认一批最多同时传 3 个），SFTP 标签和右侧栏「文件」都是。「文件」的窄队列重新排版：传什么和状态、目标位置、总进度（速度和剩余时间）各占一行，不再挤在一起。拖动调整过的队列高度会记住（SFTP 标签和「文件」各一份），窗口缩放时也不变。([#209](https://github.com/since2006/shell-rs/issues/209))

### 修复

- 服务器结束 shell（`TMOUT` 空闲自动登出、`exit`）时，右侧栏「文件」里正在进行的传输不再中断：连接保留到传输完成再断开，队列里会写明。([#209](https://github.com/since2006/shell-rs/issues/209))
- Linux X11 上用 fcitx 4（银河麒麟 V10、统信 UOS 等系统的输入法框架）输入中文时，ShellRS 不再崩溃。([#207](https://github.com/since2006/shell-rs/issues/207))

## [0.1.23]

### 新增

- 主机列表可以选中多台主机：⌘（其他平台 Ctrl）点击加减一台，Shift 点击连选。右键其中任意一台，可以一起连接（每台一个标签，超过 10 台先确认）、复制地址或 ID（每行一个），或删除（只确认一次）；按 Enter 连接全部选中的。([#201](https://github.com/since2006/shell-rs/issues/201))
- 服务器登录前发来的横幅消息（SSH 的 banner，如堡垒机的使用须知，或 Tailscale SSH 要求额外认证时给的登录链接）同 OpenSSH 显示在终端里、shell 的输出之前；SFTP 标签连接时显示在「正在连接 SFTP…」下面。里面的链接可以点击打开。([#212](https://github.com/since2006/shell-rs/issues/212))
- SSH 终端标签和 SFTP 标签的菜单新增「连接日志」，类似 `ssh -v`，列出这个标签每次连接的过程：经过的代理或跳板、连到的地址、服务器版本、算法、主机密钥、试过的每种认证方式和服务器的答复，以及连接失败的原因。「复制」后可以直接贴到 issue 里；不记录密码等秘密。([#212](https://github.com/since2006/shell-rs/issues/212))
- 主机的「高级设置」新增「编码格式」，可选 UTF-8（默认）、GBK、Big5、Shift_JIS、EUC-JP：系统不是 UTF-8 的老服务器和设备，终端里的中文等文字不再显示成乱码，输入的中文也能正确发过去。SSH、Telnet、串口主机都有。([#117](https://github.com/since2006/shell-rs/issues/117))
- 「设置 › 应用 › 网络 › 代理」，用于 ShellRS 自己的网络请求（检查和下载更新、WebDAV 和 S3 同步、AI 助手、使用统计）：跟随系统（默认，同以前）、不使用代理，或手动设置 HTTP、SOCKS5 代理，可带用户名和密码（密码只存系统钥匙串）。不影响主机连接，本机和局域网地址直接连接。([#204](https://github.com/since2006/shell-rs/issues/204))
- 「设置 › 终端 › 终端交互」新增「关闭标签前确认」，默认开：关闭终端和 SFTP 标签前先问，误点标签上的 × 不会再直接断开会话。一次关闭多个标签只问一次；断开的终端里按 Space 照旧直接关闭。([#205](https://github.com/since2006/shell-rs/issues/205))
- 标签放不下时，标签栏右侧出现 ⌄ 按钮，列出没有完整显示的标签，点一个就切换过去。([#210](https://github.com/since2006/shell-rs/issues/210))
- 「设置 › SFTP › 本地目录 › 默认打开目录」设置新开的 SFTP 标签本地一侧从哪里开始；下载时的确认框记住上次在里面选的目录。([#199](https://github.com/since2006/shell-rs/issues/199))
- 从 electerm 导入主机：读它「设置同步」里「导出」的文件，同其他导入，分组一起带过来，不读密码。([#215](https://github.com/since2006/shell-rs/pull/215))
- 「设置 › 终端 › 侧栏功能」里的图标可以拖动排序，远程终端旁的右侧栏按排好的顺序显示。([#208](https://github.com/since2006/shell-rs/pull/208))
- 在终端里粘贴或复制后，状态栏短暂显示「已粘贴 12 个字符」或「已复制 12 个字符」：往不回显的密码提示（如 `sudo`）里粘贴时，能看到粘上了。([#214](https://github.com/since2006/shell-rs/pull/214))

### 改进

- 远程终端和 SFTP 标签的菜单在「复制 IP」后面新增「复制 ID」。
- 标签栏不再放「SFTP」「重新连接」「重新启动」按钮，给标签留出地方；它们在标签的右键菜单、终端的右键菜单和标签栏的「…」菜单里。([#210](https://github.com/since2006/shell-rs/issues/210))
- 新建、编辑主机的对话框宽一些，用户名和密码（或凭据）并排显示。

### 修复

- SFTP 目录里有名字不是 UTF-8 编码的项目（如老堡垒机上用 GBK 起的中文名）时，整个目录打不开。现在其余项目照常列出，这些项目也显示出来，但暂时只能查看。([#117](https://github.com/since2006/shell-rs/issues/117))

## [0.1.23-beta.1]

### 新增

- 主机的「高级设置」新增「编码格式」，可选 UTF-8（默认）、GBK、Big5、Shift_JIS、EUC-JP：系统不是 UTF-8 的老服务器和设备，终端里的中文等文字不再显示成乱码，输入的中文也能正确发过去。SSH、Telnet、串口主机都有。([#117](https://github.com/since2006/shell-rs/issues/117))

### 改进

- 新建、编辑主机的对话框宽一些，用户名和密码（或凭据）并排显示。

### 修复

- SFTP 目录里有名字不是 UTF-8 编码的项目（如老堡垒机上用 GBK 起的中文名）时，整个目录打不开。现在其余项目照常列出，这些项目也显示出来，但暂时只能查看。([#117](https://github.com/since2006/shell-rs/issues/117))

## [0.1.22]

### 新增

- 界面支持日语：「外观 › 常规 › 界面语言」新增「日本語」，跟随系统时日语系统直接用日语。使用手册也有了日文版（[shellrs.com/ja/docs](https://shellrs.com/ja/docs)），AI 助手在日语界面里用日语回答，Windows 安装程序也会说日语。
- 从 Tabby、Xshell、MobaXterm、SecureCRT 导入主机：在主机列表的「…」菜单（或空白处右键）里选，同从 `~/.ssh` 导入一样先预览、只追加。读 SSH 和 Telnet 会话，分组照它们原来的文件夹或分组带过来；密码不读，要在 ShellRS 里重新填。([#117](https://github.com/since2006/shell-rs/issues/117))
- 导出为 SSH 配置：主机列表的「…」菜单、空白处和分组的右键菜单里「导出为 SSH 配置…」，把 SSH 主机写成 OpenSSH 的配置文件，给 `ssh`、VS Code 的 Remote-SSH 等使用。用户名、私钥、代理命令和跳板都写进去，分组写成注释，再导入 ShellRS 时还原；密码不导出。([#197](https://github.com/since2006/shell-rs/issues/197))
- Linux ARM64（aarch64）版：`ShellRS-<版本>-linux-aarch64.AppImage`，和 x64 版一样会自动更新。([#195](https://github.com/since2006/shell-rs/issues/195))
- Linux 便携版，x64、ARM64 各一个 tar.gz，给运行不了 AppImage 的系统用（不需要 FUSE）：解压后运行 `ShellRS/shellrs`。和 Windows 便携版一样，数据都在程序旁边的 `data` 文件夹里，同样会自动更新。([#195](https://github.com/since2006/shell-rs/issues/195))
- SFTP 列表里文件右键新增「用默认程序打开」（系统为这类文件设的程序）和「用外部编辑器编辑」（「设置 › SFTP › 打开文件 › 外部编辑器」里设的程序）。远程文件先复制到本机再打开，每次保存自动传回服务器；这期间服务器上的文件被改过时，先问你再覆盖。双击内置编辑器打不开的文件（不是文本）时用默认程序打开。([#168](https://github.com/since2006/shell-rs/issues/168)、[#187](https://github.com/since2006/shell-rs/issues/187))
- 终端里按住 Alt（Mac 上 Option）拖动是矩形选区，同 PuTTY、Windows Terminal：每行只取同样的几列，用来复制表格里的一列（如 `docker ps` 的容器 ID）、左右分栏里的一栏。程序用着鼠标时（tmux、vim 等）按 Shift+Alt 拖动。([#186](https://github.com/since2006/shell-rs/issues/186))
- 主机的「高级设置」新增「行延迟」「字符延迟」（毫秒），同 Xshell、SecureCRT，给粘贴时丢字的设备用（如串口连接的交换机）：粘贴、从撰写窗格发送、命令片段和历史命令逐行逐字发出。都是 0（默认）时同以前一样一次发出；发送途中按任意键（如 Ctrl+C）停止发送剩下的。SSH、Telnet、串口主机都有。([#55](https://github.com/since2006/shell-rs/pull/55))
- Telnet 主机也有「登录后执行的命令」：在「高级设置」里同 SecureCRT、Xshell 写成「等待 / 发送」规则，输出里出现等待的文字就发送这一行，用来登录后自动 `enable`（华为、H3C 是 `super`）、关掉分页等。勾选「密码」的内容只存进系统钥匙串，可以用来回答 enable 的特权密码。([#188](https://github.com/since2006/shell-rs/issues/188)、[#102](https://github.com/since2006/shell-rs/issues/102))
- SSH 主机的「高级设置」新增「网络设备 / 受限 Shell」：给交换机、路由器、防火墙等用，连接只打开终端，不探测系统，右侧栏不在设备上执行命令，适合一多开通道就卡住或断开的设备。([#102](https://github.com/since2006/shell-rs/issues/102))
- 主机的「高级设置」新增「退格键发送」：DEL（默认）或 Ctrl+H，给按退格键删不了字的交换机用。SSH、Telnet、串口主机都有。([#102](https://github.com/since2006/shell-rs/issues/102))
- 主机「高级设置」新增「允许旧算法」，给只支持 aes128-cbc 这类旧加密算法、或 SHA-1 密钥交换的老服务器和堡垒机用。连到这样的服务器时会提示，点「允许旧算法并重新连接」就能连上；堡垒机拉起的外部连接按地址记住，下次直接连上。能用新算法的服务器照样用新算法。([#4](https://github.com/since2006/shell-rs/issues/4))
- 支持绿盟 OSMS 等堡垒机用 Xshell 会话文件拉起 ShellRS（`ShellRS -newtab 标签名 C:\…\会话.xsh`），以及以 WinSCP 的方式拉起（地址不带 `sftp://`，密码放在 `/rawsettings PasswordPlain=…` 里），分别打开终端和 SFTP 标签连过去。([#3](https://github.com/since2006/shell-rs/issues/3))
- 从访达（资源管理器）把文件拖到本地终端上，就把文件的完整路径输入到光标处，同系统自带的终端：空格和特殊字符自动转义，多个文件用空格隔开，不会回车。在 Claude Code 里拖进图片就附上图片。拖到远程终端上照旧用 ZMODEM 上传。([#181](https://github.com/since2006/shell-rs/issues/181))
- 跳板主机可以经它自己的代理连接：第 1 台跳板主机设了 HTTP / SOCKS5 代理或代理命令时，ShellRS 经它连到这台跳板主机，同单独连接它时一样。([#175](https://github.com/since2006/shell-rs/issues/175)、[#178](https://github.com/since2006/shell-rs/pull/178))
- 「外观 › 常规」新增「紧凑模式」：标题栏和状态栏更矮、右侧工具栏更窄、按钮和图标换成小号，终端多出一些空间；默认关闭。([#182](https://github.com/since2006/shell-rs/pull/182))
- 「设置 › 终端 › 终端交互」新增「中键行为」：在终端里按鼠标中键（滚轮按下）时无动作（默认）、粘贴剪贴板或显示菜单，选项同「右键行为」。([#180](https://github.com/since2006/shell-rs/pull/180))

### 改进

- 右侧栏「历史命令」支持 zsh（包括 oh-my-zsh）和 fish，以前只读 bash 的。默认读登录 shell 的历史文件；主机上有不止一个历史文件时，点列表上方的文件名可以换一个读，这台主机会记住（开着云同步时其他设备也一样）。([#194](https://github.com/since2006/shell-rs/issues/194))
- 主机没存密码时，连接时输入的密码（或私钥口令）由这个标签记住，直到关掉标签：重新连接、复制会话、从它打开 SFTP 都不再问。只记在内存里，不存进钥匙串。([#156](https://github.com/since2006/shell-rs/issues/156))
- 云同步连不上时说清楚原因：服务器的证书不被信任（如群晖等 NAS 默认的自签证书）、名字和地址对不上或已过期时单独说明，并告诉你怎么办；WebDAV 服务器拒绝时写明是哪个请求、哪个路径和服务器给的说明，以前只有一个 HTTP 状态码。([#120](https://github.com/since2006/shell-rs/issues/120))
- 密码登录时，服务器同时支持键盘交互认证和密码认证的，先用键盘交互，同 OpenSSH、PuTTY。绿盟 OSMS 等只在键盘交互里认密码的堡垒机，以前输入正确的密码也登录不上，现在能直接登录。([#4](https://github.com/since2006/shell-rs/issues/4))
- 只支持 hmac-sha1 消息校验算法的老服务器现在默认就能连上，同 OpenSSH。
- 程序要了鼠标时（herdr、开了鼠标的 tmux、vim 等），右键交给程序：在 herdr 的标签上右键，弹出的是 herdr 自己的菜单，同 xterm、Ghostty、Windows Terminal。要 ShellRS 的菜单，按住 Shift 再右键。中键也是这样。([#89](https://github.com/since2006/shell-rs/issues/89))
- AI 助手的对话都能选中复制：自己发的消息、展开后的命令和输出也能拖动选中，⌘C / Ctrl+C 复制；对话区有右键菜单「复制」，点在消息上还有「复制消息」，点在命令上有「复制命令」。([#177](https://github.com/since2006/shell-rs/issues/177))
- 剪贴板里只有图片时（截图、「复制图片」），在终端里粘贴（⌘V，其他平台 Ctrl+Shift+V）会替你按一下 Ctrl+V，Claude Code、Codex 这类工具随即从剪贴板读入图片；以前什么也不会发生。([#181](https://github.com/since2006/shell-rs/issues/181))
- AI 助手从系统钥匙串读不出 API Key 时（钥匙串被锁、解锁框被取消等），在对话里说明原因；以前照样发出请求，显示成「API Key 被拒绝」。([#190](https://github.com/since2006/shell-rs/issues/190))
- Windows 上标题栏和右侧工具栏的按钮和图标改为和 macOS 一样大（32 像素按钮配 16 像素图标），不再随界面字号变化；觉得偏大可以打开「紧凑模式」。右侧工具栏也窄了一点。([#182](https://github.com/since2006/shell-rs/pull/182))
- SSH 库 russh 升到 0.65.4，对恶意服务器更严格：主机密钥和签名必须是协商好的类型（同 OpenSSH），服务器也不能再没完没了地发扩展信息。
- 界面组件库升级到 gpui-kit 0.12：设置里的一组单选项用键盘时，按 Tab 进入整组、方向键切换选项，同系统的单选按钮；AI 助手的回答里，中文之间的换行不再多出一个空格。

### 修复

- Windows 上在本地终端（Git Bash、PowerShell）里运行 Pi 这类全屏程序，鼠标滚轮滚不动，变成了上下键。安装版和便携版现在随附微软的 ConPTY（Windows Terminal 用的控制台主机），本地终端不再用系统自带的旧版。([#189](https://github.com/since2006/shell-rs/issues/189))
- 在服务器上又 ssh 到别处再用 `rz` 上传时，文件里换行后面的 `~` 被中间那层 ssh 当成转义吞掉，上传卡在某个百分比不动。现在不用加 `ssh -e none` 也能传；`rz -e` 也能用了，中间经过 telnet 时可以用它。同一段数据重发多次仍然出错时，ShellRS 取消这次传输并说明原因，不再一直卡着。([#193](https://github.com/since2006/shell-rs/issues/193))
- Linux 上登录时钥匙串没有解锁的（如自动登录），在 Fedora 45 等以 oo7 为系统钥匙串的发行版上，每次重启后保存的 AI 助手 API Key、主机密码等都像是丢了。现在读不到时会请系统解锁钥匙串，登录后第一次用到时弹出一次解锁框。([#190](https://github.com/since2006/shell-rs/issues/190))
- 连不上华为 VRP 等使用 ecdsa-sha2-nistp521 主机密钥的设备，输入密码前就报「SshKey: mpint encoding invalid」。([#183](https://github.com/since2006/shell-rs/issues/183))
- 有的设备（如 VTY 线路占满的 H3C 交换机）不回应探测系统用的第二个通道，SSH 终端连上后只有光标闪、什么也不显示；现在终端照常显示，探测不到系统就算了。([#102](https://github.com/since2006/shell-rs/issues/102))
- 连接时停在输入密码或确认主机密钥超过 30 秒，ShellRS 会一直占满一个 CPU 核，直到登录完成或取消。
- Linux 的 X11 桌面上有时完全用不了输入法：ShellRS 的窗口在和 fcitx5 等输入法连接好之前就拿到了焦点，之后这次运行里切换输入法都没用。输入中文时，输入法的候选框也常常不在光标旁边。([#72](https://github.com/since2006/shell-rs/issues/72))
- Linux 上窗口自己画标题栏的桌面（如 GNOME）点标题栏的关闭按钮时，窗口大小和位置记不住，「退出前确认」也不问。([#172](https://github.com/since2006/shell-rs/issues/172))

## [0.1.22-beta.8]

### 新增

- Linux ARM64（aarch64）版：`ShellRS-<版本>-linux-aarch64.AppImage`，和 x64 版一样会自动更新。([#195](https://github.com/since2006/shell-rs/issues/195))
- Linux 便携版，x64、ARM64 各一个 tar.gz，给运行不了 AppImage 的系统用（不需要 FUSE）：解压后运行 `ShellRS/shellrs`。和 Windows 便携版一样，数据都在程序旁边的 `data` 文件夹里，同样会自动更新。([#195](https://github.com/since2006/shell-rs/issues/195))
- SFTP 列表里文件右键新增「用默认程序打开」（系统为这类文件设的程序）和「用外部编辑器编辑」（「设置 › SFTP › 打开文件 › 外部编辑器」里设的程序）。远程文件先复制到本机再打开，每次保存自动传回服务器；这期间服务器上的文件被改过时，先问你再覆盖。双击内置编辑器打不开的文件（不是文本）时用默认程序打开。([#168](https://github.com/since2006/shell-rs/issues/168)、[#187](https://github.com/since2006/shell-rs/issues/187))

### 改进

- 右侧栏「历史命令」支持 zsh（包括 oh-my-zsh）和 fish，以前只读 bash 的。默认读登录 shell 的历史文件；主机上有不止一个历史文件时，点列表上方的文件名可以换一个读，这台主机会记住（开着云同步时其他设备也一样）。([#194](https://github.com/since2006/shell-rs/issues/194))
- 主机没存密码时，连接时输入的密码（或私钥口令）由这个标签记住，直到关掉标签：重新连接、复制会话、从它打开 SFTP 都不再问。只记在内存里，不存进钥匙串。([#156](https://github.com/since2006/shell-rs/issues/156))

## [0.1.22-beta.7]

### 新增

- 主机的「高级设置」新增「行延迟」「字符延迟」（毫秒），同 Xshell、SecureCRT，给粘贴时丢字的设备用（如串口连接的交换机）：粘贴、从撰写窗格发送、命令片段和历史命令逐行逐字发出，每行回车后等「行延迟」再发下一行，同一行的字符之间等「字符延迟」。都是 0（默认）时同以前一样一次发出；发送途中按任意键（如 Ctrl+C）停止发送剩下的。SSH、Telnet、串口主机都有。([#55](https://github.com/since2006/shell-rs/pull/55))

### 修复

- Windows 上在本地终端（Git Bash、PowerShell）里运行 Pi 这类全屏程序，鼠标滚轮滚不动，变成了上下键。安装版和便携版现在随附微软的 ConPTY（Windows Terminal 用的控制台主机），本地终端不再用系统自带的旧版。([#189](https://github.com/since2006/shell-rs/issues/189))
- 在服务器上又 ssh 到别处再用 `rz` 上传时，文件里换行后面的 `~` 被中间那层 ssh 当成转义吞掉，上传卡在某个百分比不动，取消后还可能有数据落进 shell 里。现在不用加 `ssh -e none` 也能传。`rz -e`（要求转义全部控制字符）以前几乎传不上文件，现在可以了，中间经过 telnet 时可以用它。同一段数据重发多次仍然出错时，ShellRS 取消这次传输并说明原因，不再一直卡着。([#193](https://github.com/since2006/shell-rs/issues/193))

## [0.1.22-beta.6]

### 改进

- 右侧工具栏窄了一点：按钮两侧的空白从 4 像素减到 2 像素，同紧凑模式，按钮大小不变。
- AI 助手从系统钥匙串读不出 API Key 时（钥匙串被锁、解锁框被取消等），在对话里说明原因；以前照样发出请求，显示成「API Key 被拒绝」。([#190](https://github.com/since2006/shell-rs/issues/190))

### 修复

- Linux 上登录时钥匙串没有解锁的（如自动登录），在 Fedora 45 等以 oo7 为系统钥匙串的发行版上，每次重启后保存的 AI 助手 API Key、主机密码等都像是丢了，要重新输入。现在读不到时会请系统解锁钥匙串，登录后第一次用到时弹出一次解锁框。([#190](https://github.com/since2006/shell-rs/issues/190))

## [0.1.22-beta.5]

### 新增

- 「设置 › 终端 › 终端交互」新增「中键行为」：在终端里按鼠标中键（滚轮按下）时无动作（默认）、粘贴剪贴板或显示菜单，选项同「右键行为」。([#180](https://github.com/since2006/shell-rs/pull/180))
- Telnet 主机也有「登录后执行的命令」：在「高级设置」里同 SecureCRT、Xshell 写成「等待 / 发送」规则，输出里出现等待的文字就发送这一行，用来登录后自动 `enable`（华为、H3C 是 `super`）、关掉分页等。勾选「密码」的内容只存进系统钥匙串，可以用来回答 enable 的特权密码。([#188](https://github.com/since2006/shell-rs/issues/188), [#102](https://github.com/since2006/shell-rs/issues/102))
- 「外观 › 常规」新增「紧凑模式」：标题栏和状态栏更矮、右侧工具栏更窄、按钮和图标换成小号，终端多出一些空间；默认关闭。([#182](https://github.com/since2006/shell-rs/pull/182))
- 主机的「高级设置」新增「退格键发送」：DEL（默认）或 Ctrl+H，给按退格键删不了字的交换机用。SSH、Telnet、串口主机都有。([#102](https://github.com/since2006/shell-rs/issues/102))
- SSH 主机的「高级设置」新增「网络设备 / 受限 Shell」：给交换机、路由器、防火墙等用，连接只打开终端，不探测系统，右侧栏不在设备上执行命令，适合一多开通道就卡住或断开的设备。([#102](https://github.com/since2006/shell-rs/issues/102))

### 改进

- Windows 上标题栏和右侧工具栏的按钮和图标改为和 macOS 一样大（32 像素按钮配 16 像素图标），不再随界面字号变化；觉得偏大可以打开「紧凑模式」。([#182](https://github.com/since2006/shell-rs/pull/182))
- 程序要了鼠标时（herdr、开了鼠标的 tmux、vim 等），右键交给程序：在 herdr 的标签上右键，弹出的是 herdr 自己的菜单，同 xterm、Ghostty、Windows Terminal；以前总是弹 ShellRS 的菜单。要 ShellRS 的菜单，按住 Shift 再右键。中键也是这样。([#89](https://github.com/since2006/shell-rs/issues/89))
- SSH 库 russh 升到 0.65.4，对恶意服务器更严格：主机密钥和签名必须是协商好的类型（同 OpenSSH），服务器也不能再没完没了地发扩展信息。

### 修复

- 连不上华为 VRP 等使用 ecdsa-sha2-nistp521 主机密钥的设备，输入密码前就报「SshKey: mpint encoding invalid」。([#183](https://github.com/since2006/shell-rs/issues/183))
- 连接时停在输入密码或确认主机密钥超过 30 秒，ShellRS 会一直占满一个 CPU 核，直到登录完成或取消。
- 有的设备（如 VTY 线路占满的 H3C 交换机）不回应探测系统用的第二个通道，SSH 终端连上后只有光标闪、什么也不显示；现在终端照常显示，探测不到系统就算了。([#102](https://github.com/since2006/shell-rs/issues/102))

## [0.1.22-beta.4]

### 新增

- 从访达（资源管理器）把文件拖到本地终端上，就把文件的完整路径输入到光标处，同系统自带的终端：空格和特殊字符自动转义，多个文件用空格隔开，不会回车。在 Claude Code 里拖进图片就附上图片。拖到远程终端上照旧用 ZMODEM 上传。([#181](https://github.com/since2006/shell-rs/issues/181))
- 跳板主机可以经它自己的代理连接：第 1 台跳板主机设了 HTTP / SOCKS5 代理或代理命令时，ShellRS 经它连到这台跳板主机，同单独连接它时一样。([#175](https://github.com/since2006/shell-rs/issues/175), [#178](https://github.com/since2006/shell-rs/pull/178))

### 改进

- AI 助手的对话都能选中复制：自己发的消息、展开后的命令和输出也能拖动选中，⌘C / Ctrl+C 复制；对话区有右键菜单「复制」，点在消息上还有「复制消息」，点在命令上有「复制命令」。([#177](https://github.com/since2006/shell-rs/issues/177))
- 剪贴板里只有图片时（截图、「复制图片」），在终端里粘贴（⌘V，其他平台 Ctrl+Shift+V）会替你按一下 Ctrl+V，Claude Code、Codex 这类工具随即从剪贴板读入图片；以前什么也不会发生。([#181](https://github.com/since2006/shell-rs/issues/181))
- 界面组件库升级到 gpui-kit 0.12：设置里的一组单选项用键盘时，按 Tab 进入整组、方向键切换选项，同系统的单选按钮；AI 助手的回答里，中文之间的换行不再多出一个空格。

### 修复

- Linux X11 桌面上（如 Linux Mint + fcitx5），在终端里输入中文时，输入法的候选框常常不在光标旁边，而是在窗口别处。([#72](https://github.com/since2006/shell-rs/issues/72))

## [0.1.22-beta.3]

### 新增

- 支持绿盟 OSMS 等堡垒机以 WinSCP 的方式拉起 ShellRS：地址不带 `sftp://`（`用户@地址:端口`），密码放在 `/rawsettings PasswordPlain=…` 里，ShellRS 打开 SFTP 标签连过去。([#3](https://github.com/since2006/shell-rs/issues/3))

### 改进

- 密码登录时，服务器同时支持键盘交互认证和密码认证的，先用键盘交互，同 OpenSSH、PuTTY。绿盟 OSMS 等只在键盘交互里认密码的堡垒机，以前用会话文件拉起时提示「已保存的密码被服务器拒绝」，输入正确的密码也登录不上，现在能直接登录。([#4](https://github.com/since2006/shell-rs/issues/4))

## [0.1.22-beta.2]

### 新增

- 支持绿盟 OSMS 等堡垒机用 Xshell 会话文件拉起 ShellRS（`ShellRS -newtab 标签名 C:\…\会话.xsh`）：读出会话里的地址、端口、用户名和密码，打开终端连过去，同 `ssh://` 链接。用户名里的 `#` 照原样保留。([#3](https://github.com/since2006/shell-rs/issues/3))
- 主机「高级设置」新增「允许旧算法」，给只支持 aes128-cbc 这类旧加密算法、或 SHA-1 密钥交换的老服务器和堡垒机用。连到这样的服务器时会提示，点「允许旧算法并重新连接」就能连上；堡垒机拉起的外部连接按地址记住，下次直接连上。能用新算法的服务器照样用新算法。([#4](https://github.com/since2006/shell-rs/issues/4))

### 改进

- 只支持 hmac-sha1 消息校验算法的老服务器现在默认就能连上，同 OpenSSH。

## [0.1.22-beta.1]

### 修复

- 修复 Linux 的 X11 桌面上有时完全用不了输入法的问题：ShellRS 的窗口出现得快，有时在和 fcitx5 等输入法连接好之前就拿到了焦点，之后这次运行里按切换键、从托盘选拼音都没用，只能重启 ShellRS 再碰运气。([#72](https://github.com/since2006/shell-rs/issues/72))
- 修复 Linux 上窗口自己画标题栏的桌面（如 GNOME）点标题栏的关闭按钮时，窗口大小和位置记不住，「退出前确认」也不问的问题。([#172](https://github.com/since2006/shell-rs/issues/172))

## [0.1.21]

### 新增

- SFTP 同步浏览：开着时一侧换目录，另一侧做同样的移动，进同名子目录、退同样几级，两边目录结构一样时可以一起逛，同 WinSCP。开关在两侧导航工具栏「前进」后面和 SFTP 标签的右键菜单里，按主机记住；另一侧没有对应的文件夹时问要不要创建。打开书签、输入的目录这类跳转只动这一侧。([#61](https://github.com/since2006/shell-rs/issues/61))
- SFTP 的本地、远程两侧可以对调：「设置 › SFTP › 文件列表 › 左右分栏顺序」选「远程在左，本地在右」，已打开的标签立即换边，拖过的分隔线各自保持宽度。([#61](https://github.com/since2006/shell-rs/issues/61)、[#167](https://github.com/since2006/shell-rs/pull/167))
- SFTP 标签和传输队列顶部显示传输状态：正在传输时转圈，传完显示「传输完成」或「部分失败」，不用切回标签、也不用往下翻队列就能看到。标签上的结果看过就消失。([#133](https://github.com/since2006/shell-rs/issues/133)、[#166](https://github.com/since2006/shell-rs/pull/166))
- 本地终端旁的右侧栏新增「文件」：这台电脑的文件夹，操作同 SFTP 标签的本机一侧，默认跟着终端所在的文件夹走，不用改 shell 配置。右侧栏的按钮顺序是命令片段、项目、文件，命令片段和文件与远程终端旁同一位置。([#153](https://github.com/since2006/shell-rs/pull/153))
- Windows 上 PowerShell 和命令提示符的本地终端也能记住所在的文件夹：「项目」里的终端下次在原来的文件夹打开，本地「文件」也跟着走。([#153](https://github.com/since2006/shell-rs/pull/153))
- AI 助手可以删除单个对话：对话标题栏的垃圾桶删除当前对话，确认后删除。([#171](https://github.com/since2006/shell-rs/issues/171))
- AI 助手的模型服务可以设置上下文大小：模型服务对话框的「高级设置」里填 `128K`、`1M` 这样的数，留空照旧按地址估算。跟着云同步。([#171](https://github.com/since2006/shell-rs/issues/171))

### 改进

- 标题栏的主机、端口转发、凭据三个按钮改成开关：再点一次正在显示的那个就收起左侧栏，同 ⌘B（Windows、Linux 上 Ctrl+Shift+B），原来单独的「隐藏侧栏」按钮去掉了。「设置」从左侧栏底部移到标题栏右上角，新建本地终端的按钮移到凭据按钮旁边。([#170](https://github.com/since2006/shell-rs/issues/170))
- 标题栏的图标加大了，不再随「界面字号」缩放，字号调大时按钮也不会超出标题栏；端口转发按钮旁不再显示运行数量。([#170](https://github.com/since2006/shell-rs/issues/170))

### 修复

- 修复同步过的主机改了代理命令后，同步一轮又变回原来的命令、其他设备也收不到新命令的问题。
- 修复 Windows 上窗口位置记不住、甚至开到屏幕外的问题：现在点关闭按钮和退出时记下位置；原来所在的显示器拔掉了就在主屏幕居中，有一部分出了屏幕就挪回屏幕内。
- 修复焦点在左侧栏的列表里时收起侧栏，所有快捷键都失灵的问题。
- 修复「在主机列表中定位」、查找文件结果的「定位」和 AI 助手部分工具调用前的图标显示为空白的问题。

## [0.1.21-beta.2]

### 改进

- Windows 上标题栏的图标改回和界面其他地方一样的大小（按钮 28、图标 14 像素）：上一个测试版里和 macOS 一样大，在 Windows 上显得偏大。标题栏仍然不随「界面字号」缩放。([#170](https://github.com/since2006/shell-rs/issues/170))

### 修复

- Windows 上窗口位置记不住：只开着开始页时点关闭按钮，下次启动窗口回到以前的位置，甚至跑到屏幕外。现在点关闭按钮和退出时记下窗口当时的位置；原来所在的显示器拔掉了就在主屏幕居中，分辨率或缩放变了让窗口有一部分出了屏幕，就把它挪回屏幕内。

## [0.1.21-beta.1]

### 改进

- 标题栏的主机、端口转发、凭据三个按钮改成开关：再点一次正在显示的那个就收起左侧栏，同 ⌘B（Windows、Linux 上 Ctrl+Shift+B）。原来单独的「隐藏侧栏」按钮去掉了。([#170](https://github.com/since2006/shell-rs/issues/170))
- 「设置」从左侧栏底部移到标题栏右上角，主题按钮旁边；新建本地终端的按钮移到凭据按钮旁边。([#170](https://github.com/since2006/shell-rs/issues/170))
- 标题栏的图标加大了，Windows 上和 macOS 一样大。标题栏不再随「界面字号」缩放，字号调大时按钮也不会超出标题栏；系统的显示缩放照常生效。([#170](https://github.com/since2006/shell-rs/issues/170))
- 端口转发按钮旁不再显示运行数量，哪些转发在运行看转发列表。([#170](https://github.com/since2006/shell-rs/issues/170))

### 修复

- 焦点在左侧栏的列表里时收起侧栏（按 ⌘B / Ctrl+Shift+B 或双击标签标题），所有快捷键都会失灵，连 ⌘B 也打不开侧栏，要先在窗口里点一下；现在焦点会交给中间区在前的标签。

## [0.1.20]

### 新增

- AI 助手：SSH 终端旁的右侧栏新增「AI 助手」，用中文或英文问这台主机的事（比如「磁盘为什么满了」），模型会读终端里的内容、在这台主机上执行命令、读文件，再回答你。默认没有启用，先在「设置 › AI 助手」里添加模型服务、打开「启用 AI 助手」。预设了 Anthropic、OpenAI、DeepSeek、通义千问、Kimi、智谱 GLM、豆包、硅基流动、OpenRouter 和本地的 Ollama、LM Studio，其他兼容的服务选「自定义」。命令可以在后台执行，也可以打进终端里执行；默认的批准方式「帮我批准」只在删除、重启、`sudo` 这类危险命令前先问。模型服务和 API Key 跟着云同步，对话只存在这台电脑上。使用时你的问题、终端内容和命令输出只发给你选的模型服务，不经过 ShellRS 的服务器。
- 主机的「连接方式」新增「代理命令」，同 OpenSSH 的 `ProxyCommand`：经 cloudflared（Cloudflare Access）、AWS SSM、Google Cloud IAP、tailcat、ncat 这类程序连到不开 22 端口的服务器，命令里的 `%h`、`%p`、`%r` 换成地址、端口和用户名。只有 SSH 主机能用；命令没装、没登录而退出时，错误里写出它的退出码和最后几行输出。从 `~/.ssh/config` 导入主机时，`ProxyCommand` 也会导入。([#103](https://github.com/since2006/shell-rs/issues/103)、[#134](https://github.com/since2006/shell-rs/pull/134))
- 终端录制：右键终端选「录制当前终端…」，选好保存位置（默认文件名形如 `ShellRS-20261123-174322.log`），终端显示的内容就按纯文本逐行写进这个文件，直到「停止录制当前终端」或关闭标签。颜色和控制字符都去掉，记事本就能打开；输入按回显记录，不回显的密码不会写进去。录制中终端右上角显示「录制中」。([#121](https://github.com/since2006/shell-rs/issues/121))
- 主机对话框的「高级设置」里新增「登录后执行的命令」：SSH 主机每次连上（断线后按 Enter 重连也算），把这些命令逐行输入终端，每行等上一行的输出停下再发。适合 `sudo -i`、`cd` 到常用目录，或在堡垒机菜单里选好目标机器。命令跟着云同步，不要在这里写密码。([#138](https://github.com/since2006/shell-rs/issues/138))
- 编辑器能打开和保存 GBK、GB18030、Big5、Shift_JIS、EUC-KR、Windows-1252 等不是 UTF-8 的文件：自动识别编码，状态栏显示编码（如「GBK · CRLF」），保存时按原编码写回，没改的地方保持原样；输入了原编码存不下的字（比如在 GBK 文件里输入 emoji），保存时会说明是哪个字，文件不会被改动。Markdown 预览也支持这些编码。([#159](https://github.com/since2006/shell-rs/issues/159))
- 云同步的配置码：在已开启同步的电脑上点「设置 › 云同步」里的「显示配置码…」，在另一台电脑上点「输入配置码…」、粘贴它，再输入同步密码就加入了同步，不用重填地址和密钥。配置码用同步密码加密；文件夹同步没有配置码。([#95](https://github.com/since2006/shell-rs/issues/95))
- SFTP 远程一侧可以粘贴上传：在访达、资源管理器或 IDE 里复制的文件和文件夹，在远程列表里按 ⌘V（Windows、Linux 上是 Ctrl+V 或 Shift+Insert）或右键空白处选「粘贴」，就上传到当前目录。([#129](https://github.com/since2006/shell-rs/issues/129))
- 左侧主机列表跟着当前标签选中它的主机：切换标签、或在分屏里点进另一个窗格时自动选中，不在视野里就滚过去。主机在折叠的分组里、或被搜索筛掉时，右键远程终端或 SFTP 标签，点「在主机列表中定位」，会逐级展开上层分组并选中它。([#135](https://github.com/since2006/shell-rs/issues/135)、[#161](https://github.com/since2006/shell-rs/pull/161))
- 退出前确认：开着标签时退出（⌘Q / Ctrl+Shift+Q、托盘的「退出」、Windows 和 Linux 上关闭窗口），先问一句「退出 ShellRS？」，免得误点后打开的会话全部断开。不想被问，在「设置 › 应用 › 窗口」关掉「退出前确认」；有没保存的文件时总会先问。([#152](https://github.com/since2006/shell-rs/issues/152))
- 新快捷键，作用于在前的远程终端：复制会话 ⌘⇧D（Windows、Linux 上 Ctrl+Shift+D）、打开 SFTP ⌘⇧S（Ctrl+Shift+S）、重新连接 ⌘⇧R（Ctrl+Shift+R，连着的也断开重连，比如改了服务器上的 profile 后让它生效）、显示或隐藏右侧栏的「文件」⌘⌥F（Ctrl+Alt+F），都可以在「设置 › 键盘快捷键」里改。([#137](https://github.com/since2006/shell-rs/issues/137)、[#151](https://github.com/since2006/shell-rs/issues/151))
- 「快速连接」有了快捷键：⌘P（Windows、Linux 上 Ctrl+Shift+P）打开「快速连接」，输入名称、地址等就能找到保存的主机，回车连接，在终端里也能按。原来的「聚焦搜索」快捷键（⌘K / Ctrl+K）去掉了，⌘K 只用来清屏。
- 终端里按 Shift+PageUp、Shift+PageDown 一次翻一屏回滚历史（Mac 笔记本的键盘上是 fn+Shift+↑、fn+Shift+↓）；vim、less 等全屏程序里照旧交给程序。([#148](https://github.com/since2006/shell-rs/issues/148))
- macOS 上可以从访达打开文件夹：把文件夹拖到程序坞里的 ShellRS 图标上，或用访达右键增强工具里的「用 ShellRS 打开」，就在那个文件夹里新开一个本地终端。ShellRS 不会成为打开文件夹的默认程序，双击文件夹照旧在访达里打开。([#146](https://github.com/since2006/shell-rs/issues/146))
- 编辑器为 XML、`.properties`、INI（含 systemd 单元文件、yum 的 `.repo`）和 nginx 配置着色；其他 `.conf` 仍是纯文本。([#142](https://github.com/since2006/shell-rs/issues/142))

### 改进

- Windows、Linux 上 ShellRS 自己的快捷键统一改成 Ctrl+Shift 加字母（同 Windows Terminal、GNOME Terminal），在终端里也能按：新建本地终端 Ctrl+Shift+T（以前的 Ctrl+T 在终端里会发给 shell，打出 `^T`，开不了第二个）、新建主机 Ctrl+Shift+N、新建分组 Ctrl+Shift+G、显示或隐藏侧栏 Ctrl+Shift+B、退出 Ctrl+Shift+Q。在「设置 › 键盘快捷键」里自己改过的保持不变；设成 Ctrl 加单个字母的，那一行下面会注明它在终端里发给 shell。([#163](https://github.com/since2006/shell-rs/issues/163))
- 远程终端断开后在原标签重连，断开前的内容（包括往上滚的历史）都保留，新连接的输出接在下面。([#162](https://github.com/since2006/shell-rs/issues/162))
- SSH 终端连接中途断开时，终端里写明「连接已断开」和原因（如服务器长时间没有响应），不再提示「进程已退出，退出码 0」；关闭标签时先告诉服务器再断开。([#140](https://github.com/since2006/shell-rs/issues/140))
- 系统服务详情和 Docker 容器详情的「日志」可以选中一段复制，标签栏右边的「复制日志」复制全部；Docker 详情里的环境变量也能选中复制。([#164](https://github.com/since2006/shell-rs/issues/164))
- 分屏时「复制会话」的新标签开在原标签所在的窗格，不再总是开在第一个窗格。([#105](https://github.com/since2006/shell-rs/issues/105)、[#160](https://github.com/since2006/shell-rs/pull/160))
- 开始页只有主机列表滚动，上面的标题和「快速连接」「新建主机…」按钮固定不动；底部可显示 ShellRS 官网的推荐内容。

### 修复

- 修复 Windows、Linux 上用飞书、元宝等划词工具选中终端里的文字时，终端里打出 `5~` 的问题。现在终端里按 Ctrl+Insert，选中了文字就复制，没选中时照旧发给程序，同 Windows Terminal。([#158](https://github.com/since2006/shell-rs/issues/158))
- 修复 Windows 上网络（VPN、Wi-Fi）抖动约 20 秒 SSH 连接就断开的问题，现在和其他平台一样，等服务器约两分钟才放弃。([#140](https://github.com/since2006/shell-rs/issues/140))
- 修复在 tmux 2.4–3.1（如 Ubuntu 20.04 自带的 3.0a）里运行 Claude Code 这类要全部鼠标移动的程序、detach 回到 shell 后，移动鼠标打出乱码、拖动选不了文字的问题。现在程序关掉任何一种鼠标上报时三种一起关，同 xterm。([#150](https://github.com/since2006/shell-rs/issues/150))
- 修复终端里 Shift+F5、Shift+F6 等带修饰键的功能键丢了 Shift、mc 的复制和改名用不了的问题，现在照 xterm 连同修饰键发给程序；F3、Shift+F3 只在查找条打开时用来查找，关着时发给程序。Windows、Linux 上 Shift+Insert 在终端里总是粘贴。([#145](https://github.com/since2006/shell-rs/issues/145))
- 修复 SFTP 本机一侧打不开 Windows 快捷方式（`.lnk`）的问题：指向文件夹的双击进入那个文件夹，指向文件的双击、编辑、预览打开它指向的文件。([#144](https://github.com/since2006/shell-rs/issues/144))
- 修复编辑器里把 Windows 剪贴板的文本粘贴进只用 LF 换行的脚本后，保存时混进 CRLF、让 `\` 续行失效的问题。([#129](https://github.com/since2006/shell-rs/issues/129))
- 修复 SFTP 里拖动列标题后只换了列宽、标题和内容留在原处的问题，现在整列一起移动，刷新、换目录后保持。
- 修复确认「放弃修改并退出」后，跳过退出前最后一次云同步的问题。

## [0.1.20-beta.7]

### 改进

- Windows、Linux 上 ShellRS 自己的快捷键统一改成 Ctrl+Shift 加字母（同 Windows Terminal、GNOME Terminal），在终端里也能按：新建本地终端 Ctrl+Shift+T（以前的 Ctrl+T 在终端里会发给 shell，打出 `^T`，开不了第二个）、新建主机 Ctrl+Shift+N、新建分组 Ctrl+Shift+G、显示或隐藏侧栏 Ctrl+Shift+B、聚焦搜索 Ctrl+Shift+P、退出 Ctrl+Shift+Q。在「设置 › 键盘快捷键」里自己改过的保持不变；设成 Ctrl 加单个字母的，那一行下面会注明它在终端里发给 shell。([#163](https://github.com/since2006/shell-rs/issues/163))
- macOS 上聚焦搜索（主机列表上方的搜索框）改为 ⌘P，在终端里也能用；⌘K 只用来清屏。
- 系统服务详情和 Docker 容器详情的「日志」可以选中一段复制，标签栏右边的「复制日志」复制全部；Docker 详情里的环境变量也能选中复制。([#164](https://github.com/since2006/shell-rs/issues/164))

## [0.1.20-beta.6]

### 新增

- AI 助手：SSH 终端旁的右侧栏新增「AI 助手」，用中文或英文问这台主机的事（比如「磁盘为什么满了」），模型会读终端里的内容、在这台主机上执行命令、读文件，再回答你。默认没有启用，先在「设置 › AI 助手」里添加模型服务、打开「启用 AI 助手」。预设了 Anthropic、OpenAI、DeepSeek、通义千问、Kimi、智谱 GLM、豆包、硅基流动、OpenRouter 和本地的 Ollama、LM Studio，其他兼容的服务选「自定义」。命令可以在后台执行，也可以打进终端里执行；默认的批准方式「帮我批准」只在删除、重启、`sudo` 这类危险命令前先问。模型服务和 API Key 跟着云同步，对话只存在这台电脑上。使用时你的问题、终端内容和命令输出只发给你选的模型服务，不经过 ShellRS 的服务器。
- 编辑器能打开和保存 GBK、GB18030、Big5、Shift_JIS、EUC-KR、Windows-1252 等不是 UTF-8 的文件：自动识别编码，状态栏显示编码（如「GBK · CRLF」），保存时按原编码写回，没改的地方保持原样；输入了原编码存不下的字（比如在 GBK 文件里输入 emoji），保存时会说明是哪个字，文件不会被改动。Markdown 预览也支持这些编码。([#159](https://github.com/since2006/shell-rs/issues/159))
- 左侧主机列表跟着当前标签选中它的主机：切换标签、或在分屏里点进另一个窗格时自动选中，不在视野里就滚过去。主机在折叠的分组里、或被搜索筛掉时，右键远程终端或 SFTP 标签，点「在主机列表中定位」，会逐级展开上层分组并选中它。([#135](https://github.com/since2006/shell-rs/issues/135)、[#161](https://github.com/since2006/shell-rs/pull/161))

### 改进

- 远程终端断开后在原标签重连，断开前的内容（包括往上滚的历史）都保留，新连接的输出接在下面。([#162](https://github.com/since2006/shell-rs/issues/162))
- 分屏时「复制会话」的新标签开在原标签所在的窗格，不再总是开在第一个窗格。([#105](https://github.com/since2006/shell-rs/issues/105)、[#160](https://github.com/since2006/shell-rs/pull/160))

### 修复

- 修复 Windows、Linux 上用飞书、元宝等划词工具选中终端里的文字时，终端里打出 `5~` 的问题。现在终端里按 Ctrl+Insert，选中了文字就复制，没选中时照旧发给程序，同 Windows Terminal。([#158](https://github.com/since2006/shell-rs/issues/158))

## [0.1.20-beta.5]

### 修复

- 修复 SFTP、右侧栏「文件」和「查找文件」的文件列表里右键不弹出菜单的问题；在这些列表或其他面板的空白处右键后，「设置」、关闭标签等按钮点了没反应的问题也一并修复。前几个测试版都有这个问题。([#154](https://github.com/since2006/shell-rs/issues/154))

## [0.1.20-beta.4]

### 新增

- 主机的「连接方式」新增「代理命令」，同 OpenSSH 的 `ProxyCommand`：经 cloudflared（Cloudflare Access）、AWS SSM、Google Cloud IAP、tailcat、ncat 这类程序连到不开 22 端口的服务器，命令里的 `%h`、`%p`、`%r` 换成地址、端口和用户名。只有 SSH 主机能用；命令没装、没登录而退出时，错误里写出它的退出码和最后几行输出。从 `~/.ssh/config` 导入主机时，`ProxyCommand` 也会导入。([#103](https://github.com/since2006/shell-rs/issues/103)、[#134](https://github.com/since2006/shell-rs/pull/134))
- 退出前确认：开着标签时退出（⌘Q / Ctrl+Q、托盘的「退出」、Windows 和 Linux 上关闭窗口），先问一句「退出 ShellRS？」，免得误点后打开的会话全部断开。不想被问，在「设置 › 应用 › 窗口」关掉「退出前确认」；有没保存的文件时总会先问。([#152](https://github.com/since2006/shell-rs/issues/152))

### 修复

- 修复确认「放弃修改并退出」后，跳过退出前最后一次云同步的问题。

## [0.1.20-beta.3]

### 修复

- 修复前两个测试版里，对话框中的错误提示（比如新建主机时没填地址就点「保存」）被对话框挡住、看不到的问题。

## [0.1.20-beta.2]

### 新增

- 终端录制：右键终端选「录制当前终端…」，选好保存位置（默认文件名形如 `ShellRS-20261123-174322.log`），终端显示的内容就按纯文本逐行写进这个文件，直到「停止录制当前终端」或关闭标签。颜色和控制字符都去掉，记事本就能打开；输入按回显记录，不回显的密码不会写进去。录制中终端右上角显示「录制中」。([#121](https://github.com/since2006/shell-rs/issues/121))
- 「重新连接」快捷键：⌘⇧R（Windows、Linux 上 Ctrl+Shift+R）重新连接在前的远程终端，连着的也断开重连，比如改了服务器上的 profile 后让它生效；可以在「设置 › 键盘快捷键」里改。([#151](https://github.com/since2006/shell-rs/issues/151))

### 改进

- 开始页只有主机列表滚动，上面的标题和「快速连接」「新建主机…」按钮固定不动；底部可显示 ShellRS 官网的推荐内容。

### 修复

- 修复在 tmux 2.4–3.1（如 Ubuntu 20.04 自带的 3.0a）里运行 Claude Code 这类要全部鼠标移动的程序、detach 回到 shell 后，移动鼠标打出乱码、拖动选不了文字的问题。现在程序关掉任何一种鼠标上报时三种一起关，同 xterm。([#150](https://github.com/since2006/shell-rs/issues/150))

## [0.1.20-beta.1]

### 新增

- 主机对话框的「高级设置」里新增「登录后执行的命令」：SSH 主机每次连上（断线后按 Enter 重连也算），把这些命令逐行输入终端，每行等上一行的输出停下再发。适合 `sudo -i`、`cd` 到常用目录，或在堡垒机菜单里选好目标机器。命令跟着云同步，不要在这里写密码。([#138](https://github.com/since2006/shell-rs/issues/138))
- 云同步的配置码：在已开启同步的电脑上点「设置 › 云同步」里的「显示配置码…」，在另一台电脑上点「输入配置码…」、粘贴它，再输入同步密码就加入了同步，不用重填地址和密钥。配置码用同步密码加密；文件夹同步没有配置码。([#95](https://github.com/since2006/shell-rs/issues/95))
- SFTP 远程一侧可以粘贴上传：在访达、资源管理器或 IDE 里复制的文件和文件夹，在远程列表里按 ⌘V（Windows、Linux 上是 Ctrl+V 或 Shift+Insert）或右键空白处选「粘贴」，就上传到当前目录。([#129](https://github.com/since2006/shell-rs/issues/129))
- 新快捷键，作用于在前的远程终端：复制会话 ⌘⇧D（Windows、Linux 上 Ctrl+Shift+D）、打开 SFTP ⌘⇧S（Ctrl+Shift+S）、显示或隐藏右侧栏的「文件」⌘⌥F（Ctrl+Alt+F），都可以在「设置 › 键盘快捷键」里改。([#137](https://github.com/since2006/shell-rs/issues/137))
- 终端里按 Shift+PageUp、Shift+PageDown 一次翻一屏回滚历史（Mac 笔记本的键盘上是 fn+Shift+↑、fn+Shift+↓）；vim、less 等全屏程序里照旧交给程序。([#148](https://github.com/since2006/shell-rs/issues/148))
- macOS 上可以从访达打开文件夹：把文件夹拖到程序坞里的 ShellRS 图标上，或用访达右键增强工具里的「用 ShellRS 打开」，就在那个文件夹里新开一个本地终端。ShellRS 不会成为打开文件夹的默认程序，双击文件夹照旧在访达里打开。([#146](https://github.com/since2006/shell-rs/issues/146))
- 编辑器为 XML、`.properties`、INI（含 systemd 单元文件、yum 的 `.repo`）和 nginx 配置着色；其他 `.conf` 仍是纯文本。([#142](https://github.com/since2006/shell-rs/issues/142))

### 改进

- SSH 终端连接中途断开时，终端里写明「连接已断开」和原因（如服务器长时间没有响应），不再提示「进程已退出，退出码 0」；关闭标签时先告诉服务器再断开。([#140](https://github.com/since2006/shell-rs/issues/140))

### 修复

- 修复 Windows 上网络（VPN、Wi-Fi）抖动约 20 秒 SSH 连接就断开的问题，现在和其他平台一样，等服务器约两分钟才放弃。([#140](https://github.com/since2006/shell-rs/issues/140))
- 修复终端里 Shift+F5、Shift+F6 等带修饰键的功能键丢了 Shift、mc 的复制和改名用不了的问题，现在照 xterm 连同修饰键发给程序；F3、Shift+F3 只在查找条打开时用来查找，关着时发给程序。Windows、Linux 上 Shift+Insert 在终端里总是粘贴。([#145](https://github.com/since2006/shell-rs/issues/145))
- 修复 SFTP 本机一侧打不开 Windows 快捷方式（`.lnk`）的问题：指向文件夹的双击进入那个文件夹，指向文件的双击、编辑、预览打开它指向的文件。([#144](https://github.com/since2006/shell-rs/issues/144))
- 修复编辑器里把 Windows 剪贴板的文本粘贴进只用 LF 换行的脚本后，保存时混进 CRLF、让 `\` 续行失效的问题。([#129](https://github.com/since2006/shell-rs/issues/129))
- 修复 SFTP 里拖动列标题后只换了列宽、标题和内容留在原处的问题，现在整列一起移动，刷新、换目录后保持。

## [0.1.19]

### 新增

- SSH 主机可以自动填写动态验证码（TOTP）：在主机对话框的「高级设置」里勾选「启用动态验证码」并填上 OTP 密钥，服务器在交互认证里问验证码时，ShellRS 自动提交当前的 6 位码；「交互认证识别文本」留空时认 Verification code、OTP、MFA、验证码、动态口令等常见说法。终端、SFTP、端口转发、外部 CLI、「测试连接」和跳板都自动填写。OTP 密钥只存进系统钥匙串，跟着云同步。
- 终端背景图：在「外观」里浅色、深色各设一张，各有「启用」开关和「透明度」，跟着外观切换；图片只铺在终端里，分屏时每一格各自铺满。([#43](https://github.com/since2006/shell-rs/issues/43)、[#113](https://github.com/since2006/shell-rs/issues/113))
- 主机列表搜索框右边新增「显示主机详情」按钮：打开后每台主机在名称下面显示 用户@地址:端口，有备注再加一行备注；再点一下回到只显示名称。开关会记住。([#116](https://github.com/since2006/shell-rs/issues/116))

### 改进

- 使用凭据的主机可以另填用户名，一把私钥就能登录用户名不同的服务器；不填仍用凭据里的用户名。ShellRS 0.1.18 及更早的版本仍以凭据的用户名登录这些主机。([#112](https://github.com/since2006/shell-rs/issues/112))
- 关键字高亮预置了 11 条规则（来自 [#113](https://github.com/since2006/shell-rs/issues/113) 里用户分享的方案）：错误、成功、警告、IP 和 MAC 地址、带单位的大小、日期和时间、数字等，颜色在默认的浅色和深色背景上都看得清。旧版的三条示例没改过的，自动换成新预置；改过的不受影响。
- 左右侧栏可以拖得更窄（左边 180、右边 220），拖过的宽度下次启动照旧；「设置 › 应用 › 窗口 › 侧栏宽度」可以恢复默认。

### 修复

- 修复 macOS 上在终端里长按按键会弹出重音选择、只输入一个字符的问题，现在会连续输入。([#114](https://github.com/since2006/shell-rs/issues/114))
- 修复用极空间 NAS 的 WebDAV 云同步时，在空文件夹里创建同步却提示已有别的设备开启了同步的问题。

## [0.1.18]

### 新增

- macOS 上有了菜单栏，和其他 Mac 应用一样：⌘H 隐藏 ShellRS、⌥⌘H 隐藏其他应用、⌘M 最小化窗口；「关于 ShellRS」显示版本号和官网链接。([#88](https://github.com/since2006/shell-rs/issues/88))
- 撰写窗格记住发过的命令，按 ↑、↓ 像在终端里一样翻看，最多记最近 500 条。
- 本地终端旁的右侧栏也有「命令片段」，点一下就打进本地终端。

### 改进

- 命令片段的分类可以像主机分组一样任意嵌套，片段和分类都能拖动排序；列表只显示名称，鼠标移到片段上时显示它的命令。顺序和嵌套跟着云同步，ShellRS 0.1.17 及更早的版本把分类都列在最外层，但不会改掉别处的顺序和嵌套。
- Windows 和 Linux 上「关闭标签」的默认快捷键由 Ctrl+W 改为 Ctrl+Shift+W（同 Windows Terminal），在终端里也能用；Ctrl+W 照旧留给 shell。自己改过这个快捷键的不受影响。
- 右侧栏「文件」的「目录跟随」开关按主机记住：这台主机之后打开的「文件」照最后一次的开关，重启 ShellRS 后也一样。
- 传输队列新加批次时自动滚到它，不用手动拉滚动条。

## [0.1.17]

### 共享业务核心，为移动端做准备

这个版本将桌面端的 SSH 连接、SFTP 传输、主机与凭据管理、数据库持久化和云同步抽成了独立于界面的 Rust 业务库。桌面端已改用这些共享核心，并提供 Swift、Kotlin 接口，让后续的 iOS、Android 客户端复用同一套认证、断点续传和端到端加密同步能力。共享核心和移动端接口采用 MIT 许可，桌面应用仍采用 GPL-3.0-only 许可。

### 新增

- 应用锁：支持启动密码、闲置自动锁定，并可选择锁定时是否允许外部 CLI 访问。应用锁设置和密码校验值保存在系统钥匙串里。
- Windows 上新增「设置 → 应用 → 窗口 → 关闭窗口时最小化到托盘」：关闭窗口后连接、传输和端口转发继续运行，可从托盘恢复窗口或退出，默认关闭。([#83](https://github.com/since2006/shell-rs/issues/83))
- 可在「设置 → 终端 → 终端交互」选择光标样式，以及是否闪烁。
- 标签菜单中的「复制会话」会继承原标签的名称；SSH 终端已获知工作目录时，新终端还会恢复原工作目录。

### 改进

- 左侧栏会记住显示或隐藏状态，下次启动时恢复。
- 可从标题栏的「快速连接」按钮直接打开已保存的主机；侧栏开关随面板边缘移动，面板最小宽度保持为默认宽度。

### 修复

- 修复 macOS 唤醒或切换显示器时，屏幕暂时不可用导致闪退的问题。
- 修复 Windows 11 LTSC 等没装 Visual C++ 运行库的 Windows 上，ShellRS 启动时提示「找不到 VCRUNTIME140.dll」、打不开的问题。

## [0.1.17-beta.1]

### 修复

- 修复 Windows 11 LTSC 等没装 Visual C++ 运行库的 Windows 上，ShellRS 启动时提示「找不到 VCRUNTIME140.dll」、打不开的问题。

## [0.1.16]

### 新增

- 云同步：在几台电脑之间同步数据，数据使用端到端加密（E2EE）：离开这台电脑前就已加密，远端只有密文，只有拥有密码的设备能解开。
- 标签放不下时，可以用鼠标滚轮左右滚动标签栏。

### 修复

- 修复服务器上的 zsh 用了 oh-my-zsh 等配置时，终端里按 Home、End 不能跳到行首、行尾的问题。

## [0.1.16-beta.1]

### 新增

- 云同步：在几台电脑之间同步数据，数据使用端到端加密（E2EE）：离开这台电脑前就已加密，远端只有密文，只有拥有密码的设备能解开。
- 标签放不下时，可以用鼠标滚轮左右滚动标签栏。

## [0.1.15]

### 新增

- 撰写窗格：在终端下方先把命令写好、改好（可以多行）再发送，⌘⇧E（Windows 和 Linux 上 Ctrl+Shift+E）或终端右键菜单打开。命令广播的命令栏并入撰写窗格。
- 用鼠标中键点标签就能关闭它，同点 ×。

### 改进

- Windows 上界面字号默认为 14，正文和系统界面的字一样大。
- 导入主机时不再列出用户名是 git 的主机和 GitHub、GitLab 等代码托管平台的地址，它们只用来推拉代码、不能登录。
- 只剩一个标签时也显示为选中的标签，和有多个标签时一样。

### 修复

- 修复 Windows 上「上传…」的选择框只显示文件夹、选不了文件的问题。
- 修复 Linux AppImage 版的本地终端里，zsh 中 cargo、rustc 等命令报错「unknown proxy name」不能用的问题。
- 修复电脑繁忙时，把文件拖到远程终端上，有时会弹出选择框问要上传哪些文件、而不是直接上传的问题。
- 修复在终端里把光标移回已输入的文字中间、再用输入法打字时，拼音和后面的文字叠在一起看不清的问题。
- 修复标签栏两端按钮区的边框和标签栏底线对不齐的问题。
- 修复标签名里 g、p 等字母的下半截显示不全的问题。

## [0.1.15-beta.2]

### 改进

- 只剩一个标签时也显示为选中的标签，和有多个标签时一样。

### 修复

- 修复在终端里把光标移回已输入的文字中间、再用输入法打字时，拼音和后面的文字叠在一起看不清的问题。

## [0.1.15-beta.1]

### 新增

- 撰写窗格：在终端下方先把命令写好、改好（可以多行）再发送，⌘⇧E（Windows 和 Linux 上 Ctrl+Shift+E）或终端右键菜单打开。命令广播的命令栏并入撰写窗格。

### 改进

- Windows 上界面字号默认为 14，正文和系统界面的字一样大。
- 导入主机时不再列出用户名是 git 的主机和 GitHub、GitLab 等代码托管平台的地址，它们只用来推拉代码、不能登录。

### 修复

- 修复 Windows 上「上传…」的选择框只显示文件夹、选不了文件的问题。
- 修复标签栏两端按钮区的边框和标签栏底线对不齐的问题。
- 修复标签名里 g、p 等字母的下半截显示不全的问题。

## [0.1.14]

### 新增

- 本地终端旁的右侧栏新增「项目」：像主机一样分组保存本地终端，关掉 ShellRS 再打开，在原来的文件夹接着用。
- 「项目」里的终端关闭或退出时保留最后 1000 行输出，下次打开先显示出来，可在设置里关闭。
- 在 Claude Code 等支持的程序里可以按 Shift+Enter 换行，本地终端和远程终端都可以。
- 新增快捷键「最大化窗口」⌃⌘↑ 和「还原窗口」⌃⌘↓（macOS）。
- 新增「显示或隐藏 ShellRS」全局快捷键，在其他程序里也能用，默认不设键，在 设置 › 键盘快捷键 里设置。

### 改进

- 右侧栏按主机记住是否打开、打开的是哪个工具：在一台主机上打开了「文件」，以后连这台主机都会自动打开。
- 在 Windows 和 Linux 的终端里，Ctrl 加字母（如 tmux 的 Ctrl+B）照常发给 shell，不再触发 ShellRS 的快捷键。
- 鼠标在终端的文字区显示为文本光标。
- 本地终端的标签名太长时只显示所在目录的名字。
- 标签名太长时末尾显示省略号，不再把标签撑得很宽。
- 导入主机时显示不下的名称、地址等，鼠标停上去显示全文。

### 修复

- 修复 tmux 分屏线等制表符在终端里一段一段断开的问题。
- 修复在 150% 缩放的笔记本等小屏幕上首次打开时窗口超出屏幕的问题。
- 修复 Linux 上 GNOME 等桌面的 Dock 里显示通用程序图标、而不是 ShellRS 图标的问题。
- 修复导入主机时认证名太长盖住「状态」列的问题。

## [0.1.14-beta.4]

### 新增

- 本地终端旁的右侧栏新增「项目」：像主机一样分组保存本地终端，关掉 ShellRS 再打开，在原来的文件夹接着用。
- 「项目」里的终端关闭或退出时保留最后 1000 行输出，下次打开先显示出来，可在设置里关闭。

## [0.1.14-beta.3]

### 改进

- 右侧栏按主机记住是否打开、打开的是哪个工具：在一台主机上打开了「文件」，以后连这台主机都会自动打开。
- 鼠标在终端的文字区显示为文本光标。

## [0.1.14-beta.2]

### 新增

- 新增快捷键「最大化窗口」⌃⌘↑ 和「还原窗口」⌃⌘↓（macOS）。
- 新增「显示或隐藏 ShellRS」全局快捷键，在其他程序里也能用，默认不设键，在 设置 › 键盘快捷键 里设置。

### 改进

- 在 Windows 和 Linux 的终端里，Ctrl 加字母（如 tmux 的 Ctrl+B）照常发给 shell，不再触发 ShellRS 的快捷键。

## [0.1.14-beta.1]

### 新增

- 在 Claude Code 等支持的程序里可以按 Shift+Enter 换行，本地终端和远程终端都可以。

### 改进

- 本地终端的标签名太长时只显示所在目录的名字。
- 标签名太长时末尾显示省略号，不再把标签撑得很宽。

## [0.1.13]

### 新增

- 从 ~/.ssh/config 和 ~/.ssh/known_hosts 导入主机：在主机列表的「…」菜单或空白处右键菜单里打开，预览后勾选导入，每台可改名称、分组、用户名和认证。
- 命令广播：点标签栏左边的喇叭，勾选几个终端后它们自动并排显示，从上方的命令栏把命令发给全部；也可以打开「同步按键」，在一个终端里打字同时发给其他终端。
- Windows 便携版：解压即用，数据都在程序旁边的 data 文件夹里，同样会自动更新。

### 改进

- 远程终端断开后按 Space 关闭标签页，按 Enter 照旧重新连接。
- 在没有显卡的虚拟机里（由 CPU 渲染界面）占用的 CPU 更少：终端刷屏时少画几帧，光标不再闪烁，不播放动画。
- 中文界面的「查看更新内容」打开中文的更新日志。

### 修复

- 修复界面缩放为 150% 等比例时终端文字发虚的问题。
- 修复分屏里看得见的终端响铃时也弹出提醒的问题。

## [0.1.13-beta.3]

### 新增

- 命令广播：点标签栏左边的喇叭，勾选几个终端后它们自动并排显示，从上方的命令栏把命令发给全部；也可以打开「同步按键」，在一个终端里打字同时发给其他终端。

### 修复

- 分屏里看得见的终端响铃时不再弹出提醒。

## [0.1.13-beta.2]

### 改进

- 在没有显卡的虚拟机里（由 CPU 渲染界面）占用的 CPU 更少：终端刷屏时少画几帧，光标不再闪烁，不播放动画。

## [0.1.13-beta.1]

### 新增

- Windows 便携版：解压即用，数据都在程序旁边的 data 文件夹里，同样会自动更新。

### 改进

- 中文界面的「查看更新内容」打开中文的更新日志。

## [0.1.12]

### 新增

- 终端支持 ZMODEM：远端运行 rz、sz 即可上传、下载文件，也可以把文件拖到远程终端上传。
- 新增 Telnet 主机：支持自动登录、SSH 跳板和代理连接。
- 新增串口主机：连接本机的串口设备，支持测试连接和发送 Break。
- 右侧栏新增 Kubernetes：浏览集群资源和容器日志，编辑 YAML、重启和删除；默认不显示，在 设置 › 终端 › 侧栏功能 里打开。
- 右侧栏新增 tmux：查看、新建、连接、重命名和结束 tmux 会话。
- 右侧栏新增「GPU/NPU」：查看 NVIDIA 和华为昇腾的利用率、显存、温度、功耗和计算进程；默认不显示，在 设置 › 终端 › 侧栏功能 里打开。
- 设置 › 终端 › 侧栏功能：选择右侧栏显示哪些工具。
- 设置 › 外观 新增界面字号，终端外按 ⌘= / ⌘- 调整。
- 终端右键菜单新增全选、复制 IP 和复制 ID。

### 改进

- 编辑主机时可以更换协议。
- 编辑或删除主机不再影响已打开的标签，新开的标签才用新的设置。
- 主机图标一律彩色；标签断开或连接中时图标和名称变灰，不再显示状态小点。
- 状态栏显示当前标签的连接状态。
- SFTP 同时传输多个文件，大量小文件的上传下载更快；最大同时传输数量可在 设置 › SFTP 里调整。
- 系统监控里放不下的系统名、CPU 型号等改为换行显示，不再截断。

### 修复

- 修复堡垒机的 ssh:// 链接用户名带 / 时连错地址的问题。
- 修复跳板主机连不上目标主机时，报错像是跳板主机本身连接超时的问题。
- 修复终端里拖动选择到上下边缘以外时不会滚动、选不到屏幕外内容的问题。
- 修复终端里运行 ollama 等程序后，提示符后多出 11;rgb:… 的问题。
- 修复 Linux 版在 Ubuntu 20.04 等较老的系统上打不开的问题，现在 glibc 2.31 以上即可运行。

## [0.1.11-beta.2]

### 新增

- 新增 Telnet 主机：支持自动登录、SSH 跳板和代理连接。
- 新增串口主机：连接本机的串口设备，支持测试连接和发送 Break。
- 右侧栏新增 Kubernetes：浏览集群资源和容器日志，编辑 YAML、重启和删除；默认不显示，在 设置 › 终端 › 侧栏功能 里打开。
- 右侧栏新增 tmux：查看、新建、连接、重命名和结束 tmux 会话。

### 改进

- 编辑主机时可以更换协议。
- 编辑或删除主机不再影响已打开的标签，新开的标签才用新的设置。
- 主机图标一律彩色；标签断开或连接中时图标和名称变灰，不再显示状态小点。
- 状态栏显示当前标签的连接状态。

## [0.1.11-beta.1]

### 新增

- 右侧栏新增「GPU/NPU」：查看 NVIDIA 和华为昇腾的利用率、显存、温度、功耗和计算进程，按 8 卡机器设计；默认不显示，在 设置 › 终端 › 侧栏功能 里打开。
- 设置 › 终端 › 侧栏功能：选择右侧栏显示哪些工具。
- 设置 › 外观 新增界面字号，终端外按 ⌘= / ⌘- 调整。
- 终端右键菜单新增全选、复制 IP 和复制 ID。

### 改进

- SFTP 同时传输多个文件，大量小文件的上传下载更快；最大同时传输数量可在 设置 › SFTP 里调整。
- 系统监控里放不下的系统名、CPU 型号等改为换行显示，不再截断。

### 修复

- 修复堡垒机的 ssh:// 链接用户名带 / 时连错地址的问题。
- 修复终端里拖动选择到上下边缘以外时不会滚动、选不到屏幕外内容的问题。
- 修复终端里运行 ollama 等程序后，提示符后多出 11;rgb:… 的问题。
- 修复 Linux 版在 Ubuntu 20.04 等较老的系统上打不开的问题，现在 glibc 2.31 以上即可运行。

## [0.1.10]

### 新增

- 右侧栏新增「文件」：在终端旁浏览、上传、下载和编辑远程文件，直接使用终端的连接，不用再次登录。
- 「文件」跟随终端的当前目录，bash、zsh 可一键自动配置。
- SFTP 远程侧新增「查找文件」。
- SFTP 文件列表可选彩色图标（设置 › SFTP › 图标风格）。
- 标签显示连接状态：连接中黄点、断开红点；远程终端断开后按 Enter 即可重连。

### 改进

- 服务器主机密钥变更时，可在核验指纹后选择「更新并连接」，无需手动修改 known_hosts。
- 主机名称可以留空，默认使用连接地址。

### 修复

- 修复 Windows 下部分堡垒机配置 ShellRS 为 Xshell 或 WinSCP 客户端时，提示「请使用官方客户端」的问题。
- 修复连接 Windows 主机时标签不显示 Windows 图标的问题。

## [0.1.10-beta.2]

### 改进

- 服务器主机密钥变更时，可在核验指纹后选择「更新并连接」，无需手动修改 known_hosts。

### 修复

- 修复 Windows 下部分堡垒机配置 ShellRS 为 Xshell 或 WinSCP 客户端时，提示「请使用官方客户端」的问题。

## [0.1.10-beta.1]

### 改进

- 服务器主机密钥变更时，可在核验指纹后选择「更新并连接」，无需手动修改 known_hosts。

### 修复

- 修复 Windows 下部分堡垒机配置 ShellRS 为 Xshell 客户端时，提示「请使用官方客户端」的问题。

## [0.1.9]

### 新增

- 设置 › 终端新增「本地终端」：可指定本地终端运行的 shell 和参数，下拉列出本机装的常用 shell。
- 自定义快捷键可以用 Shift 加 Insert、Delete 等键，如 Shift+Insert 粘贴。

### 改进

- Windows 本地终端默认使用 PowerShell，标签只显示程序名。
- Windows 安装程序在中文系统上显示中文。
- 应用图标大小与 macOS 上的其他应用一致。

## [0.1.9-beta.1]

### 新增

- 设置 › 终端新增「本地终端」：可指定本地终端运行的 shell 和参数，下拉列出本机装的常用 shell。
- 自定义快捷键可以用 Shift 加 Insert、Delete 等键，如 Shift+Insert 粘贴。

### 改进

- Windows 本地终端默认使用 PowerShell。
- Windows 安装程序在中文系统上显示中文。
- 应用图标大小与 macOS 上的其他应用一致。

## [0.1.8]

### 新增

- 设置 › 终端新增「终端交互」：选中即复制，右键可设为粘贴、显示菜单或无动作。

### 改进

- macOS 安装包分为 Apple Silicon 和 Intel 两种，下载更小。

### 修复

- 修复 ESXi 等主机「测试连接」报需要键盘交互式认证、保存的密码不起作用。
- 修复启动后不久检查更新时，「重启并安装」报找不到文件。

## [0.1.8-beta.1]

### 新增

- 设置 › 终端新增「终端交互」：选中即复制，右键可设为粘贴、显示菜单或无动作。

### 改进

- macOS 安装包分为 Apple Silicon 和 Intel 两种，下载更小。

### 修复

- 修复 ESXi 等主机「测试连接」报需要键盘交互式认证、保存的密码不起作用。

## [0.1.7]

### 新增

- Windows 上 SFTP 本地目录列表列出各个驱动器，可切换到其他盘。

### 改进

- SFTP 文件列表点列名即可排序。

### 修复

- 修复经部分堡垒机上传文件失败、编辑器保存时 SFTP 连接断开。
- 修复 SFTP 换目录后拖宽的列恢复原宽。

## [0.1.7-beta.2]

### 新增

- Windows 上 SFTP 本地目录列表列出各个驱动器，可切换到其他盘。

### 改进

- SFTP 文件列表点列名即可排序。

### 修复

- 修复 SFTP 换目录后拖宽的列恢复原宽。

## [0.1.7-beta.1]

### 修复

- 修复经部分堡垒机上传文件失败、编辑器保存时 SFTP 连接断开。

## [0.1.6]

### 新增

- 外部 CLI 新增 `shellrs exec --terminal`：在 ShellRS 已打开的终端里执行命令，适用于只允许登录一次的堡垒机。
- 终端右侧显示滚动条，可拖动翻看历史输出。

## [0.1.6-beta.1]

### 新增

- 外部 CLI 新增 `shellrs exec --terminal`：在 ShellRS 已打开的终端里执行命令，适用于只允许登录一次的堡垒机。

## [0.1.5]

### 新增

- 界面支持英文：默认跟随系统语言，也可在「设置 › 外观 › 界面语言」切换，改了立即生效。
- 英文用户手册；README 默认显示英文版。
- 匿名使用统计，可在「设置 › 关于 › 隐私」关闭。

### 改进

- 默认深色外观改为不刺眼的炭灰。
- 列表里悬停和选中的行更容易分清。
- 分屏时右侧栏跟着点进去的远程终端，标题显示主机名。
- Docker 的标签放不下时横向滚动，不再截断。

### 修复

- 把标签拖进另一组盖住终端后，右侧栏随之收起。

## [0.1.4]

### 新增

- 终端主题：浅色、深色外观各有 10 套配色可选，界面也可以选择跟着主题配色。
- 终端关键字高亮：按规则给匹配的文字上色，匹配时还可以发通知。
- 设置新增「键盘快捷键」：查看、改绑、禁用或恢复默认快捷键，并新增切换标签的快捷键。
- 终端里 ⌘= / ⌘- / ⌘0（其他平台 Ctrl）调终端字号，终端外缩放界面。
- 设置 › 应用：记住窗口大小和位置。
- 设置 › 关于：官网链接。
- 外部 CLI 可以查看、新建、修改和删除主机与凭据（`shellrs hosts`、`shellrs credentials`），并新增目录同步 `shellrs sync`。

### 改进

- 主机列表的搜索也能按分组名找。
- 设置页切到别的标签再回来，停在原来的分类上。
- 终端字号范围改为 10–28。
- 外部 CLI 列出主机改为 `shellrs hosts list`。

### 修复

- 远程程序卡在半帧时，终端画面不再冻住。

## [0.1.3]

### 新增

- SFTP 内置编辑器：双击文本文件在编辑器标签里编辑，⌘S 直接保存回服务器，常见语言语法高亮。
- SFTP 预览：双击图片快速查看，可放大、缩小、看原图；Markdown 和 SVG 右键「预览」。
- SFTP「显示隐藏文件」开关，本地、远程各自独立。
- SFTP 右键「复制路径」。
- 终端里的网址显示为链接，⌘ 单击（其他平台 Ctrl 单击）用浏览器打开。
- 终端支持鼠标：vim、htop、tmux 里可以点击和滚动。
- 远程程序（如 tmux、vim）复制的内容直接进本机剪贴板。
- 终端通知：程序请求通知或响铃时，ShellRS 不在前台会发系统通知。
- 外部 CLI 新增 `shellrs exec --json`，Windows PowerShell 下不再有引号和乱码问题。

### 改进

- SFTP 目录的右键菜单去掉了多余的「打开」，双击即可进入。

## [0.1.2]

### 新增

- 临时连接：标题栏右上角的「临时连接…」连一台主机而不保存，密码只留在内存里（新建主机请用主机列表的「+」或 ⌘N）。
- 开始页的「快速连接」：搜索保存的主机，回车或单击连接。

### 改进

- 「测试连接」不再要求填写密码，没填时按「无密码」的方式尝试。

## [0.1.1]

### 改进

- 精简了给 AI Agent 的 Skill 说明。

## [0.1.0]

ShellRS 的第一个公开版本。

### 新增

- 主机与分组：持久保存，分组可以多层嵌套，支持搜索和拖动整理。
- 凭据：密码、密钥（本机文件、粘贴或生成新密钥）和 SSH Agent，多台主机可以共用一条凭据。
- 连接方式：直接连接、SSH 跳板或 HTTP / SOCKS5 代理。
- 终端：本地终端和多个 SSH 终端，支持查找、清屏和延迟显示。
- 右侧栏：跟着当前远程终端的系统监控、网络连接、进程管理、系统服务、Docker、历史命令和命令片段。
- SFTP：对标 WinSCP 的双栏文件浏览器，上传和下载都支持断点续传和传输队列。
- 端口转发：本地、远程和动态转发，断线后自动重连，可随 ShellRS 一起启动。
- 从堡垒机打开：像调用 Xshell、WinSCP 一样用 `ssh://`、`sftp://` 链接打开终端或 SFTP，不保存连接。
- 外部 CLI：`shellrs` 命令让 AI Agent 用已保存的主机执行命令、传输文件。
- 在线升级：在后台检查并下载新版本，下好后标题栏右上角提示，重启或退出时安装。

## [0.1.0-beta.9]

### 新增

- 堡垒机可以像调用 WinSCP 一样，用 `sftp://` 链接打开 ShellRS 的 SFTP。
- 从堡垒机打开时，左侧主机栏自动收起，终端或 SFTP 占满窗口。

## [0.1.0-beta.8]

### 修复

- 从堡垒机打开的连接登录后立即断开。

## [0.1.0-beta.7]

### 修复

- 连不上部分堡垒机：Apache SSHD 等不支持 curve25519、只能提供 2048 位 DH 组的 SSH 服务器，以前握手时会被断开。现在密钥交换和 OpenSSH 的默认一致，支持 ECDH（NIST 曲线），DH 组交换也接受 2048 位的组；OpenSSH 默认能连上的服务器，ShellRS 都能连上。
- 连接失败时写明具体原因，比如连接被拒绝、连接超时，或者和服务器没有共同的算法（列出服务器支持哪些），不再只有一句「无法建立 SSH 连接，请检查地址、端口和主机密钥」。
- Docker：同一个镜像打了多个标签时，每个标签单独一行，查看详情和删除都对应这一行的标签，删除只去掉这个标签。只有仓库名、没有标签的镜像显示为「仓库:<none>」，不再被当成「仓库:latest」。带仓库地址的镜像（如 `registry.example.com/app:1.0`）现在也能删除和查看详情。

## [0.1.0-beta.6]

### 新增

- 从堡垒机打开：JumpServer 等堡垒机可以像调用 Xshell 一样调用 ShellRS（`ShellRS ssh://用户@地址:端口`，或 `-url ssh://… -newtab 名称`），打开一个终端标签连过去。这是临时连接：不保存到主机列表，标签都关掉后就没了；链接里的密码只留在内存里。ShellRS 已经在运行时，链接交给它打开，不会再起一个。堡垒机里要填的程序：Windows 是安装目录里的 `shellrs.exe`（默认 `%LOCALAPPDATA%\Programs\ShellRS\shellrs.exe`），macOS 是 `/Applications/ShellRS.app/Contents/MacOS/shellrs`。
- 外部 CLI：`shellrs list` 也列出标签开着的临时连接（标为临时），Agent 可以用它执行命令、传输文件。
- 外部 CLI：Agent Skills 可以安装到 WorkBuddy。

### 改进

- 新版本下载好后，标题栏右上角的更新按钮改成绿色，更醒目。更新对话框不再列出更新说明，改为「查看更新内容」打开官网的更新日志，旁边是「重启并安装」。
- Docker：有多个容器的 compose 项目默认折叠，只有一个容器且在运行的项目默认展开。

## [0.1.0-beta.5]

### 新增

- 终端右侧栏：SSH 终端在前时，窗口最右边有一列工具按钮，点一个就在右侧打开，⌘⌥B（其他平台 Ctrl+Alt+B）显示或隐藏。工具都通过这个终端已有的 SSH 连接执行，不用再次登录：
  - **命令片段**：按分类保存常用命令，点一下输入到终端或直接执行。
  - **历史命令**：列出主机上 bash 的历史命令，可以搜索，点一下输入到终端或直接执行。
  - **Docker**：容器按 compose 项目分组，启动、停止、重启和查看日志；卷、镜像和网络可以查看详情和删除。
  - **系统服务**：systemd 服务的状态和日志，启动、停止、重启和开机启动。
  - **进程管理**：进程的内存和 CPU 占用，查看详情、结束进程。
  - **网络连接**：TCP、UDP 连接和监听端口，以及占用它们的进程。
  - **系统监控**：CPU、内存、网络和磁盘的实时状态。

  系统服务、进程管理、网络连接和系统监控只支持 Linux 主机。
- 主机右键菜单增加「复制 IP 地址」（地址是域名时叫「复制主机名」）。

### 改进

- 端口转发和凭据列表的提示和主机列表一样，显示在行的右侧。
- SFTP 框选的颜色和选中的文件一致。
- 应用图标留出更多边距。

### 注意

- 第一次启动会升级本地数据库（加入命令片段），升级前自动备份为 `shellrs.db.v13.bak`。升级后 0.1.0-beta.4 及更早的版本无法再打开这个数据库。

## [0.1.0-beta.4]

### 修复

- Windows：SFTP 本地面板的路径不再显示成 `\\?\C:\Users` 这样，而是平常的 `C:\Users`，传输队列的「来源」也一样。以前添加的本地书签如果带着 `\\?\`，删掉重新添加即可；升级前停在一半的上传不能接着续传，需要重新开始。

## [0.1.0-beta.3]

### 改进

- macOS：点窗口左上角的关闭按钮，现在会把 ShellRS 隐藏到后台，已打开的连接、SFTP 传输和端口转发照常运行；点 Dock 图标就能把窗口找回来，原来的标签都在。要退出请用 ⌘Q，或右键 Dock 图标选「退出」。以前关掉窗口后，ShellRS 留在 Dock 里却打不开窗口。
- 开始页没有连接记录时，去掉了一句重复的提示。

## [0.1.0-beta.2]

ShellRS 的第一个测试版本，只发到 Beta 渠道，用来验证安装和在线升级。之后的测试版会通过在线升级自动送达。

### 新增

- 主机与分组：持久保存，分组可以多层嵌套，支持搜索和拖动整理。
- 凭据：密码、密钥（本机文件、粘贴或生成新密钥）和 SSH Agent，多台主机可以共用一条凭据。
- 连接方式：直接连接、SSH 跳板或 HTTP / SOCKS5 代理。
- 终端：本地终端和多个 SSH 终端，支持查找、清屏和延迟显示。
- SFTP：对标 WinSCP 的双栏文件浏览器，上传和下载都支持断点续传和传输队列。
- 端口转发：本地、远程和动态转发，断线后自动重连，可随 ShellRS 一起启动。
- 外部 CLI：`shellrs` 命令让 AI Agent 用已保存的主机执行命令、传输文件。
- 在线升级：在后台检查并下载新版本，下好后标题栏右上角提示，重启或退出时安装。
