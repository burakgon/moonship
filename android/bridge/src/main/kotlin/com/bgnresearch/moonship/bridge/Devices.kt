package com.bgnresearch.moonship.bridge

import java.text.Collator
import kotlin.math.round
import org.json.JSONArray
import org.json.JSONObject

private fun JSONObject.words(name: String) = opt(name) as? String
private fun JSONObject.amount(name: String) = (opt(name) as? Number)?.toDouble()?.takeIf(Double::isFinite)
private fun JSONObject.whole(name: String) = amount(name)?.takeIf { it % 1.0 == 0.0 && it in -2e9..2e9 }?.toInt()
private fun JSONObject.rows(name: String): List<Any> = (opt(name) as? JSONArray)?.let { rows -> List(rows.length()) { rows.opt(it) }.filterNotNull() }.orEmpty()
private fun JSONObject.objects(name: String) = rows(name).filterIsInstance<JSONObject>()

/** A simulator or an emulator of a computer, as the Moonship there tells of it (`crates/moonship/src/devices`). */
data class Device(
    val id: String,
    val system: System,
    val form: Form,
    val name: String,
    /** "iPhone 17", "Pixel 9". */
    val model: String,
    /** "iOS 27.2", "Android 17". */
    val version: String,
    val state: State,
    /** When it was last used, in seconds since 1970; 0 for never. */
    val last: Double,
    /** Its screen as it stands upright, in pixels; 0 where it is not known. */
    val width: Int,
    val height: Int,
    /** Why it cannot be started, where it cannot. */
    val broken: String?,
    /** The Terminals whose agents use it now. */
    val users: List<Int>,
    /** How far a foldable is open, in degrees, as far as that is known. */
    val hinge: Int?,
    /** Why it can be looked at and not touched, where that is so. */
    val deaf: String?,
    /** What `adb` calls an emulator that runs. */
    val serial: String?,
) {
    enum class System(val value: String) { Ios("ios"), Android("android") }
    enum class Form(internal val value: String) { Phone("phone"), Foldable("foldable"), Tablet("tablet"), Watch("watch"), Other("other") }
    enum class State(internal val value: String) {
        On("on"), Starting("starting"), Stopping("stopping"), Off("off");

        /** Whether there is a screen to look at, or soon will be. */
        val runs get() = this == On || this == Starting
    }

    companion object {
        /** None where it is of a system that this app does not know. */
        fun of(told: JSONObject): Device? {
            val id = told.words("id")?.takeIf(String::isNotEmpty) ?: return null
            val system = System.entries.firstOrNull { it.value == told.words("system") } ?: return null
            return Device(
                id, system,
                Form.entries.firstOrNull { it.value == told.words("form") } ?: Form.Other,
                told.words("name").orEmpty(), told.words("model").orEmpty(), told.words("version").orEmpty(),
                State.entries.firstOrNull { it.value == told.words("state") } ?: State.Off,
                told.amount("last") ?: 0.0,
                (told.whole("width") ?: 0).coerceAtLeast(0), (told.whole("height") ?: 0).coerceAtLeast(0),
                told.words("broken"),
                told.rows("users").mapNotNull { (it as? Number)?.toInt()?.takeIf { user -> user > 0 } },
                told.whole("hinge"), told.words("deaf"), told.words("serial"),
            )
        }
    }
}

/** Whether a computer has devices of one system, and what is missing where it has none. */
data class DeviceMeans(val able: Boolean = false, val why: String = "") {
    companion object {
        internal fun of(told: JSONObject?) = DeviceMeans(told?.opt("able") == true, told?.words("why").orEmpty())
    }
}

/** All devices of a computer, as they are at a moment. */
data class DeviceList(val devices: List<Device>, val ios: DeviceMeans, val android: DeviceMeans) {
    fun means(system: Device.System) = if (system == Device.System.Ios) ios else android

    /** Those that run, in the order they are listed. */
    val running get() = devices.filter { it.state != Device.State.Off }

    /** Those that are off: the ones used last are those that are looked for. */
    fun off(system: Device.System): List<Device> {
        val names = Collator.getInstance()
        return devices.filter { it.system == system && it.state == Device.State.Off }.sortedWith(compareByDescending<Device> { it.last }.thenComparing({ it.name }, names::compare))
    }

    companion object {
        fun of(told: JSONObject) = DeviceList(told.objects("devices").mapNotNull(Device::of), DeviceMeans.of(told.optJSONObject("ios")), DeviceMeans.of(told.optJSONObject("android")))
    }
}

/** The screen of a device that is watched, as its pictures come: upright. */
data class DeviceScreen(
    /** Of its pictures, in their pixels. */
    val width: Int,
    val height: Int,
    /** So many quarters clockwise it is turned from how it is built. */
    val quarter: Int,
    /** How round its corners are, from the top left clockwise, in those pixels. */
    val corners: List<Float>,
    /** How large it is to its apps: width and height. */
    val points: Pair<Double, Double>?,
) {
    companion object {
        fun of(told: JSONObject): DeviceScreen? {
            val width = told.amount("width")?.takeIf { it in 16.0..4096.0 } ?: return null
            val height = told.amount("height")?.takeIf { it in 16.0..4096.0 } ?: return null
            val corners = told.rows("corners").mapNotNull { (it as? Number)?.toFloat()?.coerceAtLeast(0f) }
            val points = told.rows("points").mapNotNull { (it as? Number)?.toDouble()?.takeIf { side -> side > 0 } }
            return DeviceScreen(
                width.toInt(), height.toInt(), (told.whole("quarter") ?: 0) and 3,
                if (corners.size == 4) corners else List(4) { 0f }, if (points.size == 2) points[0] to points[1] else null,
            )
        }
    }
}

/** Why the screen of a device that is watched shows nothing now. */
sealed interface DeviceWait {
    data object Off : DeviceWait
    data object Stopping : DeviceWait
    data object Starting : DeviceWait
    data object Dark : DeviceWait
    /** With what is known of it. */
    data class Fault(val told: String?) : DeviceWait

    companion object {
        fun of(told: JSONObject): DeviceWait = when (told.words("why")) {
            "off" -> Off
            "stopping" -> Stopping
            "starting" -> Starting
            "dark" -> Dark
            else -> Fault(told.words("told"))
        }
    }
}

/** What a computer says when it is only asked whether there is something to look at: nothing begins there for it. */
data class DeviceGlance(
    /** It has what devices need, or some that run. */
    val able: Boolean,
    val running: List<String>,
) {
    companion object {
        fun of(text: String): DeviceGlance? {
            val told = try { JSONObject(text) } catch (_: org.json.JSONException) { return null }
            return DeviceGlance(told.opt("able") as? Boolean ?: return null, told.rows("running").filterIsInstance<String>())
        }
    }
}

/** One app that is on a device. */
data class DeviceApp(val id: String, val name: String, /** It came with the system. */ val system: Boolean) {
    companion object {
        fun all(told: JSONObject): List<DeviceApp> = told.objects("apps").mapNotNull { one ->
            val id = one.words("id")?.takeIf(String::isNotEmpty) ?: return@mapNotNull null
            DeviceApp(id, one.words("name").orEmpty().ifEmpty { id }, one.opt("system") == true)
        }
    }
}

/** What a new device can be: for each version of a system the kinds that run it. */
data class DeviceKinds(internal val ios: List<Version>, internal val android: List<Version>) {
    data class Kind(
        val id: String,
        val name: String,
        val family: String,
        /** The version that this one runs, where only a part of the one it stands under is for it. */
        internal val system: String?,
    )
    data class Version(val id: String, val name: String, val kinds: List<Kind>)

    fun versions(system: Device.System) = if (system == Device.System.Ios) ios else android

    companion object {
        fun of(told: JSONObject): DeviceKinds {
            fun versions(system: Device.System) = told.objects(system.value).mapNotNull { one ->
                val kinds = one.objects("kinds").mapNotNull { kind ->
                    Kind(kind.words("id") ?: return@mapNotNull null, kind.words("name") ?: return@mapNotNull null, kind.words("family").orEmpty(), kind.words("system"))
                }
                Version(one.words("id") ?: return@mapNotNull null, one.words("name") ?: return@mapNotNull null, kinds)
            }
            return DeviceKinds(versions(Device.System.Ios), versions(Device.System.Android))
        }
    }
}

/** A device that is to be made. What is not chosen yet is chosen for the person: the newest system, the first phone that runs it, and that one's name where it is
 * free. */
data class DeviceDraft(
    val system: Device.System,
    val version: String? = null,
    val kind: String? = null,
    val name: String = "",
    /** The person wrote the name. */
    private val named: Boolean = false,
) {
    fun called(name: String) = copy(name = name, named = named || name != this.name)
    fun versions(all: DeviceKinds?) = all?.versions(system).orEmpty()
    fun kinds(all: DeviceKinds?) = versions(all).firstOrNull { it.id == version }?.kinds.orEmpty()

    fun settled(all: DeviceKinds?, taken: List<String>): DeviceDraft {
        val versions = versions(all)
        val chosen = version.takeIf { versions.any { one -> one.id == it } } ?: (versions.firstOrNull { system == Device.System.Android || "iOS" in it.id } ?: versions.firstOrNull())?.id
        val kinds = copy(version = chosen).kinds(all)
        val one = kinds.firstOrNull { it.id == kind } ?: kinds.firstOrNull { it.family == "iPhone" || it.family == "phone" } ?: kinds.firstOrNull()
        val draft = copy(version = chosen, kind = one?.id)
        if (named || one == null) return draft
        fun free(name: String) = taken.none { it.equals(name, ignoreCase = true) }
        return draft.copy(name = if (free(one.name)) one.name else (2..999).asSequence().map { "${one.name} $it" }.firstOrNull(::free) ?: one.name)
    }

    /** What makes it, or nothing as long as something is missing. */
    fun asked(all: DeviceKinds?): JSONObject? {
        val name = name.trim().ifEmpty { return null }
        val one = kinds(all).firstOrNull { it.id == kind } ?: return null
        return JSONObject().put("name", name).put("kind", one.id).put("system", one.system ?: version)
    }
}

/** A finger on a device's screen, in parts of it as it stands upright. Fingers are 0 to 8: the wheel has one of its own there. */
data class DeviceTouch(val finger: Int, val phase: Phase, val x: Double, val y: Double) {
    enum class Phase { Down, Moved, Up }

    internal val told: JSONArray get() {
        fun part(n: Double) = round((if (n.isFinite()) n else 0.0).coerceIn(0.0, 1.0) * 100_000) / 100_000
        return JSONArray().put(finger).put(phase.ordinal).put(part(x)).put(part(y))
    }
}

/** What a person writes for a device, made into what it is told. */
object DeviceWords {
    /** A site without its first word is one all the same, and what runs on the computer itself has no certificate. */
    fun link(words: String): String? {
        val word = words.trim().ifEmpty { return null }
        if ("://" in word || listOf("tel:", "mailto:", "sms:").any(word::startsWith)) return word
        val own = listOf("localhost", "127.", "10.", "192.168.").any(word::startsWith)
        return "${if (own) "http" else "https"}://$word"
    }

    /** Two numbers of a place, north and east, as every map gives them to be copied. */
    fun place(words: String): Pair<Double, Double>? {
        val parts = words.split(',', ';', ' ', '\u00a0', '\t', '\n').filter(String::isNotEmpty).map { it.removeSuffix("°") }
        if (parts.size != 2) return null
        val north = parts[0].toDoubleOrNull()?.takeIf { it in -90.0..90.0 } ?: return null
        val east = parts[1].toDoubleOrNull()?.takeIf { it in -180.0..180.0 } ?: return null
        return north to east
    }

    /** A notification as Apple's own service writes one. */
    fun notification(title: String, text: String): JSONObject? {
        val (head, body) = title.trim() to text.trim()
        if (head.isEmpty() && body.isEmpty()) return null
        return JSONObject().put("aps", JSONObject().put("alert", JSONObject().put("title", head).put("body", body)).put("sound", "default"))
    }
}
