package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer

/** What this device is, as it tells every computer: by that a computer knows it again, whichever way it comes in. */
data class PhoneCard(
    /** 32 hexadecimal digits, made once for this installation of the app. */
    val id: String,
    /** The one a person gave it, else the device's own. */
    val name: String,
    val model: String,
    val kind: DeviceKind,
    val system: String,
    val app: String,
    /** The public halves of the keys that the app has for all computers: as a line of OpenSSH, as a point on P-256 in Base64, and by the road ([RoadWay.isKey]). */
    val key: String? = null,
    val direct: String? = null,
    val link: String? = null,
) {
    override fun toString() = "PhoneCard"

    internal fun json() = JSONObject().put("id", id).put("name", name).put("model", model).put("kind", kind.word).put("system", system)
        .put("app", app).put("key", key).put("direct", direct).put("link", link)
}

/** What a computer or a phone is, which is how it is drawn. */
enum class DeviceKind(internal val word: String) {
    Laptop("laptop"), Desktop("desktop"), Server("server"), Phone("phone"), Fold("fold"), Tablet("tablet");

    internal companion object {
        /** A computer of a kind that nobody here knows yet is one that stands on a desk. */
        fun computer(word: Any?) = entries.firstOrNull { it.word == word && it < Phone } ?: Desktop
    }
}

/** Something a person did here, which the computer keeps. */
sealed interface PhoneWish {
    /** These of its computers are on this phone too. */
    data class Use(val computers: List<String>) : PhoneWish
    /** All of them are, also one that is added there later. */
    data object UseAll : PhoneWish
    data class Leave(val computers: List<String>) : PhoneWish
    /** What this phone is called. */
    data class Name(val name: String) : PhoneWish
    /** To what an agent asked for. */
    data class Answer(val ask: Long, val yes: Boolean) : PhoneWish
    /** The phone was removed there and is to be known again. Only where a person did something that says so: they pressed it, or added the computer here. */
    data object Join : PhoneWish
    /** A person removed that computer here: it is to remove the phone as well. It is the last thing it hears. */
    data object Forget : PhoneWish

    companion object {
        internal fun json(wishes: List<PhoneWish>) = JSONArray(wishes.map { wish ->
            val said = JSONObject()
            when (wish) {
                is Use -> said.put("use", JSONArray(wish.computers))
                UseAll -> said.put("use", "all")
                is Leave -> said.put("leave", JSONArray(wish.computers))
                is Name -> said.put("name", wish.name)
                is Answer -> said.put("answer", wish.ask).put("yes", wish.yes)
                Join -> said.put("join", true)
                Forget -> said.put("forget", true)
            }
        })
    }
}

/** A computer that the one that answers is connected with. */
data class Neighbour(
    /** What it is called in a way through the other one. */
    val name: String,
    /** Which installation it is, as its greeting says it; none for one that was never reached. */
    val installation: String?,
    /** What it is called where a person reads it. */
    val title: String,
    val kind: DeviceKind = DeviceKind.Desktop,
    val system: String = "",
    val moonship: String = "",
    val standing: Standing = Standing.Away,
    /** Why it is not reached, as a sentence. */
    val why: String = "",
    /** It is on this phone. */
    val yours: Boolean = false,
) {
    enum class Standing {
        /** The computer in between is connected with it. */
        Online,
        /** It is wanted, and that computer tries. */
        Away,
        /** A person disconnected it there. */
        Off,
    }
}

/** An agent asks for a change, and a person has to say yes. */
data class NetworkAsk(
    val id: Long,
    /** The agent, and the project it works in or nothing. */
    val by: String,
    val project: String,
    /** The phone it is about, and whether that is this one. */
    val phone: String,
    val you: Boolean,
    /** The computers it would have then, and those it would have no more. */
    val adds: List<String>,
    val leaves: List<String>,
    /** It would have all of them, also one that is added later. */
    val all: Boolean,
)

/** Something that was wanted and could not be done, with the sentence that says why. */
data class NetworkFailure(val what: String, val computer: String, val why: String)

/** What a computer answers. A member nobody here knows is read past, and so is a value nobody knows of one that is known: the computer may be the later one. What
 * has to be there and is not makes the whole answer unreadable. It is never taken for "none". */
class NetworkAnswer internal constructor(
    /** Another one than before says that something changed about this phone. It counts nothing. */
    val revision: Long,
    val here: Here,
    /** What the computer has of this phone; none where the phone was removed there, though it can still sign in. */
    val known: Known?,
    val asks: List<NetworkAsk>,
    val failed: List<NetworkFailure>,
) {
    /** The computer that answers. */
    data class Here(val installation: String?, val name: String, val kind: DeviceKind, val system: String, val moonship: String,
        /** Where the road finds it from now on; none for one whose Moonship is older than that. */
        val link: RoadWay? = null)

    /** This phone as the computer has it, and the computers it is connected with. */
    data class Known(
        val name: String,
        /** All of them are on this phone, also one that is added later. */
        val all: Boolean,
        val computers: List<Neighbour>,
    )

    companion object {
        const val LIMIT = 256 shl 10
        /** More than a person has: an answer with more is cut there. */
        private const val MOST = 256

        fun read(bytes: ByteArray): NetworkAnswer = validated {
            val told = boundedJson(bytes, LIMIT) as? JSONObject ?: throw LinkException(Failure.Invalid)
            verify(told.number("network") >= 1)
            val revision = told.number("revision").also { verify(it >= 0) }
            val here = told.opt("here") as? JSONObject ?: throw LinkException(Failure.Invalid)
            val you = told.opt("you") as? JSONObject
            verify((you != null) == (told.opt("computers") is JSONArray))
            NetworkAnswer(revision,
                Here(here.device(), here.shown("name"), DeviceKind.computer(here.opt("kind")), here.said("system"), here.said("moonship"),
                    RoadWay.of(here.opt("link") as? JSONObject)),
                // One name is one computer: a second one by it could only lead to the same.
                you?.let { Known(it.shown("name"), it.opt("all") == true, told.objects("computers").mapNotNull { row -> row.neighbour() }.distinctBy { it.name }) },
                told.objects("asks").mapNotNull { it.ask() }.distinctBy { it.id },
                told.objects("failed").mapNotNull { row -> row.said("why").takeIf(String::isNotEmpty)?.let { NetworkFailure(row.said("what"), row.said("computer"), it) } })
        }

        private fun JSONObject.objects(field: String): List<JSONObject> {
            val rows = opt(field) as? JSONArray ?: return emptyList()
            return (0 until minOf(rows.length(), MOST)).mapNotNull { rows.opt(it) as? JSONObject }
        }

        private fun JSONObject.neighbour(): Neighbour? {
            val name = (opt("name") as? String)?.takeIf(Through::names) ?: return null
            return Neighbour(name, device(), said("title").ifEmpty { name }, DeviceKind.computer(opt("kind")), said("system"), said("moonship"),
                when (opt("state")) {
                    "online" -> Neighbour.Standing.Online
                    "off" -> Neighbour.Standing.Off
                    else -> Neighbour.Standing.Away
                }, said("why"), opt("yours") == true)
        }

        private fun JSONObject.ask(): NetworkAsk? {
            // A person says yes to what is read here: where that cannot be read whole there is nothing to say yes to.
            fun names(field: String): List<String>? {
                val names = opt(field) ?: return emptyList()
                if (names !is JSONArray || names.length() > MOST) return null
                return List(names.length()) { at -> (names.opt(at) as? String)?.let { oneLine(it) }?.takeIf(String::isNotEmpty) ?: return null }
            }
            val id = when (val told = opt("id")) { is Int -> told.toLong(); is Long -> told; else -> return null }
            val ask = NetworkAsk(id, said("by"), said("project"), said("phone"), opt("you") == true, names("adds") ?: return null, names("leaves") ?: return null,
                opt("all") == true)
            return ask.takeIf { (it.all || it.adds.isNotEmpty() || it.leaves.isNotEmpty()) && (it.you || it.phone.isNotEmpty()) }
        }

        /** The installation told as 32 hexadecimal digits, as the greeting's sixteen bytes are kept here. */
        private fun JSONObject.device(): String? = (opt("id") as? String)?.let(::installationOf)

        private fun JSONObject.said(field: String): String = (opt(field) as? String)?.let { oneLine(it) }.orEmpty()
        private fun JSONObject.shown(field: String): String = said(field).also { verify(it.isNotEmpty()) }
    }
}

/** An installation as the messages have it, 32 hexadecimal digits, in the Base64 that this app keeps one in; none for anything else. */
internal fun installationOf(digits: String): String? {
    if (!isDeviceId(digits)) return null
    return ByteArray(16) { digits.substring(2 * it, 2 * it + 2).toInt(16).toByte() }.base64()
}

/** Whether these are the 32 hexadecimal digits by which a phone or a computer tells itself from every other. */
fun isDeviceId(text: String) = text.length == 32 && text.all { it in '0'..'9' || it in 'a'..'f' }

/** What a device is called or says, as it may be shown: on one line, at most [most] characters, with none that shows nothing or turns the text round it. The joiners
 * stay: Persian words and many emoji are written with them. */
fun oneLine(text: String, most: Int = 400): String {
    val line = buildString {
        text.codePoints().forEach { c ->
            when {
                c == 0xad || c == 0x61c || c == 0x200b || c == 0x200e || c == 0x200f || c == 0xfeff || c in 0x202a..0x202e || c in 0x2060..0x206f -> Unit
                Character.isWhitespace(c) || Character.isSpaceChar(c) || Character.isISOControl(c) -> append(' ')
                else -> appendCodePoint(c)
            }
        }
    }
    val words = line.split(' ').filter(String::isNotEmpty).joinToString(" ")
    return if (words.codePointCount(0, words.length) <= most) words else words.substring(0, words.offsetByCodePoints(0, most)).trimEnd()
}

internal fun networkQuestion(phone: PhoneCard, wishes: List<PhoneWish>): String {
    val question = JSONObject().put("network", 1).put("phone", phone.json())
    if (wishes.isNotEmpty()) question.put("do", PhoneWish.json(wishes))
    return question.toString()
}

/** Tells the computer who this phone is and what a person did on it, and reads what the phone reaches there. Nothing is asked twice by itself: whoever asks again says
 * the same wishes once more, and each of them holds however often it is said. */
suspend fun Direct.network(phone: PhoneCard, wishes: List<PhoneWish> = emptyList()): NetworkAnswer =
    open(Capability.Network, timeoutMillis = 6_000).use { stream ->
        stream.exchange(12_000) {
            write(linkMessage(networkQuestion(phone, wishes)))
            NetworkAnswer.read(readMessage(NetworkAnswer.LIMIT))
        }
    }

/** The same where the phone signs in over SSH. On the very connection that carries the computer's Terminals: by that it knows whose connection it is. */
suspend fun SSH.network(phone: PhoneCard, wishes: List<PhoneWish> = emptyList()): NetworkAnswer = NetworkAnswer.read(written(
    run(Desktop.command("network phone"), linkMessage(networkQuestion(phone, wishes)), limit = NetworkAnswer.LIMIT + 8192, millis = 15_000)))

/** The message a command wrote. An account's shell may have said something before it, and nothing comes after it: it is where a length and that many bytes of JSON
 * reach exactly to the end. */
internal fun written(bytes: ByteArray): ByteArray {
    for (start in 0..bytes.size - 5) {
        if (bytes[start + 4] != '{'.code.toByte() && bytes[start + 4] != '['.code.toByte()) continue
        if (ByteBuffer.wrap(bytes, start, 4).int == bytes.size - start - 4) return bytes.copyOfRange(start + 4, bytes.size)
    }
    throw LinkException(Failure.Invalid)
}
