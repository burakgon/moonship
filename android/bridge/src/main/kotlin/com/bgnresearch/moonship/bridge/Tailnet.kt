package com.bgnresearch.moonship.bridge

import android.util.Base64
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject

/** This app in the person's Tailscale network, by itself: without Tailscale's own app and without a VPN (ADR-0077). A connection to a computer of that network goes this
 * way once the app is in it, and as any other while it is not. */
object Tailnet {
    enum class Stands(internal val word: String) {
        Off("off"), Starting("starting"),
        /** A person signs in at [State.url]. */
        SignIn("signIn"),
        /** Somebody who runs the network has to let this phone in. */
        Approval("approval"),
        /** The network has Tailnet Lock: [State.command] lets the phone in, on a computer that may sign. */
        Locked("locked"),
        /** The sign-in has run out. */
        Expired("expired"),
        On("on"),
        /** It did not begin, for [State.why]. */
        Failed("failed"),
    }

    data class Machine(val id: String, val name: String, val host: String, val address: String, val system: String, val online: Boolean)

    data class State(
        val serial: Long = 0,
        val stands: Stands = Stands.Off,
        val url: String = "",
        val signedIn: Boolean = false,
        val account: String = "",
        val network: String = "",
        /** This phone's own in the network. */
        val name: String = "",
        val address: String = "",
        val why: String = "",
        val command: String = "",
        val computers: List<Machine> = emptyList(),
    )

    /** [folder] is the app's own and in no backup, [key] 32 bytes that its vault keeps, [name] what the phone is to be called there. [control] is for tests alone. */
    class Setup(val folder: File, val key: ByteArray, val name: String, val control: String = "")

    private val told = MutableStateFlow(State())
    val state: StateFlow<State> = told.asStateFlow()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    /** What begins and ends it goes one after another. */
    private val steps = Mutex()
    private var following: Job? = null

    /** Whose sign-in is kept there; nothing is started. */
    suspend fun known(setup: Setup) = step("known", setup)

    /** Returns at once: [state] tells how it goes, and where a person signs in if nobody has. */
    suspend fun start(setup: Setup) {
        step("start", setup)
        follow()
    }

    /** It is started in a moment. Who connects until then waits for it ([arrives]), instead of hearing at once that nothing answers. */
    fun comes() = synchronized(told) {
        if (told.value.signedIn && told.value.stands == Stands.Off) told.value = told.value.copy(stands = Stands.Starting)
    }

    /** Who is signed in stays so. */
    suspend fun stop() = step("stop")

    /** False where the network could not be told: it goes on listing this phone. Here nothing is left of it in either case. */
    suspend fun signOut(): Boolean = steps.withLock { ask("signOut", millis = 10_000).also(::take).optString("why").isEmpty() }

    /** The app is back in front, or the phone goes to the internet by another [way], the name of its interface. */
    suspend fun woken(way: String) {
        if (told.value.stands != Stands.Off) ask("woken", JSONObject().put("way", way))
    }

    /** Whether [host] is a computer of such a network, by its address or its name there. */
    fun has(host: String): Boolean = Handle().use { it.call(operation("tailnet").put("command", "has").put("host", host.removeSurrounding("[", "]"))
        .put("tailnet", JSONObject()).put("timeout", 1_000)).optBoolean("ours") }

    /** Waits for the network where it is on its way and [host] is of it: the app has only just come to the front. */
    internal suspend fun arrives(host: String): Boolean {
        val now = told.value
        if (!now.signedIn || now.stands != Stands.Starting && now.stands != Stands.On || !has(host)) return false
        return withTimeoutOrNull(10_000) { told.first { it.stands != Stands.Starting } }?.stands == Stands.On
    }

    private suspend fun step(word: String, setup: Setup? = null) {
        val how = setup?.run { JSONObject().put("folder", folder.path).put("key", Base64.encodeToString(key, Base64.NO_WRAP)).put("name", name).put("control", control) }
        steps.withLock { take(ask(word, how ?: JSONObject())) }
    }

    private suspend fun ask(word: String, how: JSONObject = JSONObject(), millis: Long = 20_000): JSONObject = Handle().use { handle ->
        // A network can have many computers.
        handle.onIO { handle.call(operation("tailnet").put("command", word).put("tailnet", how).put("timeout", millis), capacity = 256 shl 10) }
    }

    private fun take(answer: JSONObject) {
        val next = answer.optJSONObject("tailnet")?.let(::read) ?: return
        synchronized(told) { if (next.serial >= told.value.serial) told.value = next }
    }

    private fun follow() {
        synchronized(this) {
            if (following?.isActive == true) return
            following = scope.launch {
                while (isActive) try {
                    take(ask("wait", JSONObject().put("after", told.value.serial), millis = 60_000))
                } catch (_: LinkException) { delay(1_000) }
            }
        }
    }

    internal fun read(json: JSONObject): State {
        fun JSONObject.word(name: String) = optString(name)
        val computers = json.optJSONArray("computers")
        return State(
            json.optLong("serial"), Stands.entries.firstOrNull { it.word == json.word("state") } ?: Stands.Off, json.word("url"), json.optBoolean("signedIn"),
            json.word("account"), json.word("network"), json.word("name"), json.word("address"), json.word("why"), json.word("command"),
            List(computers?.length() ?: 0) { at ->
                computers!!.getJSONObject(at).run { Machine(word("id"), word("name"), word("host"), word("address"), word("system"), optBoolean("online")) }
            },
        )
    }
}
