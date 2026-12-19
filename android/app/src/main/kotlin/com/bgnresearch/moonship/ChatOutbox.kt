package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import androidx.core.content.edit
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** A file chosen for a message, kept in the app until the message has gone. */
internal class ChatFile(val name: String, val type: String, val size: Long, val file: File, val image: Bitmap? = null) {
    fun json(): JSONObject = JSONObject().put("name", name).put("type", type).put("size", size).put("path", file.path)

    companion object {
        fun of(json: JSONObject) = ChatFile(json.getString("name"), json.optString("type", "application/octet-stream"),
            json.getLong("size"), File(json.getString("path")))
    }
}

/** A message said and not yet taken by the chat: it waits in the app, through
 * a lost connection and a restart of the app, and goes once, with its key. */
internal class Outgoing(val key: String, val text: String, val files: List<ChatFile>, val now: Boolean,
    /** Files already on the chat's computer (0.29): a message taken back, or a draft of the window's. */
    val kept: List<JSONObject> = emptyList()) {
    fun json(): JSONObject = JSONObject().put("key", key).put("text", text).put("now", now)
        .put("files", JSONArray().apply { files.forEach { put(it.json()) } })
        .put("kept", JSONArray().apply { kept.forEach { put(it) } })

    companion object {
        fun of(json: JSONObject) = Outgoing(json.getString("key"), json.optString("text"),
            json.optJSONArray("files")?.let { a -> (0 until a.length()).map { ChatFile.of(a.getJSONObject(it)) } }.orEmpty(),
            json.optBoolean("now", true),
            json.optJSONArray("kept")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty())
    }
}

/** Where a chat's draft and outbox are kept on this phone, by computer and chat. */
internal class ChatKeep(context: Context, computer: String, chat: String) {
    private val file = context.getSharedPreferences("chats", Context.MODE_PRIVATE)
    private val id = "$computer.$chat"
    /** Files of messages under way, in the app's own folder. */
    val folder = File(context.filesDir, "chat-outbox/" + chat.map { if (it.isLetterOrDigit() || it == '-') it else '_' }.joinToString(""))

    var draft: String
        get() = file.getString("draft.$id", "").orEmpty()
        set(value) { file.edit { putString("draft.$id", value) } }
    /** The words this phone and the chat last agreed the field holds (0.29): what differs from them was typed here since. */
    var synced: String
        get() = file.getString("synced.$id", "").orEmpty()
        set(value) { file.edit { putString("synced.$id", value) } }

    var outbox: List<Outgoing>
        get() = try {
            val array = JSONArray(file.getString("outbox.$id", "[]"))
            (0 until array.length()).map { Outgoing.of(array.getJSONObject(it)) }
        } catch (_: Exception) { emptyList() }
        set(value) { file.edit { putString("outbox.$id", JSONArray().apply { value.forEach { put(it.json()) } }.toString()) } }
}
