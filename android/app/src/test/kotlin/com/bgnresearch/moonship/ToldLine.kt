package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import org.json.JSONArray
import org.json.JSONObject

/** A chat as this phone has it once a computer told these [items] and this [state] of it: what the app makes of a line, with nobody at its other end. */
internal fun toldLine(vararg items: JSONObject, state: JSONObject = JSONObject().put("phase", "quiet")): ChatLine {
    lateinit var said: (ByteArray) -> Unit
    val line = ChatLine(1, "test", "Ada")
    line.connect { _, receive, _ ->
        object : ChatPipe {
            override fun write(bytes: ByteArray) = true
            override fun close() = Unit
        }.also { said = receive }
    }
    fun say(json: JSONObject) = said((json.toString() + "\n").toByteArray())
    say(JSONObject().put("hello", 1).put("version", "0.51.0").put("chat", "9f").put("epoch", "k").put("agent", "claude").put("name", "Claude Code").put("folder", "/orbit"))
    say(JSONObject().put("n", 1).put("first", true).put("more", false).put("set", JSONArray(items.toList())).put("state", state))
    return line
}

/** One item of such a chat. */
internal fun toldItem(item: JSONObject, state: JSONObject = JSONObject().put("phase", "quiet")): ChatItem = toldLine(item, state = state).items.first { it.id == item.getString("id") }
