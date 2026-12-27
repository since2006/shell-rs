# 手机和平板的界面

ShellRS 手机和平板的界面。Android 和 iOS 用同一套：同样的颜色、字号、组件和位置，只有手势、文字输入这类跟系统走。先读这页，再看要用的组件。

这里是源头：两个 App 里的颜色、字号、间距、尺寸和图标都从这里生成，样子和行为照这里写。只管 App，电脑版的界面不受它影响。

- `tokens.json`：颜色（浅色、深色两套）、字号、间距、圆角、尺寸，每项写着用在哪。
- `icons/`：用到的图标，Lucide 1.43 的原文件（ISC，`LICENSE`）；`docker.svg` 取自 `assets/icons/brand`。
- [layout.md](layout.md)：手机和平板的布局，按窗口宽窄怎么变。
- [components.md](components.md)：每个组件是什么、长什么样、怎么用，和图标表。
- `generate.py`：把前两样写成两端的代码。

## 改样式

1. 改 `tokens.json`、`icons/` 或说明。
2. `python3 design/mobile/generate.py`，写出 shellrs-android 的 `design/Tokens.kt`、`design/Lucide.kt` 和 shellrs-ios 的 `ShellRS/Design/Tokens.swift`、`Lucide.swift`、`AccentColor`（两个仓库放在 shell-rs 旁边，或用 `SHELLRS_ANDROID_DIR`、`SHELLRS_IOS_DIR` 指定）。生成的文件不手改；`--check` 只检查是不是最新的。
3. 三个仓库各自提交。

组件是两端各自手写的：安卓在 `com.shellrs.android.design`，iOS 在 `ShellRS/Design`，名字和 components.md 里的一样。

## 三条原则

- **终端是主角。** 界面用中性灰，和终端连成一片；不加渐变、插画和装饰色。终端能多一行是一行。
- **一眼知道在哪。** Logo 里的青色光标跟在当前位置的名字后面，全局只有这一种「你在这里」。
- **机器的话用等宽字。** 地址、路径、命令、延迟、读数用 `mono`；人的话用 `sans`。

## 颜色

- 页面用 `bg`，外壳（标签栏、侧栏、工具栏）和卡片用 `chrome`，输入区用 `surface`，选中用 `selected`。层次靠这四级灰和 `line`，不靠阴影；只有浮着的（菜单、对话框、提示）用 `shadow-float`。
- `accent` 只做两件事：标出当前位置，标出主要操作。一屏最多一个 `accent` 底的按钮。
- `ok`、`warn`、`danger` 只表示状态，旁边一定有文字或图标。「正常」用 `ok`，不用 `accent`。圆环、圆点这类图形用 `ok-mark`、`warn-mark`、`danger-mark`，浅色下比文字那档鲜亮。
- 黄色只给文件夹（`folder`、`folder-line`），橙和蓝的箭头只给收发流量（`chart-in`、`chart-out`）。
- 两种外观都要成立：文字对它的底不低于 4.5:1，图标和控件的边不低于 3:1。
- 外观可选「跟随系统」「浅色」「深色」。Android 不跟壁纸取色。
- `brand-navy`、`brand-cream`、`brand-cyan` 只属于 Logo，界面里不用。

## 终端始终深色

- 终端、它的标题栏、附加键，和手机上从它下面拉出来的工具面板，在浅色外观下也用深色的一套值。
- 终端里弹出的登录、主机密钥对话框和标题的菜单也用深色。
- 平板上终端右边的工具栏是旁边的一栏，跟着外观走。
- `ansi-0` 到 `ansi-15` 是默认终端主题，同电脑版 ShellRS Dark，只给终端里的程序用，不拿来画界面。光标用 `accent`，和界面里标当前位置的 Cursor 是同一个。
- 终端的字是 `mono`，连字关掉：`!=`、`->` 按原样显示。

## 字

- `sans` 是系统字体，不打包；`mono` 是 JetBrains Mono，随 App 打包（OFL 许可，写进开源许可页）。两端用的是 2.304 的完整 TTF（Regular、Medium、Bold）。
- 只用列出来的字号，不临时加。标题 `t-page-title`（手机）、`t-pane-title`（平板），名称 `t-item`，说明 `t-note`，地址 `t-data`。
- 数字会变的地方（延迟、网速、百分比）用等宽数字，变的时候旁边不跟着动。
- 跟随系统的字号设置，放大到 200% 仍能用：行变高，值换到第二行，不截掉操作。

## 间距和圆角

- 间距只取 `space-*`。手机页面左右 `space-16`，平板详情 `space-32`。
- 圆角越大的东西越大：键帽 `radius-sm`，按钮和行 `radius-md`，卡片 `radius-lg`，对话框 `radius-xl`。

## 图标

- 全部用 Lucide，同电脑版；Docker 用它自己的标。不用 emoji，不混 SF Symbols 或 Material 图标。
- 线条 1.75，选中时 2。大小 `size-icon`，标题栏和标签栏 `size-icon-lg`。颜色跟旁边的文字。
- 只有三样是实心的：文件夹、主机标记、发送按钮。
- 主机标记沿用两端已有的系统图标和品牌色，见 [HostMark](components.md#hostmark)。

## 用字

- 简体中文是源语言，同时写英文。保存的一项叫「主机」（台），不叫会话、服务器；IP 或域名叫「地址」。
- 按钮写结果：「连接」「信任并连接」「删除」。不写「确定」「提交」「请」。
- 说明短，一句说完：「已打开的终端不受影响。」「信任后下次不再询问。」
- 出错先说怎么了，再说怎么办。服务器的原话另起一行，用 `t-code`。
- 提问的标题带上名称：「删除主机「API · 生产」？」。还会再问一次的操作后面加「…」。
- 英文句首大写，其余小写：New host、Delete group。

## 触摸和无障碍

- 能点的至少 `size-touch`；Android 可点范围补到 48。相邻的危险操作隔开。
- 每个图标按钮都有名称；选中、开关、展开的状态要报给 TalkBack 和 VoiceOver，不只画出来。
- 外接键盘和手柄焦点用 2 宽的 `accent` 描边，离控件 2。
- 长按里的操作，在「更多」或详情里也能找到。

## 动效

- 按下和选中 120 毫秒，面板、侧栏、对话框 240 毫秒，都是先快后慢；圆环读数 500 毫秒。
- 手机上一层层进入的页面用系统的转场和返回手势。
- 减少动态效果打开时直接到位，转圈停住、文字还在。

## 仍用系统的

返回手势、滚动回弹、文字选择和输入法、分享、选文件和照片、相机扫码、权限询问、生物识别、通知。这些不重画，只把颜色交给它们。
