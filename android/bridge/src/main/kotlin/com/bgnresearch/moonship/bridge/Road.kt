package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** Where a computer is found by the road (ADR-0087): by its key, wherever it is, with every address, name and relay that may lead there. It says so itself, over a
 * connection that was known before. Nothing of the addresses needs to be right: whoever answers has to have the key. */
data class RoadWay(
    /** 64 hexadecimal digits. */
    val id: String,
    /** Addresses with their ports, and names with theirs. */
    val at: List<String> = emptyList(),
    val names: List<String> = emptyList(),
    /** Hands packets on where two sides find no way to each other; empty where there is none. */
    val relay: String = "",
) {
    init { require(isKey(id)) }

    fun json(): JSONObject = JSONObject().put("id", id).put("at", JSONArray(at)).put("names", JSONArray(names)).put("relay", relay)

    /** The port that it has: the same at each of its own addresses, but not at the one that a router opened for it. */
    private val port: Int get() = if (at.any { it.endsWith(":$PORT") }) PORT else at.firstOrNull()?.substringAfterLast(':')?.toIntOrNull()?.takeIf { it in 1..65535 } ?: PORT

    /** The addresses and the names alone. */
    val hosts: List<String> get() = (at + names).map { it.substringBeforeLast(':').removeSurrounding("[", "]") }

    /** This phone knows it under another address or name, too. */
    fun known(also: String): RoadWay {
        val host = also.removeSurrounding("[", "]")
        if (host.isEmpty() || host.length > 255) return this
        if (':' in host || host.all { it in '0'..'9' || it == '.' }) {
            val place = if (':' in host) "[$host]:$port" else "$host:$port"
            return if (place in at) this else copy(at = at + place)
        }
        return if ("$host:$port" in names) this else copy(names = names + "$host:$port")
    }

    companion object {
        /** The port that every computer asks for first. */
        const val PORT = 47762

        /** What a computer or a phone is known by. */
        fun isKey(text: String) = text.length == 64 && text.all { it in '0'..'9' || it in 'a'..'f' }

        /** A later computer may say more, and of these something else. None where that is no way at all. */
        fun of(told: JSONObject?): RoadWay? {
            fun texts(field: String): List<String> {
                val rows = told?.opt(field) as? JSONArray ?: return emptyList()
                return (0 until minOf(rows.length(), 32)).mapNotNull { rows.opt(it) as? String }.filter { it.length in 1..300 }
            }
            val id = (told?.opt("id") as? String)?.takeIf(::isKey) ?: return null
            return RoadWay(id, texts("at"), texts("names"), (told.opt("relay") as? String)?.takeIf { it.length <= 300 }.orEmpty())
        }
    }
}

/** This app's end of the road, one for all of it. It is opened as the first computer is looked for, and goes on where the phone comes from one network into another. */
object Road {
    /** The secret half of the key by which the computers know this phone there. The app has it in its vault. */
    @Volatile var key: (suspend () -> String)? = null

    /** A new key: the secret half in Base64, which only the phone's encrypted vault may hold, and what a computer is told, as [RoadWay.isKey]. */
    suspend fun generateKey(): Pair<String, String> = ask("roadKey") { it.getString("key") to it.getString("public") }

    /** The phone is on another network, or the app is in front again after it was [away]. */
    suspend fun changed(away: Boolean) = ask("roadChanged", JSONObject().put("away", away)) {}

    /** The computers that are connected, by their keys, each with the address or the relay that leads there now. */
    suspend fun stands(): Map<String, String> = ask("roadStands") { said ->
        val rows = said.optJSONArray("road") ?: JSONArray()
        (0 until rows.length()).associate { at -> rows.getJSONObject(at).let { it.getString("id") to it.optString("by") } }
    }

    private suspend fun <T : Any> ask(word: String, how: JSONObject? = null, read: (JSONObject) -> T): T =
        Handle().use { handle -> handle.timed(4_000) { validated { read(handle.call(operation(word).put("road", how))) } } }

    /** Opens a channel. The computer has [millis] to be found and from then on [ANSWERS] to say something. A [quiet] one is for an app that is out of sight. */
    internal suspend fun open(way: RoadWay, channel: Capability, opening: ByteArray, millis: Long, quiet: Boolean = false): Channel {
        val key = key ?: throw LinkException(Failure.Offline)
        val packed = when (channel) {
            // Eight bytes, and what is packed already.
            Capability.Latency, Capability.Video, Capability.Input, Capability.Devices -> false
            // Of these a fast line brings more than a computer packs: how far it is decides that.
            Capability.Files, Capability.Browser, Capability.Reach -> null
            else -> true
        }
        val request = operation("road").put("key", key()).put("channel", channel.code).put("opening", opening.base64())
            .put("road", JSONObject().put("way", way.json()).put("pack", packed).put("within", millis).put("answers", ANSWERS).put("quiet", quiet))
        return openHandle(request, millis + ANSWERS) { handle, reply -> Channel(handle, reply.getString("alpn")) }
    }

    private const val ANSWERS = 5_000L
}
