// The Kotlin interface builds and works: a core keeps a host with its
// password in the app's keychain, makes a key credential, checks sync's
// forms, keeps a model service of AI 助手 with its key, reads 状态's answer
// from a host that is not Linux, and connects to a closed port and fails,
// typed as the network.
// `run.sh` runs it on this computer's JVM.
import com.shellrs.core.*
import java.nio.file.Files
import java.util.concurrent.ConcurrentHashMap
import kotlin.system.exitProcess
import kotlinx.coroutines.runBlocking

/** The keychain, in memory. */
class MemoryKeychain : Keychain {
    val secrets = ConcurrentHashMap<String, String>()

    override fun available(): Boolean = true

    override fun get(account: String): String? = secrets[account]

    override fun set(account: String, value: String) {
        secrets[account] = value
    }

    override fun delete(account: String) {
        secrets.remove(account)
    }
}

fun check(condition: Boolean, message: () -> String) {
    if (!condition) {
        System.err.println("FAILED: ${message()}")
        exitProcess(1)
    }
}

fun main() = runBlocking {
    val folder = Files.createTempDirectory("shellrs-kotlin")
    val config = CoreConfig(folder.toString(), "Kotlin", "android", "0.0.0")
    val keychain = MemoryKeychain()
    val core = Core(config, keychain)

    try {
        Core(config, keychain)
        check(false) { "a second core ran on the same folder" }
    } catch (_: CoreException.DataFolderInUse) {}

    // A host, its password in the keychain under the desktop's account.
    val store = core.store()
    val id = store.addHost(
        HostDraft("web", HostProtocol.Ssh, "10.0.0.1", 22u, "root", HostAuth.Password, HostRoute.Direct, null, ""),
        SecretChange.Set("hunter2"),
        SecretChange.Keep,
    )
    check(store.hosts().map { it.id } == listOf(id)) { "the host is not listed" }
    check(keychain.secrets["password:root@10.0.0.1:22"] == "hunter2") { "no password" }
    check(store.nextEvent() == StoreEvent.Changed) { "no change said" }
    try {
        store.addHost(
            HostDraft("", HostProtocol.Ssh, " ", 22u, "", HostAuth.NoPassword, HostRoute.Direct, null, ""),
            SecretChange.Keep,
            SecretChange.Keep,
        )
        check(false) { "a host without an address was saved" }
    } catch (error: StoreException.Host) {
        check(error.problem == HostProblem.ADDRESS) { "not the address: ${error.problem}" }
    }

    // A key credential, its key made here.
    val key = store.generateKey(KeyAlgorithm.ED25519)
    check(key.publicKey("phone").startsWith("ssh-ed25519 ")) { "not an Ed25519 key" }
    val credential = store.addCredential(
        CredentialDraft("phone", CredentialKind.KEY, "deploy"),
        KeyChange.Generated(key, null),
        SecretChange.Keep,
    )
    check(store.credentials().map { it.id } == listOf(credential)) { "the credential is not listed" }
    try {
        checkPrivateKey(key.publicKey(""))
        check(false) { "a public key passed for a private one" }
    } catch (_: KeyProblem.PublicKey) {}

    // Sync's forms.
    check(checkNewSyncPassword("short", "short") == PasswordProblem.TOO_SHORT) { "short passed" }
    check(randomSyncPassword().length == 23) { "not a password in groups of five" }
    try {
        checkWebdavLogin("not a url", "me", "secret")
        check(false) { "a bad address passed" }
    } catch (_: LoginProblem.UrlInvalid) {}
    check(core.sync().status().location == null) { "sync is on" }
    // A setup code is told from other text, and a newer one from a bad one.
    check(!isSyncSetupCode("https://example.com/")) { "an address passed for a setup code" }
    check(isSyncSetupCode("shellrs-sync:U1JTQwI")) { "a setup code was not seen" }
    try {
        checkSyncSetupCode("shellrs-sync:U1JTQwI")
        check(false) { "a newer setup code passed" }
    } catch (_: SyncFailure.SetupCodeTooNew) {}
    try {
        core.sync().setupCode()
        check(false) { "a setup code without sync" }
    } catch (_: SyncFailure.NotSetUp) {}
    try {
        core.sync().joinWithSetupCode("not a code", "a sync password")
        check(false) { "joined with no setup code" }
    } catch (_: SyncFailure.BadSetupCode) {}

    // The Android app's updates outside Google Play: where the manifest is, and nothing unsigned believed.
    check(androidUpdateManifestUrl(UpdateChannel.STABLE) == "https://dl.shellrs.com/update/android/v1/stable.json") {
        "the manifest moved"
    }
    try {
        checkAndroidUpdate("{}".toByteArray(), UpdateChannel.STABLE, "0.1.0", 0.5, emptyList())
        check(false) { "an unsigned manifest passed" }
    } catch (_: UpdateFailure.BadManifest) {}

    // AI 助手: a model service with its key in the keychain, the presets, a command's programs.
    val provider = store.saveAiProvider(
        null,
        AiProviderDraft("DeepSeek", AiProtocol.OPEN_AI, "https://api.deepseek.com", listOf("deepseek-chat")),
        "sk-test",
    )
    check(keychain.secrets["ai_key:$provider"] == "sk-test") { "no API key" }
    check(aiPresetOf("https://api.deepseek.com/v1") == AiPreset.DEEP_SEEK) { "the preset is not known" }
    check(aiPresetService(AiPreset.OPEN_AI)?.protocol == AiProtocol.OPEN_AI_RESPONSES) { "OpenAI is not on Responses" }
    check(assistantCommandKinds("sudo systemctl restart nginx") == listOf("sudo systemctl")) { "not its programs" }
    check(core.assistantConversation("none") == null) { "a conversation out of nowhere" }

    // 状态's readings: what to ask for, and what a host that is not Linux says.
    val reader = StatusReader()
    reader.setDetails(true)
    val request = reader.request(1_000uL)
    check(request.parts == StatusParts(true, true, true, true)) { "not everything asked for" }
    check(request.command.startsWith("sh -c '")) { "not one sh -c" }
    check(
        reader.read(request.parts, "@@unsupported\nDarwin\n".toByteArray(), 1_000uL) ==
            StatusOutcome.Unsupported("Darwin")
    ) { "a Mac read as Linux" }
    check(reader.status().snapshot == null) { "a snapshot out of nowhere" }
    check(loadLevel(90.0) == LoadLevel.CRITICAL) { "90% is not critical" }

    // Nothing listens on port 1.
    val connection = core.connect(
        Login("127.0.0.1", 1u, "nobody", LoginMethod.NO_PASSWORD, null, SecretRef.Temporary(1u), Route.Direct)
    )
    var failure: Failure? = null
    while (true) {
        val event = connection.nextEvent() ?: break
        if (event is ConnectionEvent.Closed) failure = event.failure
    }
    check(failure?.network == true) { "not a network failure: $failure" }
    check(failure?.links?.first() == FailureLink.Connect(ConnectError.Unreachable("127.0.0.1", 1u))) {
        "not unreachable: $failure"
    }

    try {
        connection.exec("true")
        check(false) { "a closed connection ran a command" }
    } catch (_: SshException.NotConnected) {}

    check(accountFor(SecretRef.Password("root", "10.0.0.1", 22u)) == "password:root@10.0.0.1:22") {
        "the keychain account is not the desktop's"
    }

    // Kotlin's own close() frees the core at once.
    core.close()
    folder.toFile().deleteRecursively()
    println("ok: ${failure!!.links}")
}
