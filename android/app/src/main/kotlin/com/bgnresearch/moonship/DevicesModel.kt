package com.bgnresearch.moonship

import android.util.Base64
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.Device
import com.bgnresearch.moonship.bridge.DeviceGlance
import com.bgnresearch.moonship.bridge.DeviceKinds
import com.bgnresearch.moonship.bridge.DeviceLine
import com.bgnresearch.moonship.bridge.DeviceList
import com.bgnresearch.moonship.bridge.DeviceTouch
import com.bgnresearch.moonship.bridge.DeviceWay
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.VideoQuality
import com.bgnresearch.moonship.kit.Notice
import java.io.Closeable
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.concurrent.thread
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject

/** The first Moonship that shows its simulators and emulators to a phone. */
private const val DEVICES_SINCE = "0.61.0"

/** It has what simulators or emulators need, or some that run. */
internal val Computer.hasDevices get() = devices?.able == true

/** Asks whether there are any. Nothing begins on the computer for that. */
internal suspend fun Computer.lookForDevices() {
    val connection = connectionId
    if (!interactive || !knowsDevices()) return
    val glance = try { bridge?.deviceGlance() } catch (_: LinkException) { null } ?: return
    if (connection == connectionId) devices = glance
}

/** Whether its Moonship can say so. One from before this does not know the question. */
private suspend fun Computer.knowsDevices(): Boolean {
    devicesSaid?.takeIf { it.first == connectionId }?.let { return it.second }
    val connection = connectionId
    val version = versionThere() ?: return false
    return (!olderThan(version, DEVICES_SINCE)).also { devicesSaid = connection to it }
}

private suspend fun Computer.versionThere(): String? = said(Request.coreVersion())?.trim()?.take(32)?.also { coreVersion = it }

/** How its devices are reached by now. One that is being connected has a while to be there. */
private suspend fun Computer.deviceWay(): DeviceWay {
    withTimeoutOrNull(20_000) { snapshotFlow { online || !connecting }.first { it } }
    val link = link.takeIf { online } ?: return DeviceWay.direct(readPaired { it.ping() }.path)
    link.direct?.let { return DeviceWay.direct(it) }
    link.through?.let { return DeviceWay.through(it) }
    link.login?.ssh?.takeIf { it.active }?.let { return DeviceWay.ssh(it) }
    throw LinkException(Failure.Offline)
}

/** Opens the simulators and emulators of [host], with the one in front that [wanted] names, as an agent names it in a command, else the one that [terminal] uses.
 * [straight]: a person asked for that one, as in a chat, and Back leads there again. */
internal fun Fleet.openDevices(host: Computer, wanted: String? = null, terminal: Int? = null, straight: Boolean = false) {
    val page = panel as? DevicesPage
    if (page?.host !== host) return open(DevicesPage(this, host, wanted, terminal, straight))
    val id = page.model.seeks(wanted, terminal) ?: return
    page.model.show(id)
    page.listed = false
}

/** The simulators and emulators of one computer, as [openDevices] opens them. */
internal class DevicesPage(val fleet: Fleet, val host: Computer, val wanted: String?, val terminal: Int?, straight: Boolean) : Panel, PrivatePanel, Closeable {
    override val subject get() = "devices/${host.id}"
    val model: DevicesModel = DevicesModel(host, calls = ::calls) { words, failed -> fleet.notices.say(Notice(words, failed = failed, tag = "device-said")) }
    /** The one that a person most likely comes for was brought to the front once. */
    var begun = false
    /** It was opened at the one that was looked for, as from a chat: back is there, until the list was asked for. */
    var straight by mutableStateOf(straight)
    /** The list is in front, where only one of the two is seen. */
    var listed by mutableStateOf(true)
    /** A picture is in sight, on black. */
    var dark by mutableStateOf(false)
    override fun hide() = model.rests()
    override fun close() = model.close()

    /** An agent wants [device] to be looked at. It never takes the place of what is being used here. */
    private fun calls(device: Device) {
        val words = host.app.getString(R.string.dev_called, visibleText(device.name))
        fleet.notices.say(Notice(words, host.app.getString(R.string.show), tag = "device-called", still = { device.id in model.called }) {
            model.show(device.id)
            listed = false
        })
    }
}

/** The one a person most likely comes for: [before], the one looked at here last, else one that an agent uses, else the one that runs. */
internal fun DeviceList.chosen(before: String?): String? =
    (running.firstOrNull { it.id == before } ?: running.firstOrNull { it.users.isNotEmpty() } ?: running.maxByOrNull { it.last })?.id

/** The one that [words] name, as an agent names it in a command; else one that runs for an agent in [terminal]. */
internal fun DeviceList.seeks(words: String?, terminal: Int?): String? = words?.let(::named) ?: running.firstOrNull { terminal in it.users }?.id

private fun DeviceList.named(words: String): String? {
    if (words.isEmpty()) return null
    val alike = devices.filter { it.name.equals(words, ignoreCase = true) }
    return (devices.firstOrNull { it.id == words || it.id == "avd:$words" || it.serial == words } ?: alike.firstOrNull { it.state.runs } ?: alike.firstOrNull())?.id
}

/** The simulators and emulators of one computer, for as long as their page is open: the list as the computer last gave it, the one in front, and what was asked of
 * them. The line to them is opened anew by itself where it breaks. [small]: it only shows one, no larger than a stamp. */
@Stable
internal class DevicesModel(val host: Computer, private val small: Boolean = false, private val calls: (Device) -> Unit = {}, private val tells: (String, Boolean) -> Unit) : DeviceHand, Closeable {
    sealed interface Standing {
        /** Asked for, and nothing has come yet. */
        data object Asking : Standing
        data object Open : Standing
        /** The computer cannot be reached. */
        data object Away : Standing
        /** Its Moonship is from before this, or that of the one [between]. */
        data class Older(val between: Boolean) : Standing
        data class Failed(val words: String) : Standing
    }

    /** The line to them is broken for longer than a moment. */
    val cut get() = standing != Standing.Asking && standing != Standing.Open

    /** Why something was not done, in words for a person. */
    class Refused(val words: String) : Exception(words)

    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    val playback = DevicePlayback(::again)
    var standing by mutableStateOf<Standing>(Standing.Asking)
        private set
    var list by mutableStateOf<DeviceList?>(null)
        private set
    var front by mutableStateOf<String?>(null)
        private set
    /** Those that an agent asked to be looked at, and nobody has yet. */
    var called by mutableStateOf(emptySet<String>())
        private set
    /** What a new device can be, once that is known; or why it is not. */
    var kinds by mutableStateOf<DeviceKinds?>(null)
        private set
    var kindless by mutableStateOf<String?>(null)
        private set
    private val settings = mutableStateMapOf<String, Map<String, Any>>()
    /** How long the way to the computer and back takes, in milliseconds. */
    var trip by mutableStateOf<Double?>(null)
        private set
    var film by mutableStateOf<DeviceFilm?>(null)
        private set
    /** Pictures or a film that were made, to be kept or sent. */
    var made by mutableStateOf<List<SharedDocument>>(emptyList())
    /** Only the picture: the bar and the buttons are put away. */
    var bare by mutableStateOf(false)
    /** The keyboard of this phone types on the device. */
    var typing by mutableStateOf(false)
    var quality by mutableStateOf(VideoQuality.Adaptive)
        private set
    /** How often an app was uninstalled: its list is another one then. */
    var uninstalled by mutableIntStateOf(0)
        private set

    // What the page asks its person, and the pages over it.
    var asked by mutableStateOf<DeviceAsk?>(null)
    var grave by mutableStateOf<DeviceGrave?>(null)
    var opened by mutableStateOf<DeviceSheet?>(null)

    private var running: Job? = null
    private var line: DeviceLine? = null
    private val asks = mutableMapOf<Int, CompletableDeferred<JSONObject>>()
    private var count = 0
    /** The room for its picture, in the pixels of this phone. */
    private var room = 0f to 0f
    private var watched: Pair<String, DeviceWatching>? = null
    private var fits: Job? = null

    val device: Device? get() = front?.let(::device)
    fun device(id: String): Device? = list?.devices?.firstOrNull { it.id == id }

    private fun words(id: Int, vararg with: Any) = host.app.getString(id, *with)
    private fun words(error: Exception) = if (error is Refused) error.words else host.app.getString(error.failure().message())

    // The line

    /** Has a line to them for as long as the page is in front. */
    fun begins() {
        if (running?.isActive == true) return
        running = scope.launch { runs() }
    }

    /** Another page is in front, or another app. What was in sight stays, and is looked at anew as it is back. */
    fun rests() {
        val line = line
        running?.cancel()
        running = null
        lost()
        line?.close()
    }

    override fun close() {
        rests()
        made.forEach(SharedDocument::close)
        playback.close()
        // A film that is being written to its end is, all the same.
        scope.launch { kept?.join() }.invokeOnCompletion { scope.cancel() }
    }

    private suspend fun runs() {
        var pause = SHORTEST
        while (true) {
            var fault: Exception? = null
            var stood = 0L
            var line: DeviceLine? = null
            try {
                line = DeviceLine.open(host.deviceWay())
                currentCoroutineContext().ensureActive()
                this.line = line
                standing = Standing.Open
                stood = now()
                line.say("follow")
                if (front != null) watches(again = true)
                hear(line)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                currentCoroutineContext().ensureActive()
                fault = error
            } finally {
                line?.close()
            }
            lost()
            if (stood > 0) {
                // It comes back by itself, mostly at once: after an update there, or as this phone goes into another network.
                if (now() - stood > 5_000) pause = SHORTEST
            } else if (fault != null) standing = stands(fault)
            delay(pause)
            pause = min(pause * 2, LONGEST)
        }
    }

    private suspend fun stands(fault: Exception): Standing {
        val failure = fault.failure()
        if (failure == Failure.Offline || !host.online) return Standing.Away
        // It does not let this phone in any more, and says so to all that asks for a new line.
        if (failure == Failure.Expired || failure == Failure.Forgotten) return Standing.Failed(words(failure.message()))
        if (failure == Failure.Refused) {
            val why = (fault as? LinkException)?.detail.orEmpty()
            if (why.isNotEmpty()) return Standing.Failed(host.app.engineWords()?.sentences(why) ?: why)
            // What said nothing did not know what it was asked for.
            val version = host.versionThere() ?: return Standing.Older(between = false)
            val own = olderThan(version, DEVICES_SINCE)
            if (own || host.hop != null) return Standing.Older(between = !own)
        }
        return Standing.Failed(words(R.string.dev_silent))
    }

    private fun lost() {
        line = null
        watched = null
        trip = null
        // What was recorded so far is not lost with it.
        finishFilm()
        playback.lost()
        val waiting = asks.values.toList()
        asks.clear()
        waiting.forEach { it.completeExceptionally(Refused(words(R.string.dev_broke))) }
    }

    /** What comes is read on a thread of its own, and the pictures never wait for this one. */
    private suspend fun hear(line: DeviceLine) = suspendCancellableCoroutine { waits ->
        waits.invokeOnCancellation { line.close() }
        thread(name = "devices-hears", isDaemon = true) {
            val end = runCatching {
                while (true) {
                    val said = line.next()
                    if (said.isEmpty()) break
                    for (one in said) when (one) {
                        is DeviceLine.Said.Picture -> playback.takes(one.packet, one.watch)
                        is DeviceLine.Said.Trip -> scope.launch { if (this@DevicesModel.line === line) trip = one.millis }
                        is DeviceLine.Said.Told -> if (!one.told.has("answer") && one.told.optString("is") in ofPictures) playback.hears(one.told) else scope.launch {
                            if (this@DevicesModel.line === line) hears(one.told)
                        }
                    }
                }
            }
            if (waits.isActive) waits.resumeWith(end)
        }
    }

    private fun hears(told: JSONObject) {
        if (told.has("answer")) {
            val waits = asks.remove(told.optInt("answer")) ?: return
            val why = (told.opt("failed") as? String)?.let { host.app.engineWords()?.sentences(it) ?: it }
            if (why != null) waits.completeExceptionally(Refused(why)) else waits.complete(told)
            return
        }
        when (told.optString("is")) {
            "devices" -> {
                val before = device
                val list = DeviceList.of(told)
                this.list = list
                val running = list.running.map(Device::id)
                host.devices = DeviceGlance(list.ios.able || list.android.able || running.isNotEmpty(), running)
                called = called intersect running.toSet()
                if (front != null && device == null) leaves()
                // Once it runs it says how it is set.
                device?.takeIf { !small && it.state == Device.State.On && before?.state != Device.State.On }?.let(::reads)
            }
            "show" -> {
                val device = (told.opt("device") as? String)?.takeIf { it != front }?.let(::device) ?: return
                called += device.id
                calls(device)
            }
        }
    }

    // What is asked

    suspend fun ask(what: String, of: String? = null, told: JSONObject = JSONObject()): JSONObject {
        val line = line ?: throw Refused(words(R.string.dev_away))
        val number = ++count
        told.put("ask", number)
        if (of != null) told.put("device", of)
        val waits = CompletableDeferred<JSONObject>()
        asks[number] = waits
        line.say(what, told)
        return try { waits.await() } finally { asks.remove(number) }
    }

    /** The same where only its end is told: [then], or why it was not done. */
    fun does(what: String, of: String, told: JSONObject = JSONObject(), then: String? = null) = tries {
        ask(what, of, told)
        if (then != null) tells(then, false)
    }

    private fun tries(block: suspend () -> Unit): Job = scope.launch {
        try { block() } catch (cancelled: CancellationException) { throw cancelled } catch (error: Exception) { tells(words(error), true) }
    }

    // The one in front

    /** The one a person most likely comes for: the one looked at here before, else one that an agent uses, else the one that runs. */
    fun chosen(): String? = list?.chosen(host.deviceInFront)

    /** The one that [words] name, else one that runs for an agent in [terminal]. */
    fun seeks(words: String?, terminal: Int?): String? = list?.seeks(words, terminal)

    /** Brings it to the front, and starts it where it is off. */
    fun show(id: String) {
        val device = device(id) ?: return
        called -= id
        if (front != id) {
            finishFilm()
            typing = false
            front = id
            host.deviceInFront = id
        }
        if (device.state == Device.State.Off && device.broken == null) does("start", id)
        watches()
        if (device.state == Device.State.On) reads(device)
    }

    /** Brings the one that an agent works with into sight, as its command names it, and else by the Terminal it runs in. Nothing is started for that, and nothing is
     * there while it is off. */
    fun follows(words: String?, terminal: Int) {
        if (list == null) return
        val id = seeks(words, terminal) ?: chosen()
        if (id == null || device(id)?.state?.runs != true) return leaves()
        if (front == id) return
        front = id
        watches()
    }

    /** Nothing is watched while the list alone is in sight. */
    fun leaves() {
        finishFilm()
        playback.stop()
        front = null
        watched = null
        typing = false
        bare = false
    }

    /** How much room its picture has here, in pixels. */
    fun fills(width: Float, height: Float) {
        if (width <= 0 || height <= 0 || room == width to height) return
        val first = room.first == 0f
        room = width to height
        fits?.cancel()
        fits = scope.launch {
            // Not for each step of a turn or of a fold.
            if (!first) delay(400)
            watches()
        }
    }

    fun turnsQuality(to: VideoQuality) {
        if (quality == to) return
        quality = to
        watches()
    }

    private fun watches(again: Boolean = false) {
        val line = line ?: return
        val device = device ?: return
        if (!small && room.first <= 0f) return
        // The person asked for less where the phone's settings say so.
        val quality = if (quality == VideoQuality.Adaptive && host.constrained) VideoQuality.LowData else quality
        val screen = playback.screen?.takeIf { playback.device == device.id }
        val how = if (small) DeviceWatching.small(host.constrained) else {
            DeviceWatching.of(quality, needed(screen?.width ?: device.width, screen?.height ?: device.height, room.first, room.second))
        }
        if (!again && watched == device.id to how) return
        watched = device.id to how
        playback.watch(device.id, how, line)
    }

    /** A device whose screen did not come is asked for it once more. */
    fun again() = watches(again = true)

    // A hand

    fun touch(fingers: List<DeviceTouch>, at: Double) { front?.let { line?.touch(it, fingers, at) } }

    /** Where, and how far, all in parts of its screen. */
    fun scroll(x: Double, y: Double, dx: Double, dy: Double, ends: Boolean) = says("scroll", JSONObject().put("x", x).put("y", y).put("dx", dx).put("dy", dy).put("end", ends))

    /** One key, by its number in USB HID. */
    fun key(usage: Int, down: Boolean) = says("key", JSONObject().put("usage", usage).put("down", down))

    /** Something else than the keyboard on this phone's glass is at the device: where what that wrote lately stands there is not known from now on. */
    var stirs: () -> Unit = {}

    override fun strike(usage: Int, with: List<Int>) {
        stirs()
        keys(usage, with)
    }

    override fun keys(usage: Int, with: List<Int>) {
        with.forEach { key(it, true) }
        key(usage, true)
        key(usage, false)
        with.asReversed().forEach { key(it, false) }
    }

    override fun type(text: String) = says("text", JSONObject().put("text", text))
    fun press(button: String) {
        stirs()
        says("press", JSONObject().put("button", button))
    }

    fun fold(to: String) = says("fold", JSONObject().put("to", to))

    /** Not everything turns with its device: a button that seems to do nothing is explained. */
    fun turn(to: String) {
        val id = front ?: return
        tries { if (ask("turn", id, JSONObject().put("to", to)).opt("stays") == true) tells(words(R.string.dev_stays), false) }
    }

    private fun says(what: String, told: JSONObject) { front?.let { line?.say(what, told.put("device", it)) } }

    override val command get() = if (device?.system == Device.System.Ios) DeviceKey.COMMAND else DeviceKey.CONTROL

    override fun paste(text: String?) {
        val id = front ?: return
        if (text.isNullOrEmpty()) return
        tries {
            ask("paste", id, JSONObject().put("text", text))
            strike(DeviceKey.PASTES, listOf(command))
        }
    }

    override fun takesCopied() {
        val id = front ?: return
        scope.launch {
            delay(250)
            val text = try { ask("copied", id).opt("text") as? String } catch (_: Refused) { null }
            if (!text.isNullOrEmpty() && host.app.copies(text)) tellsCopied()
        }
    }

    /** From Android 13 on the phone shows by itself what was copied. */
    private fun tellsCopied() { if (android.os.Build.VERSION.SDK_INT < 33) tells(words(R.string.copied), false) }

    // Its settings

    private fun reads(device: Device) {
        if (device.form == Device.Form.Watch) return
        scope.launch {
            val told = try { ask("settings", device.id) } catch (_: Refused) { return@launch }
            val said = told.keys().asSequence().filter { it !in setOf("answer", "ask", "is") }.associateWith { told.get(it) }
            settings[device.id] = settings[device.id].orEmpty() + said
        }
    }

    fun setting(what: String): Any? = front?.let { settings[it]?.get(what) }
    fun isOn(what: String) = setting(what) == true

    /** It is ticked at once, and as the device says a moment later. */
    fun sets(what: String, value: Any) {
        val device = device ?: return
        settings[device.id] = settings[device.id].orEmpty() + (what to value)
        tries {
            try {
                when {
                    what == "keyboard" -> ask("keyboard", device.id, JSONObject().put("on", value))
                    else -> ask("set", device.id, JSONObject().put("what", what).put("value", when {
                        what == "clock" -> if (value == true) "demo" else "real"
                        value is Boolean -> if (value) "on" else "off"
                        else -> value
                    }))
                }
            } finally {
                reads(device)
            }
        }
    }

    // New ones

    fun readsKinds() {
        if (kinds != null) return
        kindless = null
        scope.launch {
            try { kinds = DeviceKinds.of(ask("kinds")) } catch (error: Refused) { kindless = error.words }
        }
    }

    /** Makes one, starts it and brings it to the front. */
    suspend fun make(told: JSONObject) {
        val id = ask("create", told = told).opt("id") as? String ?: throw Refused(words(R.string.dev_nameless))
        // The list has it a moment later.
        withTimeoutOrNull(5_000) { snapshotFlow { device(id) != null }.first { it } }
        show(id)
    }

    fun uninstalls(app: String, from: String) = tries {
        ask("uninstall", from, JSONObject().put("app", app))
        uninstalled++
    }

    // Pictures

    /** A picture of its screen, in its own pixels. */
    private suspend fun picture(device: Device): SharedDocument {
        val told = ask("picture", device.id, JSONObject().put("type", "png").put("bytes", true))
        return withContext(Dispatchers.IO) {
            val bytes = try { Base64.decode(told.opt("bytes") as? String ?: "", Base64.DEFAULT) } catch (_: IllegalArgumentException) { ByteArray(0) }
            if (bytes.isEmpty()) throw Refused(words(R.string.dev_picture_broken))
            SharedDocument.create(host.app, named(device) + ".png").also { it.file.writeBytes(bytes) }
        }
    }

    fun sharePicture() {
        val device = device ?: return
        tries { made = listOf(picture(device)) }
    }

    fun copyPicture() {
        val device = device ?: return
        tries {
            picture(device).copy(host.app)
            tellsCopied()
        }
    }

    fun startFilm() {
        val device = device ?: return
        if (film != null) return
        val film = DeviceFilm(host.app, named(device))
        this.film = film
        playback.film = film
        // A screen that stands still sends nothing: it says once more how it is.
        watches(again = true)
    }

    private var kept: Job? = null

    /** It is written to its end, and offered then. */
    fun finishFilm() {
        val film = film ?: return
        this.film = null
        playback.film = null
        kept = tries { made = film.ends().ifEmpty { throw Refused(words(R.string.dev_record_none)) } }
    }

    private fun now() = android.os.SystemClock.elapsedRealtime()

    companion object {
        private const val SHORTEST = 200L
        private const val LONGEST = 4_000L
        private val ofPictures = setOf("screen", "waits", "ended")

        /** How many pixels of a room its longer side fills, whichever way it is turned: a turn asks for no other picture. */
        fun needed(width: Int, height: Int, wide: Float, high: Float): Float {
            if (width <= 0 || height <= 0) return max(wide, high)
            val long = max(width, height).toFloat()
            val short = min(width, height).toFloat()
            return max(long * min(wide / short, high / long), long * min(wide / long, high / short))
        }

        /** Its name and when, as the system names its own pictures of the screen. */
        fun named(device: Device, at: LocalDateTime = LocalDateTime.now()): String {
            val plain = device.name.map { if (it in "/:\\" || it.isISOControl()) ' ' else it }.joinToString("").trim()
            return "$plain " + at.format(DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm.ss", Locale.ROOT))
        }
    }
}
