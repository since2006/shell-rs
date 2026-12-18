---
title: "Import from JumpServer"
description: "Connect ShellRS to the open-source JumpServer bastion: read the assets and accounts your account may use with a password or an API key, import them as hosts entered through the bastion, and use double-click, SFTP and the external CLI — the assets' own credentials never leave the bastion."
sidebar:
  order: 75
---

ShellRS can read assets from a [JumpServer](https://github.com/jumpserver/jumpserver) bastion and add them, with their accounts, as saved hosts: a double-click opens a terminal through the bastion, and SFTP and the external CLI work as they do for any host. Every connection mints a one-time token at the bastion, so the assets' own credentials stay there, and every session is audited there. Community Edition works: the import was verified on 3.10.24 and 5.2.1, and connecting — a terminal, a command, SFTP — end to end through koko 3.10.22 and 5.2.1.

This is not [Opening from a bastion host](opening-from-a-bastion-host.md): there the bastion launches ShellRS with an `ssh://` link; here ShellRS itself reads the bastion's API.

## Before you start

- The bastion's API is reachable from this computer (usually HTTPS on 443, `https://<bastion>`).
- **A password login** calls the API with that user's login name and password on the bastion. An account with MFA turned on fails this way (a stored password cannot answer a one-time code); use an API key instead.
- **An API key (AccessKey)** is made under 访问密钥 / Access Keys on the bastion's profile page; the secret is shown once. It is not affected by MFA and stays valid, so it is the everyday choice.
- Importing shows the assets the account may **connect** to: it needs the asset permission and the connection-token permission (`authentication.add_connectiontoken`, which ordinary users have). Assets without permission do not appear.
- ShellRS never reads the assets' stored passwords: the bastion supplies them when it opens a session, so a bastion that forbids viewing them is fine.

## Connecting

Choose 从 JumpServer 导入… in the empty area of the host list's context menu, or from the 「⋯」 menu above it, and fill in:

- **Bastion address**: such as `https://jms.example.com`, with the scheme.
- **Authentication**: username and password, or an API key (AccessKey) with its ID and secret.

Choose **Connect**: ShellRS checks the login and then reads the assets. The 已保存的 JumpServer field lists the sources imported before; picking one fills the address and user; the authentication and user can still be changed, and an empty password uses the saved one while the login stays the saved one.

A refused login says why — a wrong password, a locked account, a deleted Access Key, an MFA account and so on, in the bastion's own words.

## Organizations

When the account belongs to several organizations, the org step lists them with checkboxes: tick one or several and choose **Read assets**. Assets, accounts and tokens all live inside an organization, so every ticked organization is read together, and its hosts each carry the organization they connect through (a bastion keeps one source). When several are read at once, the default group path starts with the organization's name (`Production/East`, `Test/South`), so two organizations that spell a group alike stay apart. An account with a single organization is not asked: the read names that organization in every request. When the role may not list organizations, the account's own profile still names the ones it may work in, and the wizard asks from those (common on Enterprise). Only the builtin system organization (SYSTEM) is left out; the builtin Default one holds assets and is offered like any other.

## Choosing the assets

After connecting, the whole asset tree is read first — one request, the same one the web UI's My assets page makes — and the table appears at once as 名称 / 分组 / 地址 / 端口 / 账号 / 状态. Each asset's accounts follow, one asset at a time:

- **One row is one account of one asset.** An asset with several accounts lists them row by row, the name carrying the account (`web-01（root）`); the first account of each asset is picked and the rest are yours to tick.
- **Group** comes from the bastion's asset tree as a path such as `Production/East`, and can be edited. Groups that are not there are made.
- **Port** is the asset's SSH port; it is empty until the asset's accounts are read.
- **Reading… (`读取中…`)** means that asset's accounts are not in yet; above the table it says `正在读取账号 12 / 534 · 已用时 20 秒` (reading accounts, with the time it has taken).
- **已导入 / Imported already** rows are greyed and cannot be ticked: that asset and account of this bastion has been imported before.
- **Could not be read (`读取失败`)** rows are assets whose accounts could not be read (a timeout, an asset removed meanwhile); they import nothing, and the table says how many there were.
- Assets with no SSH protocol (database- or RDP-only machines) are left out; the table says how many.
- Assets disabled on the bastion, which cannot be entered, are left out too; the table says how many.

**What has been read can be imported already**: tick the assets whose accounts are in and choose **Import** while the rest is still being read. Importing again later greys out what is there and brings in only what is new.

When none of the chosen organizations holds an asset at all, the table says why and offers **Choose organization** rather than a spinner for good. Below the table, **Requests** lists the last few requests with their status and time — and copies them — so a slow or failed read says what it was doing.

Choose **Import** and the hosts are made, with one JumpServer source for the bastion and its password or Access Key kept in the system keychain.

## Sync

The dialog opened by **Import from JumpServer…** has two tabs at the top, **Import hosts** and **Sync hosts**. **Sync hosts** is disabled until a bastion has been imported once (a saved source exists). It signs in to the bastion with a saved source (its password or API Key is read from the keychain), reads the assets and accounts of **every organization** the account can see, and brings the hosts entered through that bastion in line with it:

- **Added**: assets new on the bastion become hosts, one per asset with its first account (the account the import wizard picks by default), named with the asset's name (no account suffix) and grouped like an import; inside a group they go in the web asset tree's order (by name, case-insensitively, with numbers compared by value). When several organizations are read at once, the group path starts with the organization's name.
- **Updated**: an existing host follows its asset's address, port, login user, account and system (the asset's platform); the name, group and notes you set stay as they are. When the asset's platform only says Linux and the host already probed a specific distribution (Ubuntu, Alpine, …), the probed system is kept and is not a change.
- **Removed**: hosts whose asset was deleted, disabled or serves no SSH protocol, whose account is gone, or whose organization is no longer one the account sees are removed from ShellRS (open tabs stay open).
- An asset that already has a host does not gain another host for a newly added account; use Import from JumpServer… to tick that account.

The dialog reads first and lists how many hosts will be added, updated and removed, with each host's name; nothing changes until you press **Sync**. Hosts of an organization or asset that could not be read are left untouched, and the dialog says how many. Without a saved bastion the **Sync hosts** tab is disabled; import once with **Import hosts** first.

## Using the imported hosts

- **Double-click** opens a terminal, as for any host, with tabs, recording, snippets, broadcast and the rest.
- **SFTP** (Open SFTP from the tab's menu, or ⌘⇧F) opens a connection of its own through the bastion: browsing, upload, download and resuming all work — provided the asset serves SFTP on the bastion (a Linux host made in the web UI has the sftp protocol by default; one made through the API with SSH alone does not). Without it the bastion refuses an SFTP token and the SFTP tab cannot connect; the terminal is unaffected.
- **SFTP root**: koko roots its SFTP sessions at the asset platform's SFTP home — `/tmp` on a stock Linux platform, changeable in the bastion's platform settings. Every SFTP client therefore sees only that directory; ShellRS's SFTP tab shows it as `/`. The external CLI takes the asset's own paths (`/tmp/app.tar.gz`, say) and translates them under that root; a path outside it (`/opt/app`, unless the platform's home is set to `/` on the bastion) is refused with a clear message.
- The **external CLI**'s `shellrs exec <host-id> "<command>"`, `upload`, `download` and `sync` all work.
- **Test connection** mints a token first, and says what the bastion refused when it does.
- Editing the host renames it, moves it, or changes its notes; its connection shows as 经 JumpServer / Through JumpServer and cannot be switched to direct here. To change the way, import it again.

## Limitations

- **One connection per terminal**: an imported host's terminal opens its shell; koko runs exec commands beside the shell, so the system probe and the right sidebar's tools that read by running commands (the system monitor, network connections and the like) work as usual. SFTP goes through its own SFTP tab (the bastion mints a separate sftp token) and the external CLI works as for any host.
- **A token per connection**: each connection — reconnects, duplicated tabs, resumed transfers — mints a new token at the bastion, which must be reachable. The token's lifetime is the bastion's choice (usually minutes), and the session ends when it expires.
- **Not synced**: hosts entered through a bastion do not travel between devices; import them on each computer.
- **`exec --terminal` works**; a plain `exec` that the bastion's command filter holds back can be run there instead.
- Any number of organizations can be imported in one run; they share the bastion's source, and their accounts are read organization by organization (a few at a time).
- Accounts are read one asset at a time (one request each): with thousands of assets on a slow bastion, filling them in takes minutes. The table shows the count and the time taken, what has arrived can be imported already, and closing the dialog stops the read.
- Assets deleted or re-permissioned on the bastion are not changed in the background; open Import from JumpServer… and switch to the Sync hosts tab to review and apply additions, updates and removals.
