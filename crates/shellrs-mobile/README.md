# shellrs-mobile

The core of the ShellRS iOS and Android apps: the desktop app's own
connection and SFTP code (`crates/shellrs-ssh`), its saved hosts and sync
(`crates/shellrs-hosts`), AI 助手 (`crates/shellrs-assistant`) and the
reading of a host's load (`crates/shellrs-monitor`) behind one interface,
which Swift and Kotlin bindings are generated from with
[UniFFI](https://mozilla.github.io/uniffi-rs/).
This interface is the one the apps rely on and is kept stable; the cores
under it change as the desktop needs. MIT licensed.

It keeps the saved hosts, groups and credentials in the desktop's own
database, their passwords in the app's keychain, and syncs them with the
user's other devices as the desktop does. It logs in (passwords, private
keys, keyboard-interactive, jump hosts, HTTP and SOCKS5 proxies), checks
host keys against the app's own `known_hosts`, opens terminals and SFTP
sessions on one connection, runs commands and transfers files with resume.
It has no words: questions and failures are typed, and the app words them
in its own language.

## Building

| Platform | Command | Output in `target/mobile/` |
|---|---|---|
| iOS | `scripts/build-ios.sh` | `ios/ShellRSCore.xcframework` (iPhones, and the simulator on Apple silicon), `ios/Sources/ShellRSCore.swift` |
| Android | `scripts/build-android.sh` | `android/jniLibs/{arm64-v8a,x86_64}/libshellrs_mobile.so`, `android/kotlin/` |

- **iOS** needs Xcode and
  `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`. Add the
  xcframework and the Swift file to the app's target; nothing else links
  with it. `IPHONEOS_DEPLOYMENT_TARGET` sets the oldest iOS, 15.0 unless set.
- **Android** needs the NDK r28 or later (`ANDROID_NDK_HOME`), which lays the
  libraries out for 16 KB pages as Google Play asks, `cargo install cargo-ndk`
  and `rustup target add aarch64-linux-android x86_64-linux-android`. Copy
  `jniLibs` to `app/src/main/jniLibs` and the Kotlin sources into the app's.
  They need `net.java.dev.jna:jna:5.x@aar` and
  `org.jetbrains.kotlinx:kotlinx-coroutines-core`. `ANDROID_PLATFORM` sets
  the oldest Android, API level 24 unless set.
- **Android, HTTPS.** WebDAV servers, S3 buckets and AI 助手's model
  services have their certificates checked by Android's own
  `TrustManager`, the one OkHttp uses: native code reaches it only through
  the JVM. Call `Tls.setUp(applicationContext)` once before the core syncs
  or talks to a model service, and add the
  verifier's Kotlin part, `org.rustls:rustls-platform-verifier`, at the
  version `Cargo.lock` has for `rustls-platform-verifier-android`, with its
  Proguard rule, as
  [its README](https://github.com/rustls/rustls-platform-verifier#android)
  says. Without them, every sync to an `https` address and every model
  service on one fails; `http` addresses and folders need neither.

`cargo test -p shellrs-mobile` runs its tests against an SSH server in the
test process, a keychain in memory and a sync folder on disk (`cargo test`
leaves this crate out). `tests/swift/run.sh` and
`tests/kotlin/run.sh` build the generated Swift and Kotlin against a build
for the computer and run a short check with them, after the build scripts.

## Using it

```swift
final class AppKeychain: Keychain {   // On Keychain Services, one service.
    func available() -> Bool { ... }
    func get(account: String) throws -> String? { ... }
    func set(account: String, value: String) throws { ... }
    func delete(account: String) throws { ... }
}

let core = try Core(
    config: CoreConfig(dataDir: appSupport.path, deviceName: UIDevice.current.name,
                       platform: "ios", appVersion: version),
    keychain: AppKeychain())
let store = core.store()
let id = try await store.addHost(
    draft: HostDraft(name: "web", protocol: .ssh, address: "10.0.0.1", port: 22,
                     user: "root", auth: .password, route: .direct, group: nil, notes: ""),
    password: .set(value: typed), proxyPassword: .keep)
let connection = try core.connectHost(id: id)

Task {
    while let event = await connection.nextEvent() {
        switch event {
        case .prompt(let prompt):     // Ask the user, then:
            connection.answer(promptId: prompt.id, reply: .trustAndSave)
        case .connected:              // Open terminals and sessions.
            let terminal = try await connection.openTerminal(options: TerminalOptions(
                term: "xterm-256color", columns: 80, rows: 24, width: 0, height: 0))
        case .latency(let ms): break
        case .closed(let failure): break   // nil: the app disconnected.
        }
    }
}
```

- **One `Core`** per data folder, made when the app starts and kept while it
  runs. The data folder holds what the desktop's does: the database
  (`shellrs.db`, upgraded in place from an older version's, with a backup
  first), the private keys ShellRS keeps (`keys/`), the trusted host keys,
  where sync goes through (`sync.json`) and the transfers' resume records.
  A second core on the same folder fails with `DataFolderInUse`. When the
  core goes, so does everything it opened.
- **Events.** `HostStore`, `Connection`, `Terminal` and `SftpSession` each
  say what happens through `nextEvent()`, which the app awaits in a loop
  until it returns nil. Calls answer for themselves; nothing calls back
  into the app except its `Keychain`. Terminal output comes in chunks of up
  to 64 KiB; an app that falls far behind loses the oldest output and gets
  `OutputDropped` with how much.
- **One login, many channels.** Terminals, SFTP sessions and `exec` all open
  on the connection's one login, which bastion hosts allow where a second
  login would not.
- **Failures** are typed. A connection's are a chain of links, outermost
  first; word each and join them with ": ", as the desktop does. `network`
  says whether trying again may help. Links the core adds later arrive as
  `other(detail:)`.
- **A phone has no agent and no `~/.ssh`.** `noPassword` gets in only
  where the server asks for nothing, `agent` fails, and keys come from
  key credentials or files the app keeps (`key` with `keyPath`).

## Saved hosts

`core.store()` holds the hosts, groups, credentials and 命令片段, the same
as the desktop's and synced with it. Serial hosts stay on the computer they were
made on and never show here; Telnet hosts do, but connect only on the
desktop for now (`connectHost` fails with `notSsh`). So do hosts whose route
is a proxy command (`HostRoute.proxyCommand`, OpenSSH's `ProxyCommand`): a
phone runs no other programs, so connecting fails with the route failure
`proxyCommandUnsupported`; editing such a host keeps its command.

- **Memory first.** Reads are quick and never fail. Each change is in the
  store at once and written to the database there and then; what could not
  be kept comes as `StoreEvent.failed`, the change standing all the same.
  `changed` says the lists changed (here, or through sync): read them again.
- **Ids** are valid while the core runs; across launches, name a host by
  its `publicId`, which every device shares.
- **The host's mark.** Each time `connectHost` gets in, the host is asked
  what system it runs on, on a channel of its own, as the desktop asks; the
  answer goes into its `os` and comes as `changed`. A host that will not
  say keeps the mark it had.
- **Secrets go through the store.** Saving a host or a credential takes
  what to do with its password (`SecretChange`: keep, clear or set) and,
  for a key credential, its key (`KeyChange`: keep, pasted text, or a key
  `generateKey` made). The store writes the keychain and dates the change
  for sync; a secret the app writes into the keychain itself is one sync
  never hears of. A password kept as it is moves with its host to a new
  address, port or user. `savedSecret` reads one back to show it.
- **Keys** live in `keys/` in the data folder, as on the desktop: pasted,
  read from a file the user picked, or generated. `checkPrivateKey` says
  whether text is a private key and whether it needs a passphrase.
- **Connections not saved** (`core.connect` with a `Login`) read their
  password as `SecretRef.temporary(host:)`, which
  `core.setTemporaryPassword` keeps in memory, never in the keychain.
- **Trying a form.** `core.testHost(editing:draft:password:)` logs in with
  what a host form holds, as the desktop's 测试连接 does: the draft is
  checked as saving it would be, the password typed is kept in memory for
  that connection only (`nil` asks), and nothing of the host is saved. A
  credential, a proxy and the edited host's one-time codes log in with what
  is saved for them.
- **Looking at a host.** `core.watchHost(id:)` connects as `connectHost`
  does, for what the app reads on its own (`exec`) rather than a terminal
  the user opened: the host does not go to the front of the recent ones,
  and its mark is not asked again.

## 命令片段

`store.snippets()` and `store.snippetCategories()` are the desktop's
命令片段, in the same database and synced with it: categories nest as host
groups do. Both come in the desktop's order (`snippetCategories` as its
tree lists them, each followed by those in it; `snippets` the top's first,
then each category's), so the app only groups them.

- **Editing** is the desktop's forms': `addSnippet` / `updateSnippet` take a
  name, a command of one line or several (tidied as the desktop tidies it),
  a category and `runOnClick`; categories take a name and a parent, unique
  beside each other. What is wrong comes as `StoreError`
  (`snippetName`, `snippetCategoryNameTaken`, …), nothing changed. A new
  one goes last; an edited one keeps its place. The order itself is set by
  dragging on the desktop, which the apps do not do.
- **Deleting a category** deletes those in it and every snippet in them:
  `snippetsInCategory` says how many first.
- **Typing one in** is the app's: on the terminal's line in place of what
  is typed there, and with `runOnClick` run, as the desktop's terminal does.

## 历史命令

The commands a host's shell (bash, zsh or fish) kept, read as the
desktop's 历史命令 reads them (`crates/shellrs-monitor`'s `history`): run
`historyCommand(picked:)` with `Connection.exec` and hand what it printed
to `parseHistory`. It gives the history, each command once and the newest
first, the file it read and every history file the host has; `missing`
when there is none the login can read, `unsupported` with no `sh`.

- **The file to read.** When the host has several, the user may pick one:
  `store.setHistoryFile(host:file:)` keeps it with the host and syncs it,
  as the desktop does; `store.historyFile(host:)` is the one to pass to
  `historyCommand`. Only files a reading found are taken (`historyFile`
  otherwise); one no longer there reads as if none were picked.
- **Long files** are read for their last `historyLimit()` bytes:
  `truncated` says older commands are left out.

## tmux, 系统服务, 进程管理

The desktop's tools of those names, with its commands
(`crates/shellrs-monitor`'s `tmux`, `services` and `processes`): each runs
one with `Connection.exec` and hands what it printed to its parser.

- **tmux.** `tmuxCommand()` and `parseTmux`: the sessions, the one the
  terminal is in (`current`) and its tmux `client`. With no client the
  terminal is attached by typing `tmuxAttachTyped` or `tmuxNewTyped` into
  it, then reading again a moment later; with one, what is typed goes to
  the program in the pane, so run `tmuxSwitchCommand` or `tmuxNewCommand`
  beside the shell. `isTmuxName` checks a name before it is used.
  The sessions are those of the user the terminal is now: after `sudo -i`
  or `su` that is `user`, whose `uid` the commands take, or `denied` when
  the login may not see them.
- **系统服务.** `servicesCommand()` and `parseServices`: each service with
  what its state allows (`commands`, `bootCommand`), then
  `serviceControlCommand`. `serviceStatusCommand` and
  `parseServiceStatus` read one in full, `serviceLogCommand` its journal.
- **进程管理.** `processesCommand()` and a `ProcessReader` for each
  connection: the CPU shares come with its second reading. `details` has
  the rest of a process, `commandLineCommand` its command line,
  `endProcessCommand` ends it.
- **Why not.** What a command that changes something printed goes to
  `tmuxRefusal`, `serviceRefusal` or `endProcessRefusal`: nothing when it
  did it, else a `HostRefusal`. A command is `nil` for a name or an id that
  is not one. Ask before stopping, restarting or ending anything.

## Docker, 网络连接, GPU/NPU

The desktop's tools of those names too (`crates/shellrs-monitor`'s
`docker`, `connections` and `gpu`), run and read the same way.

- **Docker.** `dockerCommand()` and `parseDocker`: the containers by compose
  project, the ones of none (`standalone`), the volumes, images and
  networks with what uses each. `dockerControlCommand` starts, stops and
  restarts, a project's containers all in one command;
  `dockerRemoveCommand` removes what is not `up` or is `Unused`, never by
  force. Run both with `Connection.execWithin` and the seconds
  `dockerPatienceSeconds` gives: stopping can take ten seconds a container,
  and `exec` waits no longer than that. One that times out may still be
  under way: say so rather than that it failed. What either printed goes to `dockerRefusal`.
  `dockerInspectCommand` and `parseDockerDetails` read one in full, in
  sections whose headings and labels the app words; `dockerLogsCommand`
  its last 200 lines.
- **网络连接.** `connectionsCommand()` and `parseConnections`: the sockets
  with the processes the login may see (`owners`). A search looks in
  `search`, and in the app's own word for the state. The counts are of all
  of them, though a reading lists no more than `connectionsLimit()`.
- **GPU/NPU.** `gpuCommand()` and `parseGpu`, every few seconds while it
  shows; nothing for a host without the tools. Stop reading when
  `timedOut` says so, until the user asks. `endProcessCommand` ends a
  process here too.

## Sync

`core.sync()` syncs the store with the user's other devices through a
folder, a WebDAV server or an S3 bucket, the same as the desktop's: a phone
joins the sync a computer set up, or sets one up. The forms are checked
with `checkWebdavLogin`, `checkS3Login` and `checkNewSyncPassword`.

- **Setting up.** `inspect` says whether sync is set up at a place already;
  then `create` with a new sync password, or `join` with its password
  (`fresh` the first time). Then `syncNow`. `changeLogin`,
  `changePassword`, `removeDevice` and `turnOff` are the settings page's.
- **Setup code.** A device in sync through a server or a bucket shows
  `setupCode()` as text and as a QR code: the place and its login, sealed
  with the sync password (the desktop shows the same). Another device scans
  or pastes it and calls `joinWithSetupCode` with the sync password, typing
  nothing else. `isSyncSetupCode` tells a code from whatever else the camera
  reads; `checkSyncSetupCode` says what is wrong with one (`badSetupCode`,
  `setupCodeTooNew`) before the password is asked for. A wrong password and
  a code made before the password changed are both
  `setupCodeWrongPassword`. The code is as good as the login to whoever
  knows the sync password: show it, do not log it.
- **When to sync is the app's**: when it starts, when it comes to the
  foreground (at most once a minute), a few seconds after the user stops
  editing, and before it goes to the background if `status().hasChanges`.
  Not on a timer. Rounds wait their turn; a job beside one fails with
  `inProgress`.
- **Attention.** A round may stop for what only the user can settle
  (`SyncOutcome.attention`): a password changed elsewhere, sync reset, this
  device removed, many deletions at once, a login refused. Ask, and leave
  automatic rounds until they have; each case says what settles it.
- Passwords, passphrases and keys sync with everything else, encrypted
  with the sync password: as on the desktop, there is no switch.

## AI 助手

The desktop's AI assistant, on a connection of the app's: the core
(`crates/shellrs-assistant`) runs the conversation, the app shows it and
answers what the model calls for.

- **Model services** are in the store with the hosts, and sync with them:
  `aiProviders`, `saveAiProvider` (with the API key, which goes to the
  keychain as `ai_key:<public id>`; waits for it), `deleteAiProvider`. Each
  speaks one of three APIs (`anthropic`, `openAi`, `openAiResponses`) and
  offers one or more models, the user's own names: no service has default
  ones. `aiEndpoint` says where the requests of an address go, for the
  form to show under it; `Core.aiProviderModels` reads the models a service
  lists (刷新模型) and `Core.checkAiProvider` asks it one short question
  (测试连接), each with the key typed or the one saved.
- **A conversation**: `Core.startAssistant(start, connection)` reads the
  key and gives an `AssistantSession`; `start.model` picks one of the
  service's models, its first when none. `send` asks, with what is known of
  the host; `nextEvent` gives what happens: the text as it streams, the
  messages, the calls, the usage, how the turn ended. Conversations are
  saved in `assistant.db` in the data folder and never sync;
  `assistantConversations`, `assistantMessages` and the deletes list and
  remove them. To show a saved conversation before going on with it,
  `assistantConversation` says which service and model it used last and
  the approval it was given, and `assistantUsage` what its requests took.
  A session is attached to one connection and one model: to change either,
  `end` it and start another on the same conversation. `end` stops it at
  once (a turn going on is not saved) and `nextEvent` then returns nil.
- **Presets** (预设) are the services a form fills in, as the desktop's
  dialog offers them: `aiPresets`, `aiPresetService` (the API type and
  address), `aiPresetOf` (the preset an address is). For the services that
  list a great many models, `aiCommonModels` picks what 刷新模型 adds:
  each common family's newest generation. The app names them.
- **The model's calls** come as `toolCall` events, with whether to ask the
  user first (`needsApproval`, from the `approval` the conversation
  has) and whether the call is marked dangerous. A `readTerminal` call is
  answered by the app with the screen's text (`answerTerminal`); a
  command or a file is run on the connection by `runCall`, beside the
  shell, after the user agreed when asked; `deny` turns it down and
  `answerInserted` says the app put the command into the terminal for the
  user to run instead. `stop` stops the turn and its commands. With
  `remember`, `runCall` has the calls of the same kind not asked about
  again in the conversation: `assistantCommandKinds` says which programs
  those are, for the button to name them.
- What the model service said when it failed is in `failed`; the core
  words nothing, as everywhere else.

## 状态

How busy a host is, read as the desktop's 系统监控 reads it: the monitor
core (`crates/shellrs-monitor`) says what to ask the host and what the
answers say, the app runs the command and shows them. Linux hosts only;
any other says what it is.

- **A `StatusReader` per host.** Every few seconds, `request(nowMs)` gives
  the command to run and the parts it asks for; run the command with
  `Connection.exec` and hand what it printed to `read(parts, output,
  nowMs)`, then show `status()`. Times are the app's, in milliseconds since
  any moment it chose, the same for every call: the time since 1970 will
  do; a history point's `atMs` is the `nowMs` it was read at. `read`
  parses some hundreds of KB with the processes: call it off the main
  thread.
- **What a reading asks for** is the reader's: the system once per
  connection, the disks every 30 seconds, and with `setDetails(true)` (a
  page shows them) TCP, the processes and, every 30 seconds, systemd's
  failed units. On a new connection call `reset()`: everything is read
  again and the rates and the history start over, while what was read
  stays in `status()` until then.
- **What `status()` says**: the system, the last snapshot (load, CPU,
  memory, network, disk I/O, TCP, the processes busiest first), the disks,
  the failed units and the connection's last three minutes for the charts.
  Rates need two readings: the first of a connection, or one more than 15
  seconds after the last, has none. `mainInterface` is the interface to
  show, and `moreProcesses` says the host had more processes than
  `statusProcessLimit()`. `loadLevel` says what colour a share takes (70%
  and 90%), the same as the desktop's.
- `read` returns `unsupported` with `uname -s` for a host that is not
  Linux: stop reading it.

## Updates outside the app stores

The Android app installed from somewhere other than Google Play updates
itself from `dl.shellrs.com`, as the desktop does. `androidUpdateManifestUrl`
is where the channel's manifest is; the app downloads it and hands the bytes
to `checkAndroidUpdate` with its own version and the device's rollout draw
(a number in `0..1` drawn once and kept). The manifest is the desktop's
signed envelope, signed with the desktop's keys, its trusted comment
`shellrs-android-manifest <channel> <version>`: nothing in it is believed
before the signature checks out, and a desktop manifest is never taken for
the app's. The result is `upToDate`, `update` with the package's addresses,
size and SHA-256, or `manual` for a version this copy cannot install itself
(the person goes to the website). The app downloads and checks the package,
and Android installs it only over an app signed by the same key.
`extraKeys` is for a debug build trying updates against a server of its own;
a release build passes none. An app from a store updates through the store
and calls none of this.

## Threads

- Every method may be called from any thread. The ones that are not `async`
  never wait; the `async` ones run on the core's own threads.
- The `Keychain` is called on one of those threads, and may take its time,
  but must never wait for the main thread, Face ID or a dialog there:
  throw `unavailable` instead. A connection without its saved password
  asks for it through a prompt.
- `Core(config:keychain:)` opens the database on the calling thread, which
  takes a moment, longer when it upgrades one.
- **Ending things.** `connection.disconnect()`, `terminal.end()` and
  `session.end()` end them at once, and their `nextEvent()` returns nil.
  Do that rather than counting on the objects being freed: a call waiting
  on an object (such as the event loop's `nextEvent()`) holds it, so letting
  go of it does not end it. (They are not named `close`: Kotlin's
  `AutoCloseable.close()` only frees the handle.)
- **Cancelling.** Cancelling a Kotlin coroutine stops the call it waits on.
  Cancelling a Swift `Task` does not (UniFFI does not pass it on yet): the
  call returns when it is done, so end the object to stop it sooner.

## Foreground and background

iOS suspends an app soon after it goes to the background, and Android may
too; the server then drops its connections after its keepalive gives up.

- When the app comes back to the foreground, or the network changes, call
  `checkAlive()` on each connection. It answers with the round trip, or
  fails at once for a connection that no longer works, which then closes
  with `network` set. Without it, a dead connection is noticed only after
  its keepalive, up to 90 seconds.
- A closed connection stays closed: connect again with a new `Connection`.
  A shell does not survive this; a terminal starts a new one.
- A transfer reconnects its channel on its own while its connection is up.
  When the connection is gone, start the same transfer again on a new
  session: files continue where they stopped, from the resume records in
  the data folder.
- On iOS-only IPv6 networks (NAT64), an IPv4 address is reached through the
  network's NAT64 prefix, as App Review tests.
