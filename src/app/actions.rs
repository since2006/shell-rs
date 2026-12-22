//! Every user command, so toolbar buttons, menus and key bindings dispatch
//! the same action and cannot disagree.

use std::path::PathBuf;

use gpui_kit::component::Icon;
use gpui_kit::*;
use shellrs_sync::DeviceId;

use super::{CatalogIcon, DOCKER_ICON};
use crate::i18n::t;
use crate::{
    cli::AgentKind,
    docker::{ContainerCommand, ContainerSubject, DockerObject},
    editor::EditorId,
    explorer::{ExplorerId, FileSizeFormat, PaneSide},
    host::{
        AiProviderId, CredentialId, ForwardId, GroupId, HostId, HostNode, NodeDrop,
        SavedTerminalId, SnippetCategoryId, SnippetDrop, SnippetId, SnippetNode, TerminalDrop,
        TerminalGroupId, TerminalNode,
    },
    kubernetes::KubernetesCommand,
    monitor::MonitorDetail,
    network::ProxyMode,
    processes::ProcessSort,
    services::ServiceCommand,
    settings::{AssistantApproval, AssistantRunIn, StatusGroupFilter, StatusView},
    status::{ContainerOrder, ProcessOrder, StatusRing},
    terminal::{LocalTerminalId, RemoteTerminalId},
};

gpui_kit::actions!(
    shellrs,
    [
        /// Open the new-host dialog for a host at the root of the tree.
        NewHost,
        /// Open the 临时连接 dialog: connect to a host without saving it.
        NewTemporaryConnection,
        /// Open 快速连接: search the saved hosts and connect to one or
        /// several.
        QuickConnect,
        /// Open the new-group dialog for a top-level group.
        NewGroup,
        /// Open the import dialog for the hosts `~/.ssh/config` names.
        ImportSshConfig,
        /// Open the import dialog for the hosts `~/.ssh/known_hosts` names.
        ImportKnownHosts,
        /// Open the import dialog for Tabby's profiles.
        ImportTabby,
        /// Open the import dialog for Xshell's sessions.
        ImportXshell,
        /// Open the import dialog for MobaXterm's sessions.
        ImportMobaXterm,
        /// Open the import dialog for SecureCRT's sessions.
        ImportSecureCrt,
        /// Open the import dialog for an electerm export's bookmarks.
        ImportElecterm,
        /// Save every saved SSH host as an OpenSSH config file.
        ExportSshConfig,
        /// Open a new local login-shell terminal.
        NewLocalTerminal,
        /// Start 命令广播, which turns terminal tab marks into checkboxes,
        /// or end it.
        ToggleTerminalBroadcast,
        /// Show or hide 撰写窗格, the compose pane below the terminals.
        ToggleComposePane,
        /// Run what 撰写窗格 holds in the terminal in front, or in every
        /// terminal of 命令广播.
        SendCompose,
        /// Send Ctrl+C where 撰写窗格 sends.
        SendComposeInterrupt,
        /// Whether typing in one terminal of 命令广播 goes to the others too.
        ToggleBroadcastKeys,
        /// Copy the active terminal selection.
        CopyTerminal,
        /// Paste the clipboard into the active terminal.
        PasteTerminal,
        /// Select all of the active terminal's text, the scrollback with it.
        SelectAllTerminal,
        /// Open the active terminal's find bar, or select its query again.
        FindInTerminal,
        /// Focus the next match down (newer output) in the active terminal.
        FindNextInTerminal,
        /// Focus the next match up (older output) in the active terminal.
        FindPreviousInTerminal,
        /// Close the active terminal's find bar and its highlights.
        DismissTerminalFind,
        /// Close the 查找文件 window it is pressed in.
        CloseFindFiles,
        /// 复制结果 in the 查找文件 window: every result's path.
        CopyFindResults,
        /// Clear the active terminal's screen and scrollback, keeping the
        /// prompt line.
        ClearTerminal,
        /// A page up the active terminal's scrollback, or the key for the
        /// program in a full-screen one.
        ScrollTerminalPageUp,
        /// A page down the active terminal's scrollback, as
        /// `ScrollTerminalPageUp`.
        ScrollTerminalPageDown,
        /// 录制当前终端…: choose the file for a recording of the active
        /// terminal, and start it.
        RecordTerminal,
        /// 停止录制当前终端: the active terminal's recording ends, its file
        /// whole.
        StopRecordingTerminal,
        /// 用 XMODEM 发送…: choose a file for the XMODEM receiver the
        /// active terminal's other end runs, and send it (issue #108).
        SendWithXmodem,
        /// 用 YMODEM 发送…: choose files for the YMODEM receiver the active
        /// terminal's other end runs, and send them.
        SendWithYmodem,
        /// 用 XMODEM 接收…: choose the file for what the XMODEM sender the
        /// active terminal's other end runs sends, and receive it.
        ReceiveWithXmodem,
        /// 用 YMODEM 接收…: choose the folder for what the YMODEM sender the
        /// active terminal's other end runs sends, and receive it.
        ReceiveWithYmodem,
        /// 复制会话 for the remote terminal in front, from the keyboard.
        DuplicateFrontTerminal,
        /// 打开 SFTP on the host of the SSH terminal in front.
        OpenFrontTerminalSftp,
        /// 重新连接 the remote terminal in front, connected or not.
        ReconnectFrontTerminal,
        /// Turn 同步浏览 on or off in the SFTP tab in front, from the
        /// keyboard.
        ToggleFrontSyncBrowsing,
        /// Show or hide the left dock, whichever list it is showing.
        ToggleHostPanel,
        /// Show or hide the right sidebar, whichever tool it is showing.
        ToggleToolSidebar,
        /// Fill the screen with the window, as double-clicking its title
        /// bar does.
        MaximizeWindow,
        /// Put a maximized window back to its size before.
        RestoreWindow,
        /// 显示或隐藏 ShellRS: bring it in front of other apps, or put it
        /// away when it already is. The system tells of its key
        /// (`system_hotkey`), not the keymap.
        ShowOrHideApp,
        /// Restore the main window, including from the notification area.
        ShowApp,
        /// 关于 ShellRS in the macOS menu bar: the system's about panel.
        AboutApp,
        /// 隐藏 ShellRS, ⌘H on macOS: away until the Dock icon or ⌘Tab
        /// brings it back.
        HideApp,
        /// 隐藏其他, ⌥⌘H on macOS: hide every other app.
        HideOtherApps,
        /// 全部显示 in the macOS menu bar: show the apps that were hidden.
        ShowAllApps,
        /// Minimize the window in front, ⌘M on macOS.
        MinimizeWindow,
        /// 缩放 in the macOS menu bar: fill the screen with the window in
        /// front, or put it back to its size before.
        ZoomWindow,
        /// Read the network connections of the SSH terminal's host again.
        RefreshConnections,
        /// Read the processes of the SSH terminal's host again.
        RefreshProcesses,
        /// Read the services of the SSH terminal's host again.
        RefreshServices,
        /// Read the Docker of the SSH terminal's host again.
        RefreshDocker,
        /// Read the command history of the SSH terminal's host again.
        RefreshHistory,
        /// Read the GPUs and NPUs of the SSH terminal's host again, and go
        /// on reading them after a failure stopped it.
        RefreshGpu,
        /// 应用 › 网络: open 代理服务器.
        EditProxyServer,
        /// AI 助手: open 新建模型服务.
        NewAiProvider,
        /// AI 助手: open 设置 › AI 助手, where it is set up and turned on.
        OpenAssistantSettings,
        /// AI 助手: send what the panel's composer holds.
        SendAssistantMessage,
        /// AI 助手: stop the turn going on and the commands it runs.
        StopAssistant,
        /// AI 助手: go on after a limit stopped the turn.
        ContinueAssistant,
        /// AI 助手: start a new conversation beside the terminal in front.
        NewAssistantConversation,
        /// Ask first, then delete every conversation of AI 助手.
        DeleteAllAssistantConversations,
        /// 全部展开 in GPU/NPU, or 全部收起 when every device is unfolded.
        ToggleAllGpuDevices,
        /// Read the tmux sessions of the SSH terminal's host again.
        RefreshTmux,
        /// Open the dialog that names a new tmux session, then start it in
        /// the SSH terminal in front.
        NewTmuxSession,
        /// Detach the SSH terminal in front from its tmux session, leaving
        /// the session running.
        DetachTmux,
        /// Open the new-snippet dialog, for a snippet at the top, in no
        /// category.
        NewSnippet,
        /// Open the new-category dialog of 命令片段, for a category at the
        /// top.
        NewSnippetCategory,
        /// Open the new-group dialog of 项目.
        NewTerminalGroup,
        /// Show the host list in the left dock, or hide the dock when the
        /// host list is what it shows (issue #170).
        ToggleHostList,
        /// Show the port-forwarding list in the left dock, or hide the dock
        /// when that list is what it shows.
        ToggleForwardList,
        /// Open the new-forward dialog.
        NewForward,
        /// Start the forward selected in the forward list, or stop it if it
        /// is running.
        ToggleSelectedForward,
        /// Move the forward list's selection to the row above.
        SelectPreviousForward,
        /// Move the forward list's selection to the row below.
        SelectNextForward,
        /// Show the credential list in the left dock, or hide the dock when
        /// that list is what it shows.
        ToggleCredentialList,
        /// Open the new-credential dialog.
        NewCredential,
        /// Open the new-credential dialog at a key it generates.
        GenerateCredentialKey,
        /// Open the edit dialog of the credential selected in the credential
        /// list.
        EditSelectedCredential,
        /// Move the credential list's selection to the row above.
        SelectPreviousCredential,
        /// Move the credential list's selection to the row below.
        SelectNextCredential,
        /// Switch between the light and dark theme.
        ToggleTheme,
        /// Connect the host selected in the focused host list.
        ConnectSelected,
        /// Show or hide 主机详情 in the host tree: each host's address and
        /// notes under its name.
        ToggleHostDetails,
        /// Move the host tree's selection to the row above, the last row
        /// above the first.
        SelectPreviousHostRow,
        /// Move the host tree's selection to the row below, the first row
        /// below the last.
        SelectNextHostRow,
        /// Fold away the group selected in the host tree.
        CollapseSelectedGroup,
        /// Unfold the group selected in the host tree.
        ExpandSelectedGroup,
        /// Expand every group in the host tree.
        ExpandAllGroups,
        /// Collapse every group in the host tree.
        CollapseAllGroups,
        /// Close the center tab displayed most recently (the one ⌘W acts on).
        CloseActiveTab,
        /// Show the tab after the current one in its group, the first after
        /// the last.
        NextTab,
        /// Show the tab before the current one in its group, the last before
        /// the first.
        PreviousTab,
        /// Open the settings tab, or bring it forward if it is already open.
        OpenSettings,
        /// Open 状态, or bring it forward if it is already open: a card for
        /// each host chosen to be watched (issue #220).
        OpenStatus,
        /// Close 状态; its connections end.
        CloseStatus,
        /// 状态: open 选择主机, where the hosts it shows are picked.
        ChooseStatusHosts,
        /// 状态: back from a host's details to the cards.
        CloseStatusDetails,
        /// 状态: from a host's details to the previous host's, as the cards
        /// are ordered under the tab chosen.
        ShowPreviousStatusHost,
        /// 状态: from a host's details to the next host's.
        ShowNextStatusHost,
        /// Set the application password.
        EnableAppLock,
        /// Change the application password after verifying the current one.
        ChangeAppLockPassword,
        /// Disable the application password after verifying it.
        DisableAppLock,
        /// Hide the workspace until the application password is entered.
        LockApp,
        /// Close the settings tab.
        CloseSettings,
        /// Increase the application base font (interface zoom).
        ZoomIn,
        /// Decrease the application base font (interface zoom).
        ZoomOut,
        /// Reset the application base font.
        ZoomReset,
        /// Make the terminals' text one size larger (设置 › 终端 › 字号).
        ZoomTerminalIn,
        /// Make the terminals' text one size smaller.
        ZoomTerminalOut,
        /// Put the terminals' text back to its default size.
        ZoomTerminalReset,
        /// Quit the application.
        Quit,
        /// Show the previewed image larger, by one step.
        ZoomPreviewIn,
        /// Show the previewed image smaller, by one step.
        ZoomPreviewOut,
        /// Fit the previewed image into its frame.
        FitPreview,
        /// Show the previewed image at its own size (100%).
        ActualSizePreview,
        /// Put the `shellrs` command on the PATH.
        InstallCliCommand,
        /// Take the `shellrs` command off the PATH.
        RemoveCliCommand,
        /// Look again at what of the external CLI is installed.
        RefreshCliIntegration,
        /// Copy the agent skill's text to the clipboard.
        CopyAgentSkill,
        /// Look for a newer ShellRS now.
        CheckForUpdates,
        /// Download the newer ShellRS that was found.
        DownloadUpdate,
        /// Show the newer ShellRS: restarting into it, and where to read
        /// what changed.
        ShowUpdate,
        /// Restart into the downloaded ShellRS.
        RestartToUpdate,
        /// Open the page to download ShellRS by hand.
        OpenDownloadPage,
        /// Open the website's changelog.
        OpenChangelog,
        /// Open the ShellRS website.
        OpenWebsite,
        /// 开启同步 › 选择文件夹…: pick the folder to sync through, then make
        /// sync there or join it.
        SetUpSync,
        /// 开启同步 › 连接 WebDAV…: name the server and the login, then make
        /// sync there or join it.
        SetUpWebDavSync,
        /// 开启同步 › 连接 S3…: name the bucket and its keys, then make sync
        /// there or join it.
        SetUpS3Sync,
        /// 开启同步 › 输入配置码…: paste the setup code another device shows
        /// and type the sync password, then join the sync it is of.
        SetUpSyncWithCode,
        /// Open 同步配置码: this sync's setup code, as a QR code and as text
        /// to copy, for another device to join with.
        ShowSyncSetupCode,
        /// Sign in anew to the WebDAV server or bucket sync goes through.
        ChangeSyncLogin,
        /// Run a round of sync now.
        SyncNow,
        /// Open what sync waits for the user to settle: a password, a
        /// reset, deletions to agree to.
        ReviewSync,
        /// Open 更换同步密码, which changes the data key too.
        ChangeSyncPassword,
        /// Open 关闭同步.
        TurnOffSync,
    ]
);

/// One model of a model service: the service by its public id, and the
/// model by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiModelChoice {
    pub provider: String,
    pub model: String,
}

/// Commands that carry the id of what they act on.
macro_rules! id_actions {
    ($($(#[$doc:meta])* $name:ident($id:ty);)*) => {
        $(
            $(#[$doc])*
            #[derive(Action, Clone, PartialEq, Eq)]
            #[action(namespace = shellrs, no_json)]
            pub struct $name(pub $id);
        )*
    };
}

id_actions! {
    /// Open the edit dialog of a model service.
    EditAiProvider(AiProviderId);
    /// Ask first, then delete a model service and its key.
    DeleteAiProvider(AiProviderId);
    /// Make a model the one new conversations use.
    SetDefaultAiModel(AiModelChoice);
    /// Use a model in the conversation in front.
    UseAiModel(AiModelChoice);
    /// 应用 › 网络 › 代理; 手动设置 asks for the server first when there is
    /// none.
    SetProxyMode(ProxyMode);
    /// 批准方式 in the settings; asks first before full access.
    SetAssistantApproval(AssistantApproval);
    /// 批准方式 of the conversation in front; asks first before full access.
    SetConversationApproval(AssistantApproval);
    /// 执行方式 of the conversation in front.
    SetConversationRunIn(AssistantRunIn);
    /// Open a saved conversation, by its public id, beside the terminal in
    /// front.
    OpenAssistantConversation(String);
    /// Ask first, then delete a saved conversation, by its public id.
    DeleteAssistantConversation(String);
    /// Turn a call down.
    DenyAssistantCall(String);
    /// Put a command the assistant asks to run into the terminal instead.
    InsertAssistantCall(String);
    /// Show or hide what a call read or printed.
    ToggleAssistantCallDetails(String);
    /// Ask first, then open a link of the assistant's answer.
    OpenAssistantLink(String);
    /// Copy text of the assistant's conversation: what is selected in it,
    /// a message or a command.
    CopyAssistantText(String);
    /// Open a new terminal connection for a host.
    ConnectHost(HostId);
    /// Open a new SFTP tab for a host, like a new terminal connection.
    OpenExplorer(HostId);
    /// Open the edit-host dialog for a host.
    EditHost(HostId);
    /// 在主机列表中定位: show the host list with a host's row selected,
    /// the groups above it unfolded (issue #135).
    RevealHost(HostId);
    /// Duplicate a host in the same group.
    DuplicateHost(HostId);
    /// Ask for confirmation, then delete a host.
    DeleteHost(HostId);
    /// Copy a host's address (an IP address or a host name) to the
    /// clipboard.
    CopyHostAddress(HostId);
    /// Copy a host's public id to the clipboard, for another tool to
    /// name the machine by.
    CopyHostId(HostId);

    /// Open a terminal connection for each of several hosts; many are
    /// asked about first.
    ConnectHosts(Vec<HostId>);
    /// Copy several hosts' addresses to the clipboard, one a line.
    CopyHostAddresses(Vec<HostId>);
    /// Copy several hosts' public ids to the clipboard, one a line.
    CopyHostIds(Vec<HostId>);
    /// Ask once, then delete several hosts.
    DeleteHosts(Vec<HostId>);
    /// 在状态页显示: put hosts on 状态, and open it.
    ShowHostsOnStatus(Vec<HostId>);
    /// 不在状态页显示: take hosts off 状态.
    RemoveHostsFromStatus(Vec<HostId>);

    /// 状态: show a host's details in place of the cards.
    ShowStatusDetails(HostId);
    /// 状态: show a host's details at its GPUs or NPUs.
    ShowStatusGpu(HostId);
    /// 状态: show a host's details at its Docker containers.
    ShowStatusContainers(HostId);
    /// 状态: open the question logging in to a host asks, a host key to
    /// trust or a password, which its card only tells of.
    AnswerStatusPrompt(HostId);
    /// 状态: connect to a host again, after it failed or a question was
    /// put away.
    ReconnectStatusHost(HostId);
    /// 状态's 打开终端: a terminal of the host, logging in with what its
    /// card's connection was typed.
    OpenTerminalFromStatus(HostId);
    /// 状态's 打开 SFTP, logging in as 打开终端 does.
    OpenSftpFromStatus(HostId);
    /// 状态: turn a ring of every card to its other side, CPU to load,
    /// memory to swap, disk space to how busy the disks are, or back.
    FlipStatusRing(StatusRing);
    /// 状态: sort a host's processes by their CPU or their memory.
    SortStatusProcesses(ProcessOrder);
    /// 状态: sort a host's containers by their CPU or their memory.
    SortStatusContainers(ContainerOrder);
    /// 状态: show every host's cards, or one top-level group's.
    FilterStatusHosts(StatusGroupFilter);
    /// 状态: lay the hosts out as cards in one grid, as cards under their
    /// groups, or as a table.
    SetStatusView(StatusView);

    /// Open a terminal connection for every host in this group's subtree.
    ConnectGroup(GroupId);
    /// Open the new-host dialog with this group pre-selected.
    NewHostInGroup(GroupId);
    /// Open the new-group dialog for a group nested inside this one.
    NewChildGroup(GroupId);
    /// Open the rename-group dialog.
    RenameGroup(GroupId);
    /// Ask for confirmation, then delete a group with everything inside it.
    DeleteGroup(GroupId);
    /// Save the SSH hosts in a group and the groups inside it as an
    /// OpenSSH config file.
    ExportGroupSshConfig(GroupId);

    /// Close one remote terminal connection and its tab.
    CloseTerminal(RemoteTerminalId);
    /// Space in a remote terminal whose connection ended: close its tab,
    /// which 关闭标签前确认 does not ask about.
    CloseEndedTerminal(RemoteTerminalId);
    /// Reconnect one remote terminal using the host's latest settings.
    ReconnectTerminal(RemoteTerminalId);
    /// Disconnect one remote terminal, keeping its tab to reconnect from.
    DisconnectTerminal(RemoteTerminalId);
    /// Open the dialog that gives one remote terminal tab its own title.
    RenameTerminal(RemoteTerminalId);
    /// Copy an open terminal's connection, tab title and working directory.
    DuplicateTerminal(RemoteTerminalId);
    /// 打开 SFTP from a terminal tab: a new SFTP tab for its host, which
    /// logs in with what the terminal was typed and kept rather than ask
    /// again (issue #156).
    OpenSftpFromTerminal(RemoteTerminalId);
    /// Hold a serial host's line in the break condition for a moment.
    SendBreak(RemoteTerminalId);
    /// 允许旧算法 for a remote terminal's host, whose server has nothing
    /// newer (issue #4), and connect the terminal again.
    AllowLegacyAlgorithms(RemoteTerminalId);

    /// Close a local terminal tab and terminate its child process.
    CloseLocalTerminal(LocalTerminalId);
    /// Restart a local terminal with a fresh emulator and PTY.
    RestartLocalTerminal(LocalTerminalId);
    /// Rename a local terminal tab: a terminal of 项目 by its name there,
    /// a plain one by a title of its own for as long as the tab is open.
    RenameLocalTerminal(LocalTerminalId);

    /// Close one SFTP tab.
    CloseExplorer(ExplorerId);
    /// 打开 SFTP from an SFTP tab: another one for its host, which logs in
    /// with what this one was typed and kept (issue #156).
    OpenSftpFromExplorer(ExplorerId);
    /// 允许旧算法 for an SFTP tab's host, whose server has nothing newer
    /// (issue #4), and open the tab again in its place.
    AllowLegacyAlgorithmsInExplorer(ExplorerId);

    /// Close one editor tab, asking first when it has unsaved changes.
    CloseEditor(EditorId);
    /// Open the dialog that gives one SFTP tab its own title.
    RenameExplorer(ExplorerId);

    /// Make sync in this folder, or join the sync there: what the folder
    /// picker of 开启同步… chose.
    SetUpSyncIn(PathBuf);
    /// Ask first, then take a device out of sync: its file in the folder
    /// goes.
    RemoveSyncDevice(DeviceId);

    /// Install (or update) the agent skill for one agent.
    InstallAgentSkill(AgentKind);
    /// Remove the agent skill of one agent.
    RemoveAgentSkill(AgentKind);

    /// Show the SFTP 大小 column in another format, from its title's menu.
    SetFileSizeFormat(FileSizeFormat);
    /// Show the dot files of one side of the SFTP tabs, or stop showing
    /// them: that side of every tab, kept in the settings.
    ToggleHiddenFiles(PaneSide);
    /// Show the tab at a position, from 1, in the current tab's group; 9 is
    /// the last, as in browsers.
    SwitchToTab(usize);
    /// Show one center tab, in whichever group holds it: an item of the
    /// list of tabs that do not fit their tab bar (#210).
    ShowTab(CenterTab);
    /// Open 连接日志 of a remote terminal's or SFTP tab: what its
    /// connections told on their way (issue #212).
    ShowConnectionLog(CenterTab);

    /// Show a tool in the right sidebar, or hide the sidebar if it is
    /// already showing that tool.
    ToggleTool(ToolKind);
    /// Browse Kubernetes resources and logs on the SSH host.
    KubernetesAction(KubernetesCommand);
    /// 目录跟随 in a terminal's 文件: follow the terminal's folder, or stop.
    ToggleDirectoryFollow(ExplorerId);
    /// 自动配置 in 「启用目录跟随？」: set the terminal's shell up to report
    /// its folder.
    InstallDirectoryFollow(RemoteTerminalId);
    /// Unfold a part of the system monitor, or fold it away again.
    ToggleMonitorDetail(MonitorDetail);
    /// Unfold a device of GPU/NPU to its details, or fold them away again,
    /// by its key.
    ToggleGpuDevice(String);
    /// Attach the SSH terminal in front to a tmux session of its host, by
    /// the session's id.
    AttachTmuxSession(String);
    /// Open the dialog that renames a tmux session, by its id.
    RenameTmuxSession(String);
    /// Ask, then end a tmux session and the programs in it, by its id.
    KillTmuxSession(String);
    /// Sort the process list by memory or CPU, the most first; by the same
    /// again, the other way.
    SortProcesses(ProcessSort);
    /// Open the details of a process of the host of the SSH terminal in
    /// front, by its PID.
    ShowProcess(u32);
    /// Open the details of a service of the host of the SSH terminal in
    /// front, by its name.
    ShowService(String);
    /// Fold a compose project of the Docker tool away, or unfold it, by
    /// its name.
    ToggleDockerProject(String);
    /// Copy a command of 历史命令 or 命令片段 to the clipboard.
    CopyCommand(String);
    /// Read this one of its history files (`~/.zhistory`) in 历史命令 of
    /// the host of the SSH terminal the right sidebar works on, from now
    /// on: the host keeps it.
    ChooseHistoryFile(String);
    /// Open the new-snippet dialog with this category picked.
    NewSnippetIn(SnippetCategoryId);
    /// Open the edit-snippet dialog.
    EditSnippet(SnippetId);
    /// Ask for confirmation, then delete a snippet.
    DeleteSnippet(SnippetId);
    /// Send a snippet where 撰写窗格 sends: the terminal in front, or every
    /// terminal of 命令广播.
    SendComposeSnippet(SnippetId);
    /// Open the new-category dialog of 命令片段, for a category in this
    /// one.
    NewSnippetSubcategory(SnippetCategoryId);
    /// Open the rename dialog of a snippet category, which can also move
    /// it into another.
    RenameSnippetCategory(SnippetCategoryId);
    /// Ask for confirmation, then delete a snippet category with the
    /// categories inside it and every snippet in them.
    DeleteSnippetCategory(SnippetCategoryId);
    /// Fold a category of 命令片段 away, or unfold it.
    ToggleSnippetCategory(SnippetCategoryId);

    /// Open a new local terminal that runs this shell, written as the
    /// settings hold one, whatever the settings name.
    NewLocalTerminalWith(String);
    /// Keep a new local terminal in 项目, in a group or at the top, and
    /// open it.
    NewSavedTerminal(Option<TerminalGroupId>);
    /// Hide a group's terminals in 项目, or show them again.
    ToggleTerminalGroup(TerminalGroupId);
    /// Open the rename dialog of a group of 项目.
    RenameTerminalGroup(TerminalGroupId);
    /// Ask for confirmation, then delete a group of 项目 with its
    /// terminals; their open tabs stay.
    DeleteTerminalGroup(TerminalGroupId);
    /// Bring a saved terminal's tab to the front, or open it in the folder
    /// it was last in.
    OpenSavedTerminal(SavedTerminalId);
    /// Close a saved terminal's tab; it stays in 项目.
    CloseSavedTerminal(SavedTerminalId);
    /// Open the rename dialog of a saved terminal.
    RenameSavedTerminal(SavedTerminalId);
    /// Ask for confirmation, then delete a saved terminal; its open tab
    /// stays.
    DeleteSavedTerminal(SavedTerminalId);

    /// Start a port forward over a connection of its own.
    StartForward(ForwardId);
    /// Stop a running port forward and log out its connection.
    StopForward(ForwardId);
    /// Open the edit-forward dialog.
    EditForward(ForwardId);
    /// Ask for confirmation, then delete a port-forwarding rule.
    DeleteForward(ForwardId);

    /// Open the edit-credential dialog.
    EditCredential(CredentialId);
    /// Copy the public half of a key credential's key, for a server's
    /// `authorized_keys`.
    CopyCredentialPublicKey(CredentialId);
    /// Ask for confirmation, then delete a credential. The hosts using it
    /// go back to logging in on their own.
    DeleteCredential(CredentialId);
}

/// Open what a promotion on the start page links to, in the browser.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct OpenPromotion {
    pub url: SharedString,
}

/// Move a host-tree row by dropping it beside a peer or into a group.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct MoveHostNode {
    pub source: HostNode,
    pub destination: NodeDrop,
}

/// A row of 命令片段 dropped where it goes: a category beside another or
/// into one, a snippet beside another or into a category.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct MoveSnippetNode {
    pub source: SnippetNode,
    pub destination: SnippetDrop,
}

/// A row of 项目 dropped where it goes: a group among the groups, a
/// terminal among a group's terminals.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct MoveTerminalNode {
    pub source: TerminalNode,
    pub destination: TerminalDrop,
}

/// Ask for confirmation, then end a process of the host of the SSH terminal
/// in front: with SIGTERM, or with `force` SIGKILL.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct EndProcess {
    pub pid: u32,
    pub force: bool,
}

/// Run a call the assistant asks about; with `remember`, the same call is
/// not asked about again in the conversation.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct RunAssistantCall {
    pub id: String,
    pub remember: bool,
}

/// Start, stop or restart a service of the host of the SSH terminal in
/// front, or enable or disable it at boot; asks first before stopping or
/// restarting it.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct ControlService {
    pub name: String,
    pub command: ServiceCommand,
}

/// Start, stop or restart containers of the host of the SSH terminal in
/// front: one, or a compose project's all; asks first before stopping or
/// restarting them.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct ControlContainers {
    /// What they are, for the question and the notification: 「容器“web”」,
    /// 「项目“php-56”」.
    pub subject: ContainerSubject,
    pub ids: Vec<String>,
    pub command: ContainerCommand,
}

/// Open the details of a container, an image, a volume or a network of the
/// host of the SSH terminal in front.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct ShowDockerObject {
    pub object: DockerObject,
    /// What Docker knows it by: the ID, or a volume's name.
    pub id: String,
}

/// Ask, then remove a container, an image, a volume or a network of the
/// host of the SSH terminal in front.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct RemoveDockerObject {
    pub object: DockerObject,
    /// What Docker knows it by: the ID, or a volume's name.
    pub id: String,
    pub name: String,
}

/// Put a command on the input line of the terminal the right sidebar goes
/// with, an SSH terminal or a local one, in place of what is typed there,
/// and with `run` run it.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct EnterCommand {
    pub command: String,
    pub run: bool,
}

/// One tab of the center area, by the identity of what it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CenterTab {
    Terminal(RemoteTerminalId),
    Explorer(ExplorerId),
    LocalTerminal(LocalTerminalId),
    /// There is at most one settings tab.
    Settings,
    Editor(EditorId),
    /// 状态; there is at most one.
    Status,
}

/// Select one connected terminal for interactive input broadcast.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct SetBroadcastTarget {
    tab: CenterTab,
    selected: bool,
}

impl SetBroadcastTarget {
    pub fn new(tab: CenterTab, selected: bool) -> Self {
        Self { tab, selected }
    }

    pub fn tab(&self) -> CenterTab {
        self.tab
    }

    pub fn is_selected(&self) -> bool {
        self.selected
    }
}

/// A tool of the right sidebar, in the order of the switch beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToolKind {
    #[default]
    Snippets,
    History,
    Files,
    /// AI 助手, beside SSH terminals.
    Assistant,
    Tmux,
    Docker,
    Kubernetes,
    Services,
    Processes,
    Connections,
    Monitor,
    Gpu,
    /// 项目, the one tool of local terminals.
    Projects,
}

impl ToolKind {
    pub const ALL: [ToolKind; 13] = [
        ToolKind::Snippets,
        ToolKind::History,
        ToolKind::Files,
        ToolKind::Assistant,
        ToolKind::Tmux,
        ToolKind::Docker,
        ToolKind::Kubernetes,
        ToolKind::Services,
        ToolKind::Processes,
        ToolKind::Connections,
        ToolKind::Monitor,
        ToolKind::Gpu,
        ToolKind::Projects,
    ];

    /// What `settings.json` calls the tool in 侧栏功能, and the database
    /// in a host's `sidebar_tool`. Never changed once released: a renamed
    /// key would bring a hidden tool back, and lose the tool a host keeps.
    pub fn key(self) -> &'static str {
        match self {
            ToolKind::Snippets => "snippets",
            ToolKind::History => "history",
            ToolKind::Files => "files",
            ToolKind::Assistant => "assistant",
            ToolKind::Tmux => "tmux",
            ToolKind::Docker => "docker",
            ToolKind::Kubernetes => "kubernetes",
            ToolKind::Services => "services",
            ToolKind::Processes => "processes",
            ToolKind::Connections => "connections",
            ToolKind::Monitor => "monitor",
            ToolKind::Gpu => "gpu",
            ToolKind::Projects => "projects",
        }
    }

    /// The tool `key` names; none for a key no tool has.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.key() == key)
    }

    /// Whether the sidebar offers the tool until the user says otherwise.
    /// Not GPU/NPU or Kubernetes: most hosts have neither accelerators nor
    /// kubectl.
    pub fn shown_by_default(self) -> bool {
        !matches!(self, ToolKind::Gpu | ToolKind::Kubernetes)
    }

    pub fn label(self) -> SharedString {
        match self {
            ToolKind::Snippets => t!("tools.kind.snippets"),
            ToolKind::History => t!("tools.kind.history"),
            ToolKind::Files => t!("tools.kind.files"),
            ToolKind::Assistant => t!("tools.kind.assistant"),
            ToolKind::Tmux => "tmux".into(),
            ToolKind::Docker => "Docker".into(),
            ToolKind::Kubernetes => "Kubernetes".into(),
            ToolKind::Services => t!("tools.kind.services"),
            ToolKind::Processes => t!("tools.kind.processes"),
            ToolKind::Connections => t!("tools.kind.connections"),
            ToolKind::Monitor => t!("tools.kind.monitor"),
            ToolKind::Gpu => "GPU/NPU".into(),
            ToolKind::Projects => t!("tools.kind.projects"),
        }
    }

    /// Lucide glyphs, but for Docker, which goes by its whale: a box said
    /// nothing about Docker.
    pub fn icon(self) -> Icon {
        Icon::default().path(self.icon_path())
    }

    /// Where [`Self::icon`] is in the app's assets.
    pub fn icon_path(self) -> SharedString {
        match self {
            ToolKind::Snippets => CatalogIcon::CodeXml,
            ToolKind::History => CatalogIcon::RotateCcwClock,
            // Not the SFTP button's folder tree, which opens a tab.
            ToolKind::Files => CatalogIcon::Folder,
            ToolKind::Assistant => CatalogIcon::BotMessageSquare,
            ToolKind::Tmux => CatalogIcon::Layers,
            ToolKind::Docker => return DOCKER_ICON.into(),
            ToolKind::Kubernetes => CatalogIcon::ShipWheel,
            ToolKind::Services => CatalogIcon::ServerCog,
            ToolKind::Processes => CatalogIcon::ListFilter,
            ToolKind::Connections => CatalogIcon::Network,
            ToolKind::Monitor => CatalogIcon::Activity,
            ToolKind::Gpu => CatalogIcon::Gpu,
            ToolKind::Projects => CatalogIcon::FolderCode,
        }
        .path()
    }
}

/// Which tabs of a tab bar a batch close takes, relative to one tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseScope {
    Left,
    Right,
    Others,
    All,
}

impl CloseScope {
    /// The indexes to close in a bar of `len` tabs, relative to the tab at
    /// `ix`. Empty when there is nothing to close, which is also how a menu
    /// decides to disable the command.
    pub fn targets(self, len: usize, ix: usize) -> Vec<usize> {
        match self {
            CloseScope::Left => (0..ix.min(len)).collect(),
            CloseScope::Right => (ix + 1..len).collect(),
            CloseScope::Others => (0..len).filter(|&other| other != ix).collect(),
            CloseScope::All => (0..len).collect(),
        }
    }
}

/// Close several tabs of the tab bar that holds `tab`, each through its own
/// close path.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct CloseTabs {
    pub tab: CenterTab,
    pub scope: CloseScope,
}

/// Commands shared by explorer controls, drops, dialogs and keyboard bindings.
/// `remote` names the pane a command acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerCommand {
    Navigate {
        remote: bool,
        path: String,
    },
    Up {
        remote: bool,
    },
    Refresh {
        remote: bool,
    },
    Root {
        remote: bool,
    },
    Home {
        remote: bool,
    },
    Back {
        remote: bool,
    },
    Forward {
        remote: bool,
    },
    /// Enter or double-click: open the directory under the cursor, or edit
    /// the file there.
    Open {
        remote: bool,
    },
    /// F4 and 编辑: open a file in the editor, `path` or else the one under
    /// the cursor (WinSCP's Edit).
    Edit {
        remote: bool,
        path: Option<String>,
    },
    /// 预览: show an image or a Markdown file, `path` or else the one under
    /// the cursor.
    Preview {
        remote: bool,
        path: Option<String>,
    },
    /// `Open` on a file: edit it, or hand it to this computer's default
    /// program when the editor cannot take it (not text; a local one too
    /// large), as File Explorer would (issue #187).
    OpenFile {
        remote: bool,
        path: Option<String>,
    },
    /// 用默认程序打开: open a file with the program this computer opens its
    /// kind with, `path` or else the one under the cursor. A remote one opens
    /// as a copy here, written back each time the program saves it.
    OpenWithDefault {
        remote: bool,
        path: Option<String>,
    },
    /// 用外部编辑器编辑: the same with 外部编辑器 from the settings (issue
    /// #168).
    EditExternally {
        remote: bool,
        path: Option<String>,
    },
    /// The answer to the question a copy opened with a program here asked,
    /// as it could not be written back because the file on the server
    /// changed since: 覆盖 writes it over that file anyway, 取消 leaves it
    /// till the next save.
    ResolveCopyConflict {
        path: String,
        overwrite: bool,
    },
    /// WinSCP's 打开目录/书签 dialog: type a directory or pick a bookmark.
    OpenDirectory {
        remote: bool,
    },
    /// 查找文件, WinSCP's Find Files: on the remote side only, as there.
    FindFiles,
    /// 定位 in 查找文件: show a remote path's folder and select it there.
    Reveal {
        path: String,
    },
    /// 同步浏览, WinSCP's synchronized browsing: when one pane changes
    /// folder, the other makes the same move. Kept for the host.
    SyncBrowsing {
        on: bool,
    },
    /// 同步浏览 found no folder to follow into on this side: make it, with
    /// the ones above it, then go there.
    CreateSyncFolder {
        remote: bool,
        path: String,
    },
    /// 复制路径 on the path label: the directory shown.
    CopyPath {
        remote: bool,
    },
    /// 复制路径 on a row: the selected rows' full paths, one per line.
    CopySelectedPaths {
        remote: bool,
    },
    /// 复制名称 on a row: the selected rows' names, one per line (issue
    /// #198).
    CopySelectedNames {
        remote: bool,
    },
    /// 在新终端中打开 on an SFTP tab: a new terminal tab whose shell starts
    /// in the folder `path`, the host's on the remote side and this
    /// computer's on the local one, as WinSCP's 在 PuTTY 中打开. 在终端中打开
    /// in a remote terminal's 文件: `cd` there in that terminal (issue #198).
    OpenInTerminal {
        remote: bool,
        path: String,
    },
    /// 插入路径 in the right sidebar's 文件: `paths` typed into its
    /// terminal, each one word to the shell, without Enter.
    InsertPaths {
        remote: bool,
        paths: Vec<String>,
    },
    /// 转到链接目标: the folder a selected link points to, or the folder of
    /// the file it points to with that file selected. Remote side only.
    GoToLinkTarget {
        remote: bool,
    },
    /// 新建 › 符号链接…: name a link and where it points. Remote side only.
    NewLink {
        remote: bool,
    },
    /// 移动到…: move the selection into another folder. Remote side only.
    MoveTo {
        remote: bool,
    },
    /// Move keyboard focus to a pane's file list.
    FocusPane {
        remote: bool,
    },
    MoveCursor {
        remote: bool,
        motion: crate::explorer::CursorMotion,
        extend: bool,
    },
    ToggleSelection {
        remote: bool,
    },
    SelectAll {
        remote: bool,
    },
    /// Bookmark `path`, or the pane's directory when `None`.
    AddBookmark {
        remote: bool,
        path: Option<String>,
    },
    RemoveBookmark {
        remote: bool,
        path: String,
    },
    MoveBookmark {
        remote: bool,
        path: String,
        to: usize,
    },
    /// F5: upload the local selection or download the remote one.
    Transfer {
        remote: bool,
    },
    /// Like `Transfer`, with deleting source items pre-checked in the dialog.
    TransferAndDelete {
        remote: bool,
    },
    /// Ask where to download these remote paths, starting from `target`.
    DownloadPaths {
        paths: Vec<String>,
        target: String,
    },
    /// The user chose another folder for a download than the one offered:
    /// the next downloads start from it.
    RememberDownloadFolder {
        path: String,
    },
    /// The user dragged the transfer queue to `height` pixels: the next
    /// queues open at it, in tabs or in the sidebar as this one is.
    RememberQueueHeight {
        height: u32,
    },
    /// Put a confirmed upload or download on the transfer queue.
    Enqueue(crate::explorer::TransferJob),
    /// Ask to delete the pane's selection.
    Delete {
        remote: bool,
    },
    /// 删除 in 查找文件, confirmed there: remote paths in any folders.
    DeletePaths {
        paths: Vec<String>,
    },
    /// Carry out a confirmed delete, rename, new item or permission change
    /// in the pane's directory.
    Operate {
        remote: bool,
        operation: crate::explorer::PaneOperation,
    },
    Rename {
        remote: bool,
    },
    New {
        remote: bool,
        kind: crate::explorer::NewEntryKind,
    },
    Properties {
        remote: bool,
    },
    ChooseFiles,
    UploadPaths {
        paths: Vec<std::path::PathBuf>,
        target: String,
    },
    /// Upload what the system clipboard holds, as files copied in File
    /// Explorer, Finder or an IDE, into the remote folder (issue #129).
    PasteFiles,
    Answer {
        request_id: u64,
        answer: crate::sftp::TransferAnswer,
    },
    /// Stop the running batch, keeping its progress for 继续.
    CancelTransfer,
    /// Go on with the stopped batch at the head of the queue, or reconnect.
    ResumeTransfer,
    /// 重新连接, as on a terminal tab: a fresh SFTP connection, dropping the
    /// current one first. Not while a batch runs or waits stopped.
    Reconnect,
    /// Throw away the stopped head's progress; the queue moves on.
    DiscardTransfer,
    /// Select a row of the transfer queue, by its id.
    SelectQueueEntry {
        id: u64,
    },
    /// Show or hide a queued batch's item results.
    ToggleQueueEntry {
        id: u64,
    },
    /// Take the selected batch, or a stopped head, off the queue.
    RemoveQueueEntry,
    /// 清除已完成.
    ClearFinishedTransfers,
    CloseConfirmed,
}
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct ExplorerAction {
    explorer: ExplorerId,
    command: ExplorerCommand,
    generation: Option<u64>,
}
impl ExplorerAction {
    pub fn new(explorer: ExplorerId, command: ExplorerCommand) -> Self {
        Self {
            explorer,
            command,
            generation: None,
        }
    }
    pub fn with_generation(mut self, generation: u64) -> Self {
        self.generation = Some(generation);
        self
    }
    pub fn generation(&self) -> Option<u64> {
        self.generation
    }
    pub fn explorer(&self) -> ExplorerId {
        self.explorer
    }
    pub fn command(&self) -> &ExplorerCommand {
        &self.command
    }
}
/// Commands of an editor tab, shared by its toolbar, tab menu, dialogs and
/// key bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorCommand {
    /// ⌘S: write the file back, unless it changed since it was read.
    Save,
    /// 覆盖: write it back although it changed; `close` once that worked.
    Overwrite {
        close: bool,
    },
    /// Read the file again, asking first when there are changes.
    Reload,
    /// Read it again, throwing the changes away.
    ReloadConfirmed,
    /// 保存 in the close question: save, then close if that worked.
    SaveAndClose,
    /// 放弃修改 in the close question: close without saving.
    CloseConfirmed,
    CopyPath,
}

#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct EditorAction {
    editor: EditorId,
    command: EditorCommand,
}
impl EditorAction {
    pub fn new(editor: EditorId, command: EditorCommand) -> Self {
        Self { editor, command }
    }
    pub fn editor(&self) -> EditorId {
        self.editor
    }
    pub fn command(&self) -> EditorCommand {
        self.command
    }
}
/// An editor key binding; the workspace sends it to the editor that holds
/// focus.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct EditorShortcut(pub EditorCommand);

/// A file-list key binding. The binding carries the pane side, and the
/// workspace sends it to the explorer that holds focus.
#[derive(Action, Clone, PartialEq, Eq)]
#[action(namespace = shellrs, no_json)]
pub struct ExplorerShortcut(pub ExplorerCommand);

/// UI entities dispatch after their update has finished so Workspace can read
/// their latest snapshot without re-entering a leased entity.
pub(crate) trait ExplorerDispatch {
    fn dispatch_explorer_action(
        &self,
        action: &ExplorerAction,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    );
}
impl ExplorerDispatch for gpui_kit::FocusHandle {
    fn dispatch_explorer_action(
        &self,
        action: &ExplorerAction,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    ) {
        let focus = self.clone();
        let action = action.clone();
        window.defer(cx, move |window, cx| {
            focus.dispatch_action(&action, window, cx)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::CloseScope;

    #[test]
    fn close_scopes_are_relative_to_the_anchor_tab() {
        assert_eq!(CloseScope::Left.targets(4, 2), vec![0, 1]);
        assert_eq!(CloseScope::Right.targets(4, 2), vec![3]);
        assert_eq!(CloseScope::Others.targets(4, 2), vec![0, 1, 3]);
        assert_eq!(CloseScope::All.targets(4, 2), vec![0, 1, 2, 3]);
    }

    #[test]
    fn close_scopes_are_empty_at_the_edges() {
        assert!(CloseScope::Left.targets(3, 0).is_empty());
        assert!(CloseScope::Right.targets(3, 2).is_empty());
        assert!(CloseScope::Others.targets(1, 0).is_empty());
        assert_eq!(CloseScope::All.targets(1, 0), vec![0]);
    }
}
