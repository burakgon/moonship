package com.bgnresearch.moonship

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject

/** Who is heard while the app is out of sight, over connections that [AwayService] holds. In front the app hears for itself, and these rest. A person switches it on; where it is off
 * nothing of this runs. */
internal class Lookouts(val app: MoonshipApp, private val scope: CoroutineScope) {
    private val all = LinkedHashMap<String, Lookout>()
    val each: Collection<Lookout> get() = all.values
    private val file = app.getSharedPreferences("away", Context.MODE_PRIVATE)
    private val connectivity = app.getSystemService(ConnectivityManager::class.java)
    private val power = app.getSystemService(PowerManager::class.java)
    private val lock by lazy { power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "moonship:away").apply { setReferenceCounted(false) } }
    var front = false
        private set
    var listening = false
        private set
    /** What the person asked for: every kind of alert, or only the agents that are at work as they leave. */
    val always get() = app.settings.alerts && app.settings.alertsClosed
    val work get() = app.settings.agentsAtWork
    var onChange: () -> Unit = {}
    private var follow: Job? = null
    private var redraw: Job? = null
    private var idle: Job? = null

    private val network = object : ConnectivityManager.NetworkCallback() {
        private var last: Network? = null
        override fun onAvailable(network: Network) {
            if (network == last) return
            last = network
            app.moved(away = false)
            scope.launch { looks() }
        }
        override fun onLost(network: Network) { scope.launch { looks() } }
        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) = Unit
    }

    /** The app comes to the front, or leaves it with what [computers] told until now. */
    fun front(value: Boolean, computers: List<Computer>) {
        front = value
        if (value) {
            app.alerts.clear()
            app.workNotes.clear()
            rest()
        } else {
            for (host in computers) if (host.profile.isBridge && host.facts.isNotEmpty())
                remember(host.id, host.profile.keeper, host.facts.mapValues { (_, facts) -> AgentHearing.Known(facts.status, facts.marks, facts.openAsyncQuestions) })
            if (always || work && computers.any { host -> host.facts.values.any { it.status == "working" && it.exitStatus == null } }) serve()
        }
        onChange()
    }

    /** What was chosen changed, or the phone was started. */
    fun settled() {
        if (always) serve() else if (!work || front) app.stopService(Intent(app, AwayService::class.java))
    }

    private fun serve() = try { ContextCompat.startForegroundService(app, Intent(app, AwayService::class.java)) } catch (_: RuntimeException) {
        // Android lets no service begin now: it does as the app is opened and left again.
    }

    // The service calls these.

    fun begin() {
        if (front || listening) return
        listening = true
        app.alerts.channels()
        app.tailnet.listening = true
        try { connectivity?.registerDefaultNetworkCallback(network) } catch (_: RuntimeException) { }
        follow = scope.launch {
            app.tailnet.begin()
            app.profiles.collect { values -> if (values != null) hear(values) }
        }
    }

    fun rest() {
        if (!listening) return
        listening = false
        follow?.cancel()
        idle?.cancel()
        try { connectivity?.unregisterNetworkCallback(network) } catch (_: RuntimeException) { }
        for (one in all.values) {
            remember(one.id, one.hearing.keeper, one.hearing.remembers())
            one.stop()
        }
        all.clear()
        app.tailnet.listening = false
        if (lock.isHeld) lock.release()
    }

    private fun hear(profiles: List<Profile>) {
        val wanted = profiles.filter { it.isBridge && it.automatic && !app.settings.file.getBoolean(leftName(it.id), false) }
        for (id in all.keys.toList()) if (wanted.none { it.id == id }) all.remove(id)?.stop()
        for (profile in wanted) all[profile.id]?.adopt(profile) ?: all.getOrPut(profile.id) { Lookout(this, profile, scope).also { recall(it); it.start() } }
        changed()
    }

    fun dialer(one: Lookout): Dialer {
        // Its Terminals may have other numbers since it was started anew, which matters to a window: here only how they go is heard.
        val profile = one.profile.resetKeeper()
        val jump = profile.jump?.let { id -> app.profiles.value?.firstOrNull { it.id == id } }
        val ways = profile.through.mapNotNull { via ->
            val hop = all[via.by]?.takeIf { it !== one && it.heard } ?: return@mapNotNull null
            val link = hop.link?.takeIf { it.through == null } ?: return@mapNotNull null
            WayOver(via, link.direct, link.login?.ssh, { dialer(hop).ssh(link.host) }, { app.phone.known().id })
        }
        return Dialer(profile, profile.login, jump, jump?.login, ways, listens = true)
    }

    /** Every few minutes, also while the phone sleeps: does each still answer? */
    suspend fun looks() {
        if (!listening) return
        lock.acquire(45_000)
        for (one in all.values.toList()) scope.launch { one.check() }
        delay(14_000)
        changed()
    }

    /** Something came: the phone stays awake until it is told. */
    fun awake() { if (listening) lock.acquire(12_000) }

    fun changed() {
        if (redraw?.isActive == true) return
        redraw = scope.launch {
            delay(400)
            onChange()
            if (!listening) return@launch
            app.workNotes.show(all.values)
            app.glances.heard(all.values)
            // Only what was at work was to be followed, and nothing is any more.
            if (!always && all.values.none { it.hearing.working().isNotEmpty() }) {
                if (idle?.isActive != true) idle = scope.launch {
                    delay(90_000)
                    if (!always && all.values.none { it.hearing.working().isNotEmpty() }) app.stopService(Intent(app, AwayService::class.java))
                }
            } else idle?.cancel()
        }
    }

    fun told(one: Lookout, events: List<AgentHearing.Event>) {
        for (event in events) when (event) {
            is AgentHearing.Event.Later -> one.settle(event.terminal)
            is AgentHearing.Event.Take -> app.alerts.take(AlertPlace(one.id, event.terminal, "").tag)
            is AgentHearing.Event.Tell -> if (always) scope.launch { tell(one, event.alert) }
        }
        changed()
    }

    private suspend fun tell(one: Lookout, alert: AgentAlert) {
        val many = (app.profiles.value?.size ?: 0) > 1
        val name = one.profile.name.takeIf { many }
        val deed = if (app.settings.locked || alert.place.chat.isEmpty()) AlertDeed.Open else deed(one, alert.place, alert.kind)
        if (front) return
        // It was answered while its card was being read.
        val now = one.hearing.facts[alert.place.terminal]
        if (now != null && AlertKind.of(now, one.hearing.sidebar.list?.plans?.get(now.id)) != alert.kind) return
        app.alerts.show(alert, name, deed)
    }

    private suspend fun deed(one: Lookout, place: AlertPlace, kind: AlertKind): AlertDeed = when (kind) {
        AlertKind.Done, AlertKind.Failed -> AlertDeed.Reply
        AlertKind.Limit -> AlertDeed.Open
        AlertKind.Asks -> try {
            one.within(place) { line -> openAsks(line.state?.asks.orEmpty(), line.items).firstOrNull()?.let(AlertDeed::of) ?: AlertDeed.Open }
        } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { AlertDeed.Open }
    }

    /** The conversation in the Terminal of [place], which its computer started as [keeper] still runs, and what can be done about it. */
    suspend fun deed(place: AlertPlace, keeper: String, kind: AlertKind): Pair<String, AlertDeed>? = try {
        reaches(place) { one ->
            val list = one.hearing.sidebar
            val chat = (list.chats[place.terminal] ?: list.talks[place.terminal]).takeIf { one.hearing.keeper == keeper } ?: return@reaches null
            val now = one.hearing.facts[place.terminal]
            if (now != null && AlertKind.of(now, list.list?.plans?.get(place.terminal)) != kind) null else chat to deed(one, place.copy(chat = chat), kind)
        }
    } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { null }

    // What was pressed in an alert.

    /** Goes on also where the receiver that called has ended. */
    fun does(place: AlertPlace, intent: Intent): Job = scope.launch {
        lock.acquire(40_000)
        val words = android.app.RemoteInput.getResultsFromIntent(intent)?.getCharSequence(AgentAlerts.REPLY)?.toString()?.trim().orEmpty()
        val title = one(place)?.hearing?.facts?.get(place.terminal)?.label?.let(::visibleText) ?: app.getString(R.string.app_name)
        if (app.settings.locked) return@launch app.alerts.told(place, app.getString(R.string.app_name), app.getString(R.string.alert_not_sent), well = false)
        val result = try {
            when (intent.action) {
                "reply" -> if (words.isEmpty()) return@launch else reply(place, words, intent.getStringExtra(AgentAlerts.KEY).orEmpty())
                "yes", "no" -> decide(place, intent.getStringExtra(AgentAlerts.ASK).orEmpty(), intent.getStringExtra(AgentAlerts.CHOICE).orEmpty(), intent.getStringExtra(AgentAlerts.WORDS).orEmpty(), intent.action == "yes")
                else -> return@launch
            }
        } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { Result(R.string.alert_not_sent, false) }
        // Words that did not go wait in the field of their conversation, which a press on this opens. Where nobody knows whether they went they only stand here.
        app.alerts.told(place, title, result.refused?.let(app::engineWords) ?: app.getString(result.text), result.well, if (result.well) "" else words)
    }

    private class Result(val text: Int, val well: Boolean, val refused: String? = null)

    private fun one(place: AlertPlace) = all[place.computer]

    /** The computer of [place], reached for this alone where it is not heard now. */
    private suspend fun <T> reaches(place: AlertPlace, act: suspend (Lookout) -> T): T {
        val there = one(place)
        val profile = app.profiles.value?.firstOrNull { it.id == place.computer } ?: throw LinkException(Failure.NotFound)
        val lookout = there ?: Lookout(this, profile, scope).also { it.start() }
        try {
            withTimeoutOrNull(20_000) { while (!lookout.heard || lookout.hearing.sidebar.rows.isEmpty()) { if (there != null) lookout.nudge(); delay(300) } } ?: throw LinkException(Failure.Offline)
            return act(lookout)
        } finally { if (there == null) lookout.stop() }
    }

    private suspend fun reply(place: AlertPlace, words: String, key: String): Result = reaches(place) { one ->
        suspend fun once() = one.within(place) { line -> withTimeout(12_000) { line.send(words, now = line.state?.working != true, key = key) } }
        try {
            once()
            Result(R.string.alert_sent, true)
        } catch (refused: ChatRefusal) { Result(R.string.alert_not_sent, false, refused.words)
        } catch (error: Exception) {
            if (error is LinkException && error.failure == Failure.Conflict) return@reaches Result(R.string.alert_not_sent, false)
            // Under the same key it is one message, however often it is said.
            try { once(); Result(R.string.alert_sent, true) } catch (refused: ChatRefusal) { Result(R.string.alert_not_sent, false, refused.words) } catch (_: Exception) { Result(R.string.alert_unsure, false) }
        }
    }

    private suspend fun decide(place: AlertPlace, ask: String, choice: String, shown: String, yes: Boolean): Result = reaches(place) { one ->
        one.within(place) { line ->
            val card = openAsks(line.state?.asks.orEmpty(), line.items).firstOrNull { it.id == ask } ?: return@within Result(R.string.alert_answered, true)
            val deed = AlertDeed.of(card) as? AlertDeed.Decide
            // Only what stood in the alert is allowed, to the letter.
            if (deed == null || deed.shown != shown || choice != if (yes) deed.yes else deed.no) return@within Result(R.string.alert_changed, false)
            try {
                withTimeout(12_000) { line.answer(ask, choice) }
                Result(if (yes) R.string.alert_allowed else R.string.alert_denied, true)
            } catch (refused: ChatRefusal) { Result(R.string.alert_not_sent, false, refused.words) }
        }
    }

    // What is known goes on over an end of the app: numbers alone, and no word of a conversation.

    private fun remember(id: String, keeper: String?, known: Map<Int, AgentHearing.Known>) = file.edit {
        putString(id, JSONObject().put("keeper", keeper ?: "").put("all", JSONArray(known.map { (terminal, it) -> JSONArray(listOf(terminal, it.status, it.marks, it.questions)) })).toString())
    }

    private fun recall(one: Lookout) {
        val json = try { JSONObject(file.getString(one.id, null) ?: return) } catch (_: org.json.JSONException) { return }
        val rows = json.optJSONArray("all") ?: return
        one.hearing.begin(json.optString("keeper").ifEmpty { null }, (0 until rows.length()).mapNotNull { rows.optJSONArray(it) }.associate { it.optInt(0) to AgentHearing.Known(it.optString(1), it.optLong(2), it.optInt(3)) })
    }

    /** What the standing line says of the computers: who is heard, and who is not and since when. */
    fun stand(): String {
        val clock = { millis: Long -> android.text.format.DateFormat.getTimeFormat(app).format(java.util.Date(millis)) }
        val (heard, not) = each.partition { it.heard }
        if (front) return app.getString(R.string.away_front)
        if (each.isEmpty()) return app.getString(R.string.away_none)
        if (app.settings.locked) return app.getString(R.string.away_counts, heard.size, not.size)
        fun name(one: Lookout) = visibleText(one.profile.name)
        val here = if (heard.isEmpty()) null else app.getString(R.string.away_heard, heard.joinToString(", ", transform = ::name))
        val away = if (not.isEmpty()) null else app.getString(R.string.away_unheard, not.joinToString(", ") { if (it.last == 0L) name(it) else app.getString(R.string.away_since, name(it), clock(it.last)) })
        return listOfNotNull(here, away).joinToString("\n")
    }

    companion object {
        fun now() = SystemClock.elapsedRealtime()
    }
}
