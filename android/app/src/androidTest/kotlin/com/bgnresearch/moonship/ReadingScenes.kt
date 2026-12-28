package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import org.json.JSONObject

/** Conversations to look at, made up: each as it is before it is opened, and what comes of it then. */
internal class ReadingScenes(private val ui: AndroidComposeTestRule<*, ComponentActivity>) {
    class Scene(val chat: (ComponentActivity) -> ToldChat = { ToldChat(it, version = "0.51.0") }, val begins: (ToldChat) -> Unit, val goesOn: (ToldChat) -> Unit = {})

    private var at = 0
    private fun item(id: String, kind: String, turn: String? = null) = JSONObject().put("id", id).put("kind", kind).put("at", ++at).putOpt("turn", turn)
    private fun said(id: String, text: String) = item(id, "user").put("text", text).put("state", "sent")
    private fun turn(id: String, end: String? = null) = item(id, "turn").put("began", 5).apply { if (end != null) put("ms", 84_000).put("end", end) }
    private fun words(id: String, turn: String, text: String) = item(id, "text", turn).put("text", text)
    private fun step(id: String, turn: String, verb: String, title: String, what: String) = item(id, "step", turn).put("verb", verb).put("title", title).put("what", what).put("state", "done")
    private val works = JSONObject().put("phase", "working").put("now", JSONObject().put("text", "Thinking").put("since", System.currentTimeMillis() - 4_000))

    /** Somebody writes [text] in it, and the chat has it a moment later. */
    private fun ToldChat.says(id: String, text: String) {
        ui.runOnUiThread { room.writing.say(text, now = true) }
        ui.waitForIdle()
        ui.runOnUiThread { tells(said(id, text), turn("t$id"), more = works) }
        ui.waitForIdle()
    }

    private fun ToldChat.before() = tells(said("u1", "Which tests of the timer are slow?"), turn("t1", "done"), step("s1", "t1", "run", "Ran", "cargo test timer"),
        words("w1", "t1", "Two of them:\n\n- `timer_sleeps` waits a whole second for a frame that never comes\n- `timer_wakes` starts three programs, one after the other\n\nBoth can be made to take no time at all."))

    val all: Map<String, Scene> = linkedMapOf(
        "sent" to Scene(begins = { it.before() }, goesOn = { it.says("u2", "Then make the first one quick, and leave the other as it is.") }),
        "answered" to Scene(begins = { it.before() }, goesOn = { chat ->
            chat.says("u2", "Then make the first one quick, and leave the other as it is.")
            ui.runOnUiThread {
                chat.tells(step("s2", "tu2", "read", "Read", "src/timer.rs"), step("s3", "tu2", "edit", "Edited", "src/timer.rs"), words("w2", "tu2", "`timer_sleeps` has a clock of its own now, which the test moves by hand."), turn("tu2", "done"))
            }
        }),
        // An answer that shows a page its agent drew.
        "page" to Scene(begins = { chat ->
            chat.tells(said("u1", "How long do the tests take on each computer?"), turn("t1", "done"),
                words("w1", "t1", "The timer is the slowest part everywhere:\n\n::moonship-visual{file=\"suresi-7c1e.html\" title=\"Time of each test, by computer\"}\n\nOn the oldest one it is **two thirds** of the whole."))
        }),
    )
}
