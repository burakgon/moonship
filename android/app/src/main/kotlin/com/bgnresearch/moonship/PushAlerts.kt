package com.bgnresearch.moonship

import android.content.Context
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.SecureRandom
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** What wakes a closed app: Google's service on this phone. It is in a module of its own, `:push`, which a build has only where the settings for it are filled in; the app knows it by this. */
internal interface PushRoad {
    /** What Google calls this app on this phone; none where the phone has none of its services, or they do not answer. */
    suspend fun token(): String?

    companion object {
        /** None in a build without the module. */
        fun find(context: Context): PushRoad? {
            if (BuildConfig.ALERTS_RELAY.isEmpty()) return null
            val road = try { Class.forName("com.bgnresearch.moonship.push.GoogleRoad") } catch (_: ClassNotFoundException) { return null }
            val made = road.getConstructor(Context::class.java, Map::class.java, Function1::class.java).newInstance(context,
                mapOf("app" to BuildConfig.GOOGLE_APP, "key" to BuildConfig.GOOGLE_KEY, "project" to BuildConfig.GOOGLE_PROJECT, "sender" to BuildConfig.GOOGLE_SENDER),
                { data: Map<String, String> -> (context.applicationContext as MoonshipApp).push.came(data) })
            return object : PushRoad {
                override suspend fun token(): String? = withContext(Dispatchers.IO) { road.getMethod("token").invoke(made) as? String }
            }
        }
    }
}

/** What this phone and one computer agreed on for alerts: who the phone is there and the key they are locked with. */
internal data class PushKey(val phone: String, val key: ByteArray, /** The person has its alerts on. */ val on: Boolean = true, /** How far the computer's clock is ahead of this phone's, in seconds. */ val ahead: Long = 0) {
    fun json(): JSONObject = JSONObject().put("phone", phone).put("key", Base64.encodeToString(key, Base64.NO_WRAP)).put("on", on).put("ahead", ahead)

    override fun equals(other: Any?) = other is PushKey && phone == other.phone && key.contentEquals(other.key) && on == other.on && ahead == other.ahead
    override fun hashCode() = phone.hashCode()
    override fun toString() = "PushKey($phone)"

    companion object {
        fun of(json: JSONObject) = PushKey(json.getString("phone"), Base64.decode(json.getString("key"), Base64.NO_WRAP), json.optBoolean("on", true), json.optLong("ahead"))
        fun new() = PushKey(ByteArray(16).also(SecureRandom()::nextBytes).joinToString("") { "%02x".format(it.toInt() and 0xff) }, ByteArray(32).also(SecureRandom()::nextBytes))
    }
}

/** How alerts from one computer stand, as it said itself. */
internal data class PushStand(val on: Boolean = false, val why: String? = null, val word: Int? = null, val test: String? = null, val since: Long? = null, val quiet: Boolean = false) {
    companion object {
        /** What the computer's [state] says of the phone [phone]. */
        fun of(state: JSONObject, phone: String): PushStand {
            val phones = state.optJSONArray("phones") ?: JSONArray()
            val mine = (0 until phones.length()).mapNotNull { phones.optJSONObject(it) }.firstOrNull { it.optString("phone") == phone }
            val quiet = state.optJSONObject("quiet")?.optBoolean("now") == true
            return when {
                mine == null -> PushStand(word = R.string.push_not_there)
                mine.optString("ended") == "stopped" -> PushStand(word = R.string.push_stopped)
                mine.has("ended") -> PushStand(word = R.string.push_ended)
                state.optString("sends") == "curl" -> PushStand(on = true, word = R.string.push_curl, quiet = quiet)
                else -> PushStand(on = true, test = mine.optJSONObject("test")?.optString("answer")?.ifEmpty { null }, since = mine.optLong("since").takeIf { it > 0 }, quiet = quiet)
            }
        }
    }
}

/** The relay that hands what computers lock for this phone to Google. */
internal class AlertRelay(private val at: String, private val open: (URL) -> HttpURLConnection = { it.openConnection() as HttpURLConnection }) {
    class Address(val address: String, val until: Long)

    /** Where computers send to for the phone of this [token]; none where the relay gave no answer. */
    suspend fun address(token: String): Address? = withContext(Dispatchers.IO) {
        val asks = open(URL("$at/v1/address"))
        try {
            asks.requestMethod = "POST"
            asks.instanceFollowRedirects = false
            asks.connectTimeout = 10_000
            asks.readTimeout = 15_000
            asks.doOutput = true
            asks.setRequestProperty("Content-Type", "application/json")
            asks.outputStream.use { it.write(JSONObject().put("for", "google").put("token", token).toString().encodeToByteArray()) }
            if (asks.responseCode != 200) return@withContext null
            val bytes = asks.inputStream.use { stream ->
                val all = java.io.ByteArrayOutputStream()
                val part = ByteArray(8_192)
                while (true) {
                    val read = stream.read(part)
                    if (read < 0) break
                    if (all.size() + read > 65_536) return@withContext null
                    all.write(part, 0, read)
                }
                all.toByteArray()
            }
            val json = JSONObject(bytes.decodeToString())
            if (json.optString("answer") != "address") null else Address(json.getString("address"), json.getLong("until")).takeIf { it.address.matches(Regex("[A-Za-z0-9_-]{16,6000}")) }
        } catch (_: java.io.IOException) { null } catch (_: JSONException) { null } finally { asks.disconnect() }
    }

    companion object {
        /** Https with no path; plain only to this phone itself, for tests. */
        fun fits(at: String) = Regex("https://[A-Za-z0-9.-]+(:[0-9]+)?").matches(at) || Regex("http://(127\\.0\\.0\\.1|localhost|\\[::1])(:[0-9]+)?").matches(at)
    }
}

/** What is told in a box, as this phone says it. */
internal data class PushNews(val what: String, val kind: String, val why: String, val agent: String, val title: String, val project: String, val row: String, val words: String, val terminal: Int, val keeper: String, val more: Int) {
    companion object {
        fun of(json: JSONObject) = PushNews(json.optString("what"), json.optString("kind"), json.optString("why"), json.optString("agent"), json.optString("title"), json.optString("project"),
            json.optString("row"), json.optString("words"), json.optInt("terminal"), json.optString("keeper"), json.optInt("more"))
    }
}

/** Alerts to this phone while the app is closed and nothing of it runs, by Google's push and a relay that can read none of them. In a build whose settings for it are empty there is nothing of
 * this: no key is made, nobody is asked, and no page says a word of it. */
internal class PushAlerts(private val app: MoonshipApp, private val scope: CoroutineScope, private val relay: AlertRelay? = BuildConfig.ALERTS_RELAY.takeIf(AlertRelay::fits)?.let(::AlertRelay),
    private val find: () -> PushRoad? = { PushRoad.find(app) }) {
    /** This build can. */
    val able get() = relay != null
    var on by mutableStateOf(able && app.settings.file.getBoolean("alertsPushed", false))
        private set
    /** The phone has none of Google's services. */
    var lacks by mutableStateOf(false)
        private set
    /** The relay did not answer. */
    var silent by mutableStateOf(false)
        private set
    val stands = mutableStateMapOf<String, PushStand>()
    private val keys = HashMap<String, PushKey>()
    private val reading = Mutex()
    private var read = false
    private var address: AlertRelay.Address? = null
    private var got = 0L
    private val road by lazy(find)
    private val counts = AlertCounts(File(app.noBackupFilesDir, "alert-counts"))
    private var renewal: Job? = null

    /** As the process starts: whoever is woken by Google's service finds the way here. */
    fun begin() { if (able && on) road }

    /** What was kept, read once. Where it cannot be read nothing new is made in its place: the computers would have this phone twice. */
    private suspend fun load() = reading.withLock {
        if (read) return@withLock
        val text = app.vault.read(NAME)
        if (text != null) {
            val json = JSONObject(text)
            val all = json.optJSONObject("computers") ?: JSONObject()
            for (id in all.keys()) keys[id] = PushKey.of(all.getJSONObject(id))
            json.optString("address").takeIf { it.isNotEmpty() }?.let { address = AlertRelay.Address(it, json.optLong("until")) }
            got = json.optLong("got")
        }
        read = true
    }

    private suspend fun keep() = app.vault.write(NAME, JSONObject().put("computers", JSONObject().apply { for ((id, key) in keys) put(id, key.json()) })
        .putOpt("address", address?.address).put("until", address?.until ?: 0).put("got", got).toString())

    /** The person turns alerts by push on or off, for all of [computers]. */
    fun turn(value: Boolean, computers: List<Computer>) {
        if (!able) return
        on = value
        app.settings.toggle("alertsPushed", value)
        scope.launch {
            try { load() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { return@launch }
            if (value) {
                for (host in computers.filter { it.profile.isBridge }) keys[host.id] = keys[host.id]?.copy(on = true) ?: PushKey.new()
                keep()
                for (host in computers) if (host.interactive) adds(host, anew = true)
            } else {
                for (host in computers) if (host.interactive) keys[host.id]?.let { removes(host, it) }
                for ((_, key) in keys) counts.forget(key.phone)
                keys.clear()
                stands.clear()
                address = null
                keep()
            }
        }
    }

    /** One computer alone. */
    fun turn(host: Computer, value: Boolean) = scope.launch {
        try { load() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { return@launch }
        if (value) {
            keys[host.id] = keys[host.id]?.copy(on = true) ?: PushKey.new()
            keep()
            adds(host, anew = true)
        } else keys[host.id]?.let {
            keys[host.id] = it.copy(on = false)
            keep()
            removes(host, it)
        }
    }

    /** A computer is reached: it gets this phone's address again, for as long as the person wants its alerts. */
    fun reached(host: Computer) {
        if (!able || !on || !host.profile.isBridge || host.link?.through != null) return
        scope.launch {
            try { load() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { return@launch }
            val new = host.id !in keys
            if (new) {
                keys[host.id] = PushKey.new()
                keep()
            }
            // Never as if the person had turned it on: a stop at that computer stays one.
            if (keys[host.id]?.on == true) adds(host, anew = false)
        }
    }

    /** Nothing of a computer that left this phone stays. */
    fun forget(id: String) {
        if (!able) return
        scope.launch {
            try { load() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { return@launch }
            keys.remove(id)?.let { counts.forget(it.phone) } ?: return@launch
            stands.remove(id)
            keep()
        }
    }

    private suspend fun addressed(): AlertRelay.Address? {
        val now = System.currentTimeMillis()
        address?.takeIf { now - got in 0..DAY && it.until * 1000 > now }?.let { return it }
        val token = road?.token()
        lacks = token == null
        if (token == null) return null
        val next = relay?.address(token)
        silent = next == null
        // The one of before does as long as it lasts.
        if (next == null) return address?.takeIf { it.until * 1000 > now }
        address = next
        got = now
        keep()
        return next
    }

    private val adding = Mutex()

    private suspend fun adds(host: Computer, anew: Boolean) = adding.withLock {
        val to = addressed() ?: return@withLock
        val key = keys[host.id] ?: return@withLock
        val name = app.phone.known().let { app.phone.name }
        val words = JSONObject().put("phone", key.phone).put("name", name).put("key", Base64.encodeToString(key.key, Base64.NO_WRAP)).put("relay", BuildConfig.ALERTS_RELAY).put("address", to.address).put("until", to.until)
            .put("kinds", KINDS).apply {
                host.profile.access?.ticket?.fingerprint?.let { put("direct", it) }
                if (anew) put("anew", true)
            }
        asks(host, key, "add", words.toString())
    }

    private suspend fun removes(host: Computer, key: PushKey) {
        asks(host, key, "remove", key.phone)
        stands.remove(host.id)
        counts.forget(key.phone)
        if (keys[host.id]?.on == false) keys[host.id] = PushKey.new().copy(on = false)
        keep()
    }

    fun tests(host: Computer) = scope.launch {
        val key = keys[host.id] ?: return@launch
        stands[host.id] = (stands[host.id] ?: PushStand(on = true)).copy(test = "sending")
        asks(host, key, "test", key.phone)
    }

    /** Asks [host] and keeps how it says that this phone's alerts stand. */
    private suspend fun asks(host: Computer, key: PushKey, vararg words: String) {
        val reply = try { host.request(Request.alerts(*words)) } catch (cancelled: CancellationException) { throw cancelled } catch (error: Exception) {
            stands[host.id] = PushStand(word = error.failure().message())
            return
        }
        stands[host.id] = when (reply) {
            is Reply.Text -> try {
                val state = JSONObject(reply.text)
                state.optLong("now").takeIf { it > 0 }?.let { now -> keys[host.id]?.let { keys[host.id] = it.copy(ahead = now - System.currentTimeMillis() / 1000) } }
                keep()
                PushStand.of(state, key.phone)
            } catch (_: JSONException) { PushStand(word = R.string.failure_invalid) }
            is Reply.Failed -> if (reply.reason.startsWith("moonship list rows")) PushStand(word = R.string.push_older) else PushStand(why = reply.reason.take(400))
            else -> PushStand(word = R.string.failure_invalid)
        }
    }

    // What came. Called on a thread of Google's service, which holds the phone awake until this is back.

    fun came(data: Map<String, String>) {
        if (!able || !on) return
        kotlinx.coroutines.runBlocking(Dispatchers.Main) { withTimeoutOrNull(18_000) { shows(data) } }
    }

    private suspend fun shows(data: Map<String, String>) {
        try { load() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { return neutral(data) }
        val box = AlertBox.of(data["box"].orEmpty()) ?: return neutral(data)
        val (id, key, json) = keys.entries.firstNotNullOfOrNull { (id, key) -> box.open(key.key)?.let { Triple(id, key, it) } } ?: return neutral(data)
        val now = (System.currentTimeMillis() / 1000 + key.ahead) * 1_000_000
        if (!withContext(Dispatchers.IO) { counts.takes(key.phone, box.count, now) }) return neutral(data)
        app.push(id, PushNews.of(json), data["mark"].orEmpty(), loud = data["how"] == "loud")
    }

    /** What it says nobody knows, or it says it once more: nothing in this names an agent, a computer or a project. */
    private fun neutral(data: Map<String, String>) = app.alerts.plain("push/" + data["mark"].orEmpty().take(32), app.getString(R.string.push_news), quiet = data["how"] != "loud")

    companion object {
        private const val NAME = "alerts"
        private const val DAY = 86_400_000L
        const val KINDS = "asks,done,failed,limit"
    }
}

/** Shows what a computer sent by push. Where that computer is heard by the app itself, it told so already. */
internal suspend fun MoonshipApp.push(computer: String, news: PushNews, mark: String, loud: Boolean) {
    val profile = profiles.value?.firstOrNull { it.id == computer }
    val place = AlertPlace(computer, news.terminal, "")
    val tag = if (news.terminal > 0) place.tag else "push/$mark"
    if (lookouts.front) return
    when (news.what) {
        "answered" -> return alerts.take(tag)
        "test" -> return alerts.plain(tag, getString(R.string.push_test_here, visibleText(profile?.name.orEmpty())), quiet = !loud)
        "renew" -> return alerts.plain(tag, getString(R.string.push_renew), quiet = !loud)
    }
    if (lookouts.listening && lookouts.always && news.terminal > 0 && lookouts.each.any { it.id == computer && it.heard }) return
    if (settings.locked) return alerts.plain(tag, getString(R.string.push_locked), quiet = !loud)
    val kind = AlertKind.entries.firstOrNull { it.word == news.kind } ?: AlertKind.Asks
    alerts.pushed(tag, news, kind, profile?.name.takeIf { (profiles.value?.size ?: 0) > 1 }, IconLead.Talk(computer, news.terminal, "", keeper = news.keeper), place, AlertDeed.Open, quiet = !loud)
    if (kind == AlertKind.Limit || news.terminal <= 0) return
    // What can be done about it is known once the computer was reached, and is offered only then.
    val found = withTimeoutOrNull(12_000) { lookouts.deed(place, news.keeper, kind) } ?: return
    alerts.pushed(tag, news, kind, profile?.name.takeIf { (profiles.value?.size ?: 0) > 1 }, IconLead.Talk(computer, news.terminal, found.first), place.copy(chat = found.first), found.second, quiet = true)
}
