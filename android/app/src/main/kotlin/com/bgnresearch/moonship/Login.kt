package com.bgnresearch.moonship

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ConnectionCard
import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.NetworkProxy
import com.bgnresearch.moonship.bridge.ProxyKind
import com.bgnresearch.moonship.bridge.SSH
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal suspend fun Context.document(uri: Uri, maximum: Int): ByteArray = withContext(Dispatchers.IO) {
    if (uri.scheme != "content") throw LinkException(Failure.CannotRead)
    val input = contentResolver.openInputStream(uri) ?: throw LinkException(Failure.CannotRead)
    input.use {
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(16 * 1024)
        while (true) {
            val n = it.read(buffer)
            if (n <= 0) break
            if (out.size() + n > maximum) throw LinkException(Failure.Overflow)
            out.write(buffer, 0, n)
        }
        out.toByteArray()
    }
}

internal fun Context.copy(text: String) {
    getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("Moonship", text))
}

/** The same, and whether the system took it: it hands over no more than a megabyte. */
internal fun Context.copies(text: String): Boolean = try {
    copy(text)
    true
} catch (_: RuntimeException) {
    false
}

/** Hands [text] to an app that the person chooses. False where it is too long: the system hands over no more than a megabyte. */
internal fun Context.share(text: String): Boolean = try {
    startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null))
    true
} catch (_: RuntimeException) {
    false
}

internal fun Context.pasted(): String? {
    val clip = getSystemService(ClipboardManager::class.java)?.primaryClip ?: return null
    return if (clip.itemCount == 0) null else clip.getItemAt(0).text?.toString()
}

internal fun likelyLocal(value: String): Boolean {
    val host = value.lowercase().removeSurrounding("[", "]").trimEnd('.')
    if (':' in host) return host.startsWith("fc") || host.startsWith("fd") || host.startsWith("fe80:")
    if ('.' !in host || host.endsWith(".local") || host.endsWith(".lan")) return true
    val numbers = host.split('.').mapNotNull(String::toIntOrNull)
    if (numbers.size != 4) return false
    return numbers[0] == 10 || numbers[0] == 172 && numbers[1] in 16..31 ||
        numbers[0] == 192 && numbers[1] == 168 || numbers[0] == 169 && numbers[1] == 254
}

internal fun Profile.needsLan() = if (proxy != null) likelyLocal(proxy.host)
    else jump == null && (addresses + directAddresses).any(::likelyLocal)

internal class Address(
    val existing: Computer? = null, initialHost: String = "", initialPort: Int = 22, initialUser: String = "",
) : TaskPanel() {
    private val originalIdentity = AddressReview(existing)
    private var verifiedHop: AddressReview? = null
    private val prior = existing?.profile
    private val original = prior ?: Profile("", Endpoint(initialHost, initialUser, initialPort))
    var address by mutableStateOf(original.endpoint.host)
    var user by mutableStateOf(original.endpoint.user)
    var port by mutableStateOf(original.endpoint.port.toString())
    var name by mutableStateOf(original.name)
    var alternate by mutableStateOf(original.alternate)
    var mode by mutableStateOf(original.mode)
    var session by mutableStateOf(original.session)
    var launch by mutableStateOf(original.automatic)
    var prefer by mutableStateOf(original.preferDirect)
    /** What is set differently from how most computers are reached is in sight. */
    val special = !original.simpleRoute || alternate.isNotEmpty() || mode != Mode.Moonship || original.endpoint.port != 22
    var method by mutableStateOf(
        if (original.jump != null) "jump" else original.proxy?.kind?.name ?: "none",
    )
    var jump by mutableStateOf(original.jump)
    var proxyHost by mutableStateOf(original.proxy?.host.orEmpty())
    var proxyPort by mutableStateOf(original.proxy?.port?.toString() ?: "1080")
    var proxyUser by mutableStateOf(original.proxy?.username.orEmpty())
    val proxyPassword = TextFieldState(original.proxy?.password.orEmpty())
    var review by mutableStateOf<Profile?>(null)
        private set

    fun candidate(): Profile? {
        val endpoint = Endpoint(address.trim(), user.trim(), port.toIntOrNull() ?: return null)
        val known = prior?.endpoint?.copy(fingerprints = emptyList()) == endpoint
        // One that was only reached over another so far stays the computer it is: whatever answers at the address has to be that one.
        val gains = prior != null && !prior.own
        val proxy = ProxyKind.entries.firstOrNull { it.name == method }?.let {
            NetworkProxy(it, proxyHost.trim(), proxyPort.toIntOrNull() ?: return null,
                proxyUser, proxyPassword.text.toString())
        }
        val via = if (method == "jump") jump ?: return null else null
        val keep = (known || gains) && prior.mode == mode
        val changed = original.copy(
            endpoint = if (known) endpoint.copy(fingerprints = original.endpoint.fingerprints) else endpoint,
            // What was written for it stays with it, but never with another user of it.
            kept = if (gains) original.account else original.kept.takeIf { endpoint.user == original.endpoint.user },
            name = name.trim().ifBlank { endpoint.networkHost }, alternate = alternate.trim(),
            session = session.trim(), mode = mode, automatic = launch, preferDirect = prefer,
            proxy = proxy, jump = via, route = Route.Automatic,
            login = original.login.takeIf { known },
            installation = original.installation.takeIf { keep },
            keeper = original.keeper.takeIf { keep },
            selected = original.selected.takeIf { keep },
            direct = original.direct.takeIf { keep && proxy == null && via == null },
            // Another computer may answer at another address: it says anew where the road finds it.
            link = original.link.takeIf { known && keep && proxy == null && via == null },
            receipts = original.receipts.takeIf { keep }.orEmpty(),
        )
        return changed.takeIf { it.valid && it.endpoint.valid }
    }

    fun check(fleet: Fleet, value: Profile) {
        run(onError = {
            problem = it.failure().message()
        }) {
            originalIdentity.check(fleet, this)
            val jumpReview = value.jump?.let { id ->
                AddressReview(fleet.lookup(id) ?: throw LinkException(Failure.Conflict))
            }
            val pin = fleet.dialer(value).fingerprint()
            originalIdentity.check(fleet, this)
            jumpReview?.check(fleet, this)
            verifiedHop = jumpReview
            val priorPins = value.endpoint.fingerprints
            if (priorPins.isNotEmpty() && pin !in priorPins) throw LinkException(Failure.Identity)
            if (pin in priorPins) fleet.open(SignIn(value, existing, hop = verifiedHop))
            else review = value.copy(endpoint = value.endpoint.copy(fingerprints = listOf(pin)))
        }
    }

    fun trust(fleet: Fleet, verified: Profile) {
        if (verified !== review) return
        try {
            originalIdentity.check(fleet, this)
            verifiedHop?.check(fleet, this)
            fleet.open(SignIn(verified, existing, hop = verifiedHop))
        } catch (_: LinkException) {
            cancelReview()
            problem = R.string.pair_saved_changed
        }
    }

    fun cancelReview() { review = null; verifiedHop = null }
}

internal class SignIn(
    val profile: Profile,
    val existing: Computer? = null,
    private val hop: AddressReview? = null,
    private val card: ConnectionCard.SSH? = null,
) : TaskPanel() {
    private val originalIdentity = AddressReview(existing)

    private fun checkReview(fleet: Fleet) {
        originalIdentity.check(fleet, this)
        if (profile.jump != null && hop == null) throw LinkException(Failure.Conflict)
        hop?.check(fleet, this)
        if (card != null && card.review(fleet.saved.map { it.profile }).saved != null)
            throw LinkException(Failure.Conflict)
    }

    var usingKey by mutableStateOf(profile.login?.isKey == true)
    var remember by mutableStateOf(profile.login != null)
    val password = TextFieldState()
    val passphrase = TextFieldState()
    var privateKey by mutableStateOf<ByteArray?>(null)
        private set
    var publicKey by mutableStateOf<String?>(null)
        private set
    private var generated: Credential? = null
    var offerShell by mutableStateOf(false)
    val canContinue get() = if (usingKey) generated != null && remember || privateKey != null
        else password.text.isNotEmpty()

    fun import(context: Context, uri: Uri) {
        run {
            val raw = context.document(uri, 128 * 1024)
            if (raw.isEmpty()) throw LinkException(Failure.BadKey)
            privateKey?.fill(0)
            privateKey = raw
            generated = null
            publicKey = null
        }
    }

    fun generate() {
        run {
            val (key, text) = SSH.generateKey()
            privateKey?.fill(0)
            privateKey = null
            generated = key
            publicKey = text.trim()
            remember = true
        }
    }

    fun connect(fleet: Fleet, shell: Boolean = false) {
        if (!canContinue) return
        run(onError = { error ->
            offerShell = profile.isBridge && !shell &&
                error.failure() in listOf(Failure.Incompatible, Failure.Ended, Failure.Channel)
            problem = when {
                offerShell -> R.string.login_unsupported
                error.failure() == Failure.Authentication -> R.string.net_refused_login
                // The one that is wanted is known, and is reached over another so far: there is nothing to add again.
                error.failure() == Failure.Installation && existing?.profile?.own == false -> R.string.alternate_untrusted
                else -> error.failure().message()
            }
        }) {
            checkReview(fleet)
            val credential = if (usingKey) generated ?: Credential.key(
                privateKey ?: throw LinkException(Failure.BadKey), passphrase.text.toString(),
            ) else Credential.password(password.text.toString())
            val value = if (shell) profile.resetKeeper().copy(
                mode = Mode.Shell, direct = null, link = null, installation = null, route = Route.SSH,
            ) else profile
            // Whoever does not keep the sign-in is asked for it again: the road would let this phone in without.
            val saved = value.copy(login = credential.takeIf { remember }, link = value.link.takeIf { remember || value.direct != null })
            val ready = reached { fleet.dialer(saved, credential).overSSH() }
            try {
                checkReview(fleet)
                val updated = existing?.let { saved.keepActivity(it.profile) } ?: saved
                fleet.accept(updated, credential.takeUnless { remember }, ready)
            } catch (error: Throwable) {
                ready?.close()
                throw error
            }
        }
    }

    override fun close() {
        super.close()
        privateKey?.fill(0)
        privateKey = null
        generated = null
        password.edit { replace(0, length, "") }
        passphrase.edit { replace(0, length, "") }
    }
}

/** What only some want to know or to choose, under a row that opens it. */
@Composable
internal fun Fold(tag: String, open: Boolean = false, content: @Composable () -> Unit) {
    var shown by rememberSaveable { mutableStateOf(open) }
    val state = t(if (shown) R.string.home_unfolded else R.string.home_folded)
    Group {
        Detail(t(R.string.net_details), Modifier.semantics { stateDescription = state }.testTag(tag), icon = G.SlidersHorizontal,
            end = { Glyph(if (shown) G.ChevronUp else G.ChevronDown, tint = ink.quiet) }) { shown = !shown }
    }
    if (shown) content()
}

/** The key by which this phone knows the computer again, and how it is seen on the computer itself. It stands only where somebody opened the details. */
@Composable
internal fun Fingerprints(value: Profile) = Group {
    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
        Text(t(R.string.fingerprint), color = ink.muted, style = MaterialTheme.typography.labelLarge)
        SelectionContainer {
            Text(value.endpoint.fingerprints.joinToString("\n"), Modifier.testTag("host-key"), fontFamily = FontFamily.Monospace, fontSize = 15.sp, lineHeight = 23.sp)
        }
        Text(t(R.string.fingerprint_hint), color = ink.muted, style = MaterialTheme.typography.labelLarge)
        SelectionContainer { Text(SHOW_KEYS, fontFamily = FontFamily.Monospace, fontSize = 13.sp, lineHeight = 19.sp) }
    }
}

/** Says the keys of the computer that it is typed on, each as it stands here. */
private const val SHOW_KEYS = "for k in /etc/ssh/ssh_host_*_key.pub; do ssh-keygen -lf \"\$k\"; done"

@Composable
internal fun AddressForm(fleet: Fleet, form: Address) {
    val local = localNetwork()
    val verified = form.review
    if (verified != null) {
        androidx.activity.compose.BackHandler { form.cancelReview() }
        UnknownComputer(verified, form::cancelReview) { form.trust(fleet, verified) }
        return
    }
    val item = form.candidate()
    val prior = form.existing?.profile
    Page(t(if (prior == null) R.string.net_way_address else R.string.net_address), fleet::back, prior?.let { visibleText(it.name) }) {
        Field(form.address, t(R.string.net_address), Modifier.testTag("ssh-host"), G.Server,
            keyboard = KeyboardType.Uri, enabled = !form.busy) { form.address = it }
        Field(form.user, t(R.string.username), Modifier.testTag("ssh-user"), enabled = !form.busy) { form.user = it }
        ErrorNote(form.problem?.let { t(it) })
        if (form.silent && item?.simpleRoute == true) {
            TailnetOffer(fleet, item.addresses)
            GoesOn(fleet, form) { form.check(fleet, item) }
        }
        Action(t(R.string.continue_action), icon = G.ArrowRight, modifier = Modifier.testTag("probe-host"),
            enabled = item != null, busy = form.busy) {
            if (item != null) {
                if (item.needsLan() || item.jump?.let(fleet::lookup)?.profile?.needsLan() == true) {
                    local { form.check(fleet, item) }
                } else form.check(fleet, item)
            }
        }
        Fold("ssh-details", form.special) { AddressDetails(fleet, form) }
    }
}

/** Whether what answers at an address that is new to this phone is the person's own computer. What it proves itself with stands under Details. */
@Composable
internal fun UnknownComputer(found: Profile, cancel: () -> Unit, trust: () -> Unit) = Page(t(R.string.fingerprint_title), cancel) {
    CopyText(t(here(R.string.net_unknown, R.string.net_unknown_tablet), found.endpoint.networkHost), Modifier.testTag("unknown-host"))
    Action(t(R.string.connect), icon = G.LogIn, modifier = Modifier.testTag("trust-host"), onClick = trust)
    Action(t(R.string.cancel), secondary = true, onClick = cancel)
    Fold("unknown-details") { Fingerprints(found) }
}

/** How the computer is reached where that is not as with most: the port, what runs there, and the way to it. */
@Composable
private fun AddressDetails(fleet: Fleet, form: Address) {
    // Of one that is reached over another so far it is known what it is called and what runs there.
    val known = form.existing?.profile?.own == false
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        if (!known) Field(form.name, t(R.string.server_name), Modifier.weight(1f), enabled = !form.busy) { form.name = it }
        Field(form.port, t(R.string.port), (if (known) Modifier.weight(1f) else Modifier.width(if (largeText) 138.dp else 98.dp)).testTag("ssh-port"),
            keyboard = KeyboardType.Number, enabled = !form.busy) { form.port = it.filter(Char::isDigit).take(5) }
    }
    if (!known) Kinds(form)
    Routes(fleet, form)
}

/** What runs there. */
@Composable
private fun Kinds(form: Address) {
    Section(t(R.string.connection_type))
    Group {
        for (mode in Mode.entries) {
            if (mode != Mode.Moonship) Rule()
            val title = when (mode) {
                Mode.Moonship -> t(R.string.mode_moonship)
                Mode.Shell -> t(R.string.mode_shell)
                else -> mode.label
            }
            val hint = when (mode) {
                Mode.Moonship -> t(R.string.mode_moonship_hint)
                Mode.Shell -> t(R.string.mode_shell_hint)
                else -> if (form.mode == mode) t(R.string.mode_session_hint, mode.label) else null
            }
            Detail(title, subtitle = hint, icon = if (mode == Mode.Moonship) G.LayoutGrid else G.Terminal,
                hint = false, enabled = !form.busy, end = {
                    if (form.mode == mode) Glyph(G.Check)
                }) { form.mode = mode }
        }
    }
    if (form.mode.multiplexer) Field(form.session, t(R.string.session_name)) { form.session = it }
    Group {
        Toggle(t(R.string.connect_on_launch), form.launch, icon = G.Plug) { form.launch = it }
        if (form.mode == Mode.Moonship && form.method == "none") {
            Rule()
            Toggle(t(R.string.route_prefer), form.prefer, subtitle = t(R.string.route_prefer_hint), icon = G.Radio) {
                form.prefer = it
            }
        }
    }
}

@Composable
private fun Routes(fleet: Fleet, form: Address) {
    Field(form.alternate, t(R.string.address_alt), keyboard = KeyboardType.Uri) { form.alternate = it }
    Section(t(R.string.connection_route))
    Group {
        val route = listOf("none" to t(R.string.route_basic), "jump" to t(R.string.route_jump)) +
            ProxyKind.entries.map { it.name to it.name }
        route.forEachIndexed { index, (kind, title) ->
            if (index > 0) Rule()
            Detail(title, icon = G.Network, hint = false, end = { if (kind == form.method) Glyph(G.Check) }) {
                form.method = kind
            }
        }
    }
    when (form.method) {
        "none" -> Unit
        "jump" -> {
            CopyText(t(R.string.route_jump_hint))
            Group {
                val choices = fleet.saved.filter { it !== form.existing && it.profile.simpleRoute &&
                    it.profile.login != null && it.canUseSSH }
                for (host in choices) Detail(host.profile.name, subtitle = host.profile.endpoint.account, icon = G.Laptop, hint = false,
                    end = { if (form.jump == host.id) Glyph(G.Check) }) { form.jump = host.id }
                if (choices.isEmpty()) Detail(t(R.string.no_results), icon = G.CircleExclamationPoint)
            }
        }
        else -> {
            Field(form.proxyHost, t(R.string.net_address), keyboard = KeyboardType.Uri) { form.proxyHost = it }
            Field(form.proxyPort, t(R.string.port), keyboard = KeyboardType.Number) {
                form.proxyPort = it.filter(Char::isDigit).take(5)
            }
            Field(form.proxyUser, t(R.string.route_proxy_user)) { form.proxyUser = it }
            Secret(form.proxyPassword, t(R.string.route_proxy_password))
            CopyText(t(R.string.route_proxy_hint))
        }
    }
}

@Composable
internal fun LoginForm(fleet: Fleet, form: SignIn) {
    val local = localNetwork()
    val value = form.profile
    Page(t(R.string.sign_in), fleet::back, visibleText(value.name)) {
        CopyText(value.endpoint.account, Modifier.testTag("login-account"))
        if (!form.usingKey) Secret(form.password, t(R.string.password), Modifier.testTag("ssh-password"), !form.busy)
        else LoginKey(fleet, form)
        Group {
            Toggle(t(R.string.remember_login), form.remember, subtitle = t(R.string.remember_hint), icon = G.LockKeyhole,
                enabled = !form.busy) { form.remember = it }
        }
        if (form.usingKey && form.publicKey != null && !form.remember) CopyText(t(R.string.remember_generated))
        ErrorNote(form.problem?.let { t(it) })
        if (form.silent && value.simpleRoute) {
            TailnetOffer(fleet, value.addresses)
            GoesOn(fleet, form) { form.connect(fleet) }
        }
        Action(t(R.string.connect), icon = G.LogIn, modifier = Modifier.testTag("login"), enabled = form.canContinue, busy = form.busy) {
            if (value.needsLan()) local { form.connect(fleet) } else form.connect(fleet)
        }
        if (form.offerShell && form.existing == null) Action(
            t(R.string.use_ssh_shell), icon = G.Terminal, enabled = !form.busy, secondary = true,
        ) { form.connect(fleet, shell = true) }
        Fold("login-details", form.usingKey) {
            Group {
                Toggle(t(R.string.login_with_key), form.usingKey, Modifier.testTag("login-key"), subtitle = t(R.string.private_key_hint), icon = G.KeyRound,
                    enabled = !form.busy) { form.usingKey = it; form.problem = null }
            }
        }
    }
}

/** Signing in with a key of the person's own, or with one that is made here. */
@Composable
private fun LoginKey(fleet: Fleet, form: SignIn) {
    val context = LocalContext.current
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it != null) form.import(context.applicationContext, it)
    }
    Group {
        Detail(t(if (form.privateKey == null) R.string.private_key_file else R.string.private_key_loaded), icon = G.File, enabled = !form.busy) { picker.launch(arrayOf("*/*")) }
        Rule()
        Detail(t(R.string.create_key), icon = G.KeyRound, enabled = !form.busy) { form.generate() }
    }
    if (form.privateKey != null) Secret(form.passphrase, t(R.string.passphrase))
    form.publicKey?.let { key ->
        Section(t(R.string.public_key))
        CopyText(t(R.string.public_key_hint, form.profile.endpoint.user))
        SelectionContainer { Text(key, fontSize = 14.sp, fontFamily = FontFamily.Monospace) }
        Action(t(R.string.copy_public_key), icon = G.Copy, secondary = true) {
            context.copy(key)
            fleet.notice = R.string.copied
        }
    }
}
