package com.bgnresearch.moonship.bridge

import java.util.Base64
import org.json.JSONArray
import org.json.JSONObject

/** A film or a sound that a conversation has (0.54): a file that an answer names, that a message went with, or that a turn made. A player asks for
 * it a stretch at a time, from where it is. */
data class ChatMedia(
    /** The item that tells of it, and which of its files it is. */
    val item: String, val n: Int, val file: String, val name: String, val type: String, val film: Boolean, val bytes: Long,
    /** How long it is, in milliseconds, and how large a film is; none where its file does not say. */
    val ms: Long?, val width: Int?, val height: Int?,
    /** How the words of an answer write it. */
    val written: String?) {
    val id get() = "$item/$n"

    internal companion object {
        fun of(json: JSONObject, at: Int, item: String): ChatMedia? {
            val film = when (json.opt("play")) { "film" -> true; "sound" -> false; else -> return null }
            val file = json.written("file", 4096).ifEmpty { return null }
            val type = json.written("type", 128).ifEmpty { return null }
            val bytes = json.tally("bytes")?.takeIf { it > 0 } ?: return null
            val wide = json.tally("w")?.takeIf { it in 1..65_536 }
            val high = json.tally("h")?.takeIf { it in 1..65_536 }
            return ChatMedia(item, (json.opt("n") as? Int)?.takeIf { it >= 0 } ?: at, file, json.written("name").ifEmpty { file.substringAfterLast('/') }, type, film, bytes,
                json.tally("ms")?.takeIf { it > 0 }, wide.takeIf { high != null }?.toInt(), high.takeIf { wide != null }?.toInt(), json.written("as", 4096).ifEmpty { null })
        }

        fun list(all: JSONArray?, item: String) = all.objects().take(20).mapIndexedNotNull { at, json -> of(json, at, item) }
    }
}

/** What plays of an answer or a message. */
val ChatItem.media: List<ChatMedia> get() = ChatMedia.list(json.optJSONArray("media"), id)
/** Of a turn: what its steps made and its answer does not name. */
val ChatItem.ranMedia: List<ChatMedia> get() = if (kind == "turn") ChatMedia.list(json.optJSONObject("ran")?.optJSONArray("media"), id) else emptyList()

/** A stretch of such a file: [from] where in all its [bytes]. Another [stamp] than before: the file was written anew, and what came of it is of the old one. */
class ChatMediaPart(val data: ByteArray, val bytes: Long, val from: Long, val stamp: String)

/** A stretch of [one], from [from] on and [most] long. */
suspend fun ChatLine.media(one: ChatMedia, from: Long, most: Int): ChatMediaPart {
    val told = ask(JSONObject().put("do", "media").put("id", one.item).put("n", one.n).put("from", from).put("most", most))
    val data = (told.opt("data") as? String)?.let(::decoded) ?: throw LinkException(Failure.Invalid)
    return ChatMediaPart(data, told.tally("bytes") ?: throw LinkException(Failure.Invalid), told.tally("from") ?: from, told.written("stamp", 256))
}

/** A picture of a film. */
suspend fun ChatLine.still(of: ChatMedia): ByteArray =
    (ask(JSONObject().put("do", "media").put("id", of.item).put("n", of.n).put("still", true), again = false).opt("data") as? String)?.let(::decoded)?.takeIf { it.isNotEmpty() }
        ?: throw LinkException(Failure.Invalid)

private fun decoded(data: String): ByteArray? = try { Base64.getDecoder().decode(data) } catch (_: IllegalArgumentException) { null }
