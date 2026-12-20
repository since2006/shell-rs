<p align="center">
  <img src="assets/logo/shellrs.svg" width="96" alt="ShellRS">
</p>

<h1 align="center">ShellRS</h1>

<p align="center">
  Rust で書かれ、GPU で画面を描画する高性能なネイティブのクロスプラットフォーム SSH クライアント。Xshell 風のホスト管理、WinSCP 風の SFTP、ポートフォワーディングを 1 つのウィンドウにまとめました。
</p>

<p align="center">
  <a href="https://github.com/since2006/shell-rs/releases"><img src="https://img.shields.io/github/v/release/since2006/shell-rs?include_prereleases&label=release" alt="Release"></a>
  <a href="#ライセンス"><img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="License: GPL-3.0"></a>
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey" alt="Platform: macOS | Windows | Linux">
  <img src="https://img.shields.io/badge/rust-1.100-orange" alt="Rust 1.100">
  <a href="https://github.com/sponsors/since2006"><img src="https://img.shields.io/badge/Sponsor-EA4AAA?logo=githubsponsors&logoColor=white" alt="GitHub で支援する"></a>
  <a href="https://linux.do"><img src="https://img.shields.io/badge/LINUX-DO-FFB003.svg?logo=data:image/svg%2bxml;base64,DQo8c3ZnIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgd2lkdGg9IjEwMCIgaGVpZ2h0PSIxMDAiPjxwYXRoIGQ9Ik00Ni44Mi0uMDU1aDYuMjVxMjMuOTY5IDIuMDYyIDM4IDIxLjQyNmM1LjI1OCA3LjY3NiA4LjIxNSAxNi4xNTYgOC44NzUgMjUuNDV2Ni4yNXEtMi4wNjQgMjMuOTY4LTIxLjQzIDM4LTExLjUxMiA3Ljg4NS0yNS40NDUgOC44NzRoLTYuMjVxLTIzLjk3LTIuMDY0LTM4LjAwNC0yMS40M1EuOTcxIDY3LjA1Ni0uMDU0IDUzLjE4di02LjQ3M0MxLjM2MiAzMC43ODEgOC41MDMgMTguMTQ4IDIxLjM3IDguODE3IDI5LjA0NyAzLjU2MiAzNy41MjcuNjA0IDQ2LjgyMS0uMDU2IiBzdHlsZT0ic3Ryb2tlOm5vbmU7ZmlsbC1ydWxlOmV2ZW5vZGQ7ZmlsbDojZWNlY2VjO2ZpbGwtb3BhY2l0eToxIi8+PHBhdGggZD0iTTQ3LjI2NiAyLjk1N3EyMi41My0uNjUgMzcuNzc3IDE1LjczOGE0OS43IDQ5LjcgMCAwIDEgNi44NjcgMTAuMTU3cS00MS45NjQuMjIyLTgzLjkzIDAgOS43NS0xOC42MTYgMzAuMDI0LTI0LjM4N2E2MSA2MSAwIDAgMSA5LjI2Mi0xLjUwOCIgc3R5bGU9InN0cm9rZTpub25lO2ZpbGwtcnVsZTpldmVub2RkO2ZpbGw6IzE5MTkxOTtmaWxsLW9wYWNpdHk6MSIvPjxwYXRoIGQ9Ik03Ljk4IDcwLjkyNmMyNy45NzctLjAzNSA1NS45NTQgMCA4My45My4xMTNRODMuNDI2IDg3LjQ3MyA2Ni4xMyA5NC4wODZxLTE4LjgxIDYuNTQ0LTM2LjgzMi0xLjg5OC0xNC4yMDMtNy4wOS0yMS4zMTctMjEuMjYyIiBzdHlsZT0ic3Ryb2tlOm5vbmU7ZmlsbC1ydWxlOmV2ZW5vZGQ7ZmlsbDojZjlhZjAwO2ZpbGwtb3BhY2l0eToxIi8+PC9zdmc+" alt="LINUX DO"></a>
</p>

<p align="center"><a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <b>日本語</b></p>

<p align="center">
  <b>Android</b>&nbsp;&nbsp;<a href="https://github.com/since2006/shellrs-android">GitHub</a>&nbsp;·&nbsp;<a href="https://play.google.com/store/apps/details?id=com.shellrs.android">Google&nbsp;Play</a>
  &emsp;
  <b>iOS&nbsp;/&nbsp;iPadOS</b>&nbsp;&nbsp;<a href="https://github.com/since2006/shellrs-ios">GitHub</a>&nbsp;·&nbsp;<a href="https://apps.apple.com/app/shellrs/id6828910523">App&nbsp;Store</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/main-dark.png">
  <img src="docs/screenshots/en/main-light.png" alt="ShellRS のメイン画面：左にグループ分けされたホストツリー、右のリモートターミナルで htop が動き、タブバーに接続遅延が表示されている">
</picture>

## 概要

ShellRS は、Xshell 風のホスト管理とタブ式のターミナル、WinSCP 風の 2 ペイン SFTP ファイル管理、SSH ポートフォワーディングを 1 つのクロスプラットフォームアプリにまとめたものです。JumpServer などの踏み台サーバーからも、Xshell や WinSCP と同じように呼び出せます。Rust で書かれ、画面は Zed エディタの GPU アクセラレーション UI フレームワーク GPUI の上に（[gpui-kit](https://gpui-kit.com) を通して）作られています。Electron も JVM も使いません。

ホスト、グループ、認証情報、フォワードのルールはローカルの SQLite データベースに保存します。パスワードと秘密鍵のパスフレーズはシステムのキーチェーン（macOS キーチェーン、Windows 資格情報マネージャー、Linux の Secret Service）にだけ保存し、データベースには秘密を一切残しません。さらに `shellrs` コマンドが付属しており、Claude Code や Codex などの AI エージェントが、パスワードを知ることなく保存済みのホストでコマンドを実行し、ファイルを転送できます。

画面は日本語、中国語（簡体字）、英語に対応しています。

## 機能

**ホスト管理**

- グループは何階層でも入れ子にでき、ドラッグでの整理と検索ができます。
- 接続するとリモートの OS を自動で判別し、ホストツリーとタブに OS のバッジ（各 Linux ディストリビューション、BSD、macOS、Windows）を表示します。
- 認証方式は 3 種類：パスワード、パスワードなし（サーバーの認証なしログイン、SSH エージェント、`~/.ssh` の既定の秘密鍵を順に試す）、認証情報。
- 接続方式は 3 種類：直接接続、多段の SSH 踏み台、HTTP / SOCKS5 プロキシ。ターミナル、SFTP、ポートフォワーディング、外部 CLI のすべてがこの方式で接続します。
- 「接続テスト」は実際にログインし、失敗したときは理由を表示します。
- SSH のほかに、スイッチやコンソールサーバー、検証環境の機器向けの Telnet ホスト（機器のプロンプトに応じて自動ログインし、踏み台やプロキシも同じように使えます）と、コンソールケーブルやデバッグポートをつなぐこのコンピューターのシリアルポートにも対応しています。

**ターミナル**

- タブ式のリモートターミナルとローカルターミナル（`alacritty_terminal` ベース）。vim や htop などの全画面プログラムもそのまま動きます。
- タブバーに、その SSH 接続の往復遅延をリアルタイムで表示します。
- 検索（スマートケース）とローカルでの画面クリアに対応し、フォント、フォントサイズ、行の高さを設定できます。
- ZMODEM：ターミナルで `rz`、`sz` を使ってファイルをアップロード・ダウンロードできます。SSH、Telnet、シリアルのどれでも使え、ファイルをターミナルにドラッグするとアップロードします。U-Boot などのブートローダー向けに、ターミナルの右クリックメニューから XMODEM と YMODEM も使えます。
- タブをドラッグして左右または上下に分割し、ターミナルと SFTP を並べて表示できます。

**右サイドバーのツール**

- 現在のリモートターミナルに合わせて表示され、そのターミナル自身の接続で読み取り・実行するので、もう一度ログインする必要はありません。⌘⌥B（Windows と Linux では Ctrl+Alt+B）で表示・非表示を切り替えます。
- システム監視：システム情報、CPU（コアごとも）、メモリ、ネットワークの通信速度、ディスク使用量を 2 秒ごとに更新します。
- ネットワーク接続、プロセス、サービス：検索と絞り込み、プロセスの詳細と終了、systemd サービスの開始・停止・再起動、自動起動の切り替え、ログの表示。この 3 つとシステム監視は Linux のみ対応です。
- Docker：compose プロジェクトごとにコンテナーを一覧し、開始・停止・再起動、詳細とログの表示、ボリューム・イメージ・ネットワークの管理ができます。root でない場合はパスワード不要の sudo を使います（サービスも同様）。
- Kubernetes：ホストの kubeconfig からクラスターを選び、名前空間ごとにリソースを絞り込み、ワークロードとサービスの詳細、関連する Pod、コンテナーログの検索、kubectl コマンドのコピーができます。既定では表示されないので、設定でオンにします。詳しくは[マニュアル](https://shellrs.com/ja/docs/right-sidebar#kubernetes)をご覧ください。
- コマンド履歴はホストの bash、zsh（oh-my-zsh を含む）、fish の履歴を読み込みます。スニペットはすべてのホストで共有し、カテゴリに分けられます。クリックするとターミナルに入力し、そのまま実行することもできます。
- tmux：ホストの tmux セッションを一覧し、ターミナルがいるセッションに印を付けます。セッションの作成、アタッチ、デタッチ、名前の変更、終了ができます。
- ファイル：ターミナルの横に表示する 1 ペインのリモートファイル一覧です。ターミナル自身の接続で SFTP チャネルを開き、ターミナルのカレントフォルダーに追従します。閲覧、編集、プレビュー、ドロップでのアップロード、「ダウンロード」フォルダーへのダウンロードができます。
- GPU/NPU：AI サーバーの NVIDIA GPU と Huawei Ascend NPU を 8 枚構成を前提に表示します。合計、各デバイスの使用率・メモリ・温度・消費電力・正常性、計算プロセス（終了も可能）。既定では表示されないので、設定でオンにします。ほかのツールも設定で非表示にできます。

**SFTP**

- WinSCP の Commander インターフェイスにならった 2 ペインのファイルブラウザー。ローカルとリモートが左右対称で、WinSCP と同じ列、パスラベル、ブックマーク、ショートカット（F5、F2、F7、F8…）を備えています。
- ドラッグまたはショートカットで、フォルダーごとアップロード・ダウンロードできます。転送中でも次の転送を始められ、新しい転送は転送キューで順に実行されます。
- 再開できる転送：まず `.filepart` に書き込み、切断されると 1、3、10 秒後に自動で再接続します。再起動後に同じファイルを転送すると、続きから再開するか確認します。
- 削除（ローカルはゴミ箱へ）、名前の変更、新規作成、パーミッションの変更（3×3 のチェックボックスと 8 進数、再帰的にも可能）。
- 内蔵エディター：テキストファイルをダブルクリックするとそのまま編集でき、⌘S でサーバー上のファイルをその場で書き換えます。保存前に、ほかの誰かが変更していないかを確認します。よく使う形式はシンタックスハイライトされます。画像と Markdown はプレビューできます。既定のアプリや自分のエディター（VS Code など）で開くこともでき、リモートのファイルは保存するたびに自動でサーバーへアップロードされます。
- SFTP タブはそれぞれ独自の接続を持ち、SFTP サブシステムだけを要求するので、サーバーにシェルは必要ありません。

**踏み台サーバーから開く**

- Xshell や WinSCP と同じコマンドラインでの呼び出しに対応：JumpServer などの踏み台サーバーのクライアントで ShellRS を SSH / SFTP クライアントに設定すると、`ssh://` リンクでターミナル、`sftp://` リンクで SFTP が開きます。
- Xshell の `-url`、`-newtab` と WinSCP の `/sessionname=` を理解します。ShellRS がすでに起動している場合は、リンクを起動中の ShellRS で開きます。
- 開くのは保存しない外部接続です。ホスト一覧には入らず、リンクに含まれるパスワードはメモリにだけ置かれ、タブを閉じると消えます。接続ごとにチャネルを 1 つしか使わないので、複数のチャネルを許可しない踏み台サーバーでも使えます。詳しくは[マニュアル](https://shellrs.com/ja/docs/opening-from-a-bastion-host)をご覧ください。

**ポートフォワーディング**

- ローカル（`-L`）、リモート（`-R`）、ダイナミック（`-D`、SOCKS5 / SOCKS4）フォワード。
- 設定ダイアログにリアルタイムの図と一文の説明が表示され、接続がどこから入りどこへ向かうかがわかります。
- ルールごとに独自の SSH 接続を持ち、切断されると 3 回まで自動で再接続します。ShellRS の起動時に自動で開始することもできます。

**認証情報**

- パスワード、鍵、SSH エージェントの 3 種類。1 つの認証情報を複数のホストで共有でき、認証情報を変更すると、それを使うホストすべてに反映されます。
- 鍵は、このコンピューターのファイルを選ぶ、貼り付ける、その場で Ed25519 / RSA 4096 を生成する、のいずれかで用意でき、公開鍵もコピーできます。

**AI エージェント向けの CLI**

- `shellrs hosts` / `credentials` / `exec` / `upload` / `download` / `sync`：ホストと認証情報の管理、コマンドの実行、ファイルの転送と同期。起動中の ShellRS が代わりにログインするので、コマンド自体はパスワードも秘密鍵も読みません。
- 設定画面から、ワンクリックで `shellrs` を PATH に追加し、Claude Code、Codex、OpenCode、WorkBuddy 向けの Agent Skill をインストールできます。

**セキュリティとアップデート**

- 秘密はシステムのキーチェーンにだけ保存します。ホスト鍵の記録は ShellRS 専用の `known_hosts` に保存し、`~/.ssh` には手を加えません。
- アプリ内アップデート：アップデートマニフェストは minisign で署名され、パッケージは SHA-256 で検証します。バックグラウンドでダウンロードし、再起動時または終了時にインストールします。安定版とベータ版の 2 つのチャンネルがあり、アップデートの確認で送るのはバージョン、OS、CPU アーキテクチャだけです。
- 匿名の利用統計：Aptabase に送るのはバージョン、OS、CPU アーキテクチャと各機能の使用回数だけで、ホスト、認証情報、コマンドや識別子は一切含みません。「設定 › 情報」でオフにできます。詳しくは[マニュアル](https://shellrs.com/ja/docs/privacy)をご覧ください。

## スクリーンショット

<p align="center">
  <img src="docs/screenshots/en/split.png" alt="分割表示：上にリモートターミナル、下に同じホストの SFTP"><br>
  <em>Dock の分割表示：リモートターミナルと SFTP を上下に並べる</em>
</p>

<p align="center">
  <img src="docs/screenshots/en/tools.png" alt="右サイドバーの 5 つのツールを並べたもの：システム監視、プロセス、サービス、Docker、ネットワーク接続"><br>
  <em>右サイドバーのツール：システム監視、プロセス、サービス、Docker、ネットワーク接続</em>
</p>

<p align="center">
  <img src="docs/screenshots/en/sftp.png" alt="2 ペインの SFTP：左のローカルで 3 項目を選択中、右はリモートの /etc、下の転送キューで 1 つの転送がアップロード中、もう 1 つが待機中"><br>
  <em>WinSCP 風の 2 ペイン SFTP：ハイライトでの複数選択と、進行状況・速度・残り時間を表示する転送キュー</em>
</p>

<p align="center">
  <img src="docs/screenshots/en/forward.png" alt="ポートフォワーディングの編集ダイアログ：ローカルフォワードの図と説明、左のフォワード一覧で 2 つのルールが動作中"><br>
  <em>ポートフォワーディング：接続の流れを図でリアルタイムに説明</em>
</p>

スクリーンショットは英語の画面です。

## ダウンロード

公式サイトの [shellrs.com/ja/download](https://shellrs.com/ja/download) からダウンロードしてください。お使いのシステムに合ったパッケージが表示されます。GitHub の [Releases](https://github.com/since2006/shell-rs/releases) からもダウンロードできます。ベータ版は Releases で Pre-release と表示されています。新機能を早く使いたい場合は、「設定 › 情報」でアップデートチャンネルをベータ版に切り替えてください。

| システム | パッケージ | 説明 |
| --- | --- | --- |
| macOS 11+（Apple Silicon） | `ShellRS-<バージョン>-macos-aarch64.dmg` | 署名・公証済み。DMG を開き、ShellRS を「アプリケーション」フォルダーにドラッグします |
| macOS 11+（Intel） | `ShellRS-<バージョン>-macos-x86_64.dmg` | 署名・公証済み。DMG を開き、ShellRS を「アプリケーション」フォルダーにドラッグします |
| Windows x64 | `ShellRS-<バージョン>-windows-x86_64-setup.exe` | 現在のユーザーにインストールするので、管理者権限は不要です。インストーラーはまだコード署名されていません。SmartScreen に止められたら「詳細情報 › 実行」を選んでください |
| Windows x64（ポータブル版） | `ShellRS-<バージョン>-windows-x86_64-portable.zip` | 書き込みできるフォルダーに展開して `shellrs.exe` を実行します。データはすべて隣の `data` フォルダーに保存されます。[Windows ポータブル版](https://shellrs.com/ja/docs/download-and-updates#windows-ポータブル版)を参照 |
| Linux x64 | `ShellRS-<バージョン>-linux-x86_64.AppImage` | `chmod +x` してそのまま実行します。glibc 2.31 以降（Ubuntu 20.04、Debian 11 以降）が必要です |
| Linux ARM64 | `ShellRS-<バージョン>-linux-aarch64.AppImage` | 同上。64 ビット ARM（aarch64）のコンピューター向け |
| Linux（ポータブル版） | `ShellRS-<バージョン>-linux-x86_64-portable.tar.gz`、`ShellRS-<バージョン>-linux-aarch64-portable.tar.gz` | AppImage も FUSE も不要です。展開して `ShellRS/shellrs` を実行します。データはすべて隣の `data` フォルダーに保存されます。[Linux ポータブル版](https://shellrs.com/ja/docs/download-and-updates#linux-ポータブル版)を参照 |

すべてのパッケージに minisign の署名（`.minisig`）が付き、リリースごとに `SHA256SUMS` があります。

インストール後は、手動でダウンロードし直す必要はありません。ShellRS がバックグラウンドで新しいバージョンを確認し、ダウンロードと検証を済ませると、タイトルバーの右上に通知が表示されます。「再起動してインストール」を選ぶか、そのまま終了すれば終了時にインストールされます。DMG から直接起動している場合、「アプリケーション」フォルダーの外にある場合、Linux で AppImage でもポータブル版でもない場合、ポータブル版のフォルダーに書き込めない場合は、自動アップデートは使えません。

## クイックスタート

1. タイトルバーの「新しいホスト…」（⌘N、Windows と Linux では Ctrl+Shift+N）をクリックし、アドレス、ポート、認証方式を入力します。パスワードはシステムのキーチェーンに保存されます。
2. ホストをダブルクリックするとターミナルが開きます。初めて接続するときは、ホスト鍵の確認を求められます。
3. ホストかターミナルのタブを右クリックして「SFTP を開く」を選びます（ターミナルでは ⌘⇧S、Windows と Linux では Ctrl+Shift+S）。2 つのペインの間でファイルをドラッグすると、アップロード・ダウンロードできます。
4. タイトルバーの「ShellRS」の後ろにある 3 つのアイコンで、サイドバーを「ホスト」「ポートフォワーディング」「認証情報」に切り替えます。表示中のアイコンをもう一度クリックすると、サイドバーを閉じます。
5. ⌘T（Ctrl+Shift+T）でローカルターミナルを開きます。タブを中央エリアの上下左右の端にドラッグすると、分割表示になります。

## AI エージェント向け

「設定 › 外部 CLI」で「外部 CLI を有効にする」をオンにし、`shellrs` コマンドと Agent Skills をインストールします。これでエージェントが保存済みのホストを直接使えるようになります：

```sh
shellrs hosts list -q web                          # ホストとその ID を一覧表示
shellrs exec <ID> "uptime && df -h"                # コマンドを実行。終了コードはリモートのもの
shellrs upload <ID> ./dist/app.tar.gz /opt/app/    # アップロード
shellrs download <ID> /var/log/syslog ./logs/      # ダウンロード
shellrs sync <ID> ./dist /opt/app --delete         # フォルダーを同期。変更のないファイルはスキップ
```

コマンドは要求を起動中の ShellRS に渡し、ShellRS が保存済みの設定とキーチェーンでログインします。未知のホストやパスワードがない場合は、ダイアログでエージェントを止めることなく、決まったエラーコードですぐに失敗します。詳しくは[マニュアル](https://shellrs.com/ja/docs/external-cli)をご覧ください。

## ソースからビルド

先に [rustup](https://rustup.rs) をインストールしてください。リポジトリの `rust-toolchain.toml` で Rust 1.100.1 に固定されており、最初のビルドで rustup が自動でインストールします。

```sh
git clone https://github.com/since2006/shell-rs.git
cd shell-rs
cargo run
```

初回は GPUI 全体をコンパイルするので、しばらく時間がかかります。Linux で必要なシステムパッケージとテストの方法は[開発とテスト](docs/development.md)（中国語）をご覧ください。

## ドキュメント

ユーザーマニュアルと更新履歴（英語）以外のドキュメントは、今のところ中国語のみです：

- [ユーザーマニュアル](https://shellrs.com/ja/docs)：すべての機能の詳しい説明とショートカット（ソースは [docs/manual](docs/manual/)）
- [開発とテスト](docs/development.md)：ビルド、テスト、データフォルダー
- [リリース手順](docs/release.md)：パッケージング、署名、アップデートの公開
- [更新履歴](CHANGELOG.md)

## ロードマップ

まだ実装していないもの：

- SFTP のフォルダー同期、フィルター、フォルダーツリー
- 再起動後も Dock のレイアウトを保持する
- 踏み台とプロキシの併用、HTTPS プロキシ
- 外部 CLI でのポートフォワーディングと認証情報の管理
- Windows インストーラーのコード署名

## コントリビュート

[Issue](https://github.com/since2006/shell-rs/issues) と Pull Request を歓迎します。アーキテクチャの説明とコードの規約は [CLAUDE.md](CLAUDE.md)（中国語）にあります。変更を送る前に、次の 3 つが通ることを確認してください：

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## ShellRS を支援する

ShellRS が役に立ったら、[GitHub Sponsors で開発を支援](https://github.com/sponsors/since2006)していただけるとうれしいです。ご支援は、継続的なメンテナンス、不具合の修正、新機能の開発に役立てられます。ShellRS へのご支援に感謝します！

## 謝辞

- [GPUI](https://github.com/zed-industries/zed)（Zed）と [gpui-kit](https://gpui-kit.com)：UI フレームワーク
- [russh](https://github.com/Eugeny/russh) と [russh-sftp](https://github.com/AspectUnk/russh-sftp)：SSH と SFTP
- [alacritty_terminal](https://crates.io/crates/alacritty_terminal) と [portable-pty](https://crates.io/crates/portable-pty)：ターミナルエミュレーションとローカル PTY
- [ConPTY](https://github.com/microsoft/terminal)（Windows Terminal）：Windows でローカルターミナルが使うコンソールホスト。`shellrs.exe` の隣の `conpty.dll` と `OpenConsole.exe`（MIT）
- [keyring](https://crates.io/crates/keyring)：システムのキーチェーン
- [Lucide](https://lucide.dev)：UI のアイコン（ISC）
- [Simple Icons](https://simpleicons.org)：OS バッジと右サイドバーの Docker ツールのロゴ（CC0）
- [Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme)：SFTP ファイル一覧のカラーアイコン（MIT）
- [Win11 Icon Theme](https://github.com/yeyushengfan258/Win11-icon-theme)：SFTP ファイル一覧の「クラシックカラー」アイコン、変更あり（GPL-3.0）
- [Termark](https://www.termark.app/)、[WinSCP](https://winscp.net)、Xshell：操作設計の手本

## ライセンス

ShellRS は [GNU 一般公衆利用許諾書 第 3 版（GPL-3.0）](LICENSE)のもとで公開しています。商用を含め、自由に使用、改変、再配布できますが、改変した版を配布する場合は、完全なソースコードを同じく GPL-3.0 で公開する必要があります。同期コア [`crates/shellrs-sync`](crates/shellrs-sync) は [MIT ライセンス](crates/shellrs-sync/LICENSE)で公開しています。
