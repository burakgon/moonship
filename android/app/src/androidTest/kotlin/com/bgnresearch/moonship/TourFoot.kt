package com.bgnresearch.moonship

import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextInputSelection
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.text.TextRange
import java.io.File
import org.json.JSONObject
import org.junit.Test

/** The foot of a chat as it stands on a size of window: the one row, the one thing over it, what waits, and the menus that open from it.
 * Run with the sample work, `sample twob`. */
internal class TourFoot : Tour() {
    private fun seen(tag: String) = ui.waitUntil(10_000) { exists(tag) }
    private fun type(text: String) { node(FIELD).performTextInput(text); settle() }

    private fun queue(room: ChatRoom, words: String) {
        main { room.write(words); room.send(false) }
        waitFor("“$words” waits", 15_000) { room.waiting.any { it.text == words } }
    }

    private fun enclose(room: ChatRoom, name: String, type: String = "text/plain", write: (File) -> Unit) {
        val file = File(ui.runOnUiThread { room.writing.folder }.apply { mkdirs() }, name).also(write)
        main { room.writing.take(name, {}) { ChatFile(name, type, file.length(), file) } }
        waitFor("the file $name") { room.files.any { it.name == name } }
    }

    private fun emptied(room: ChatRoom) {
        main {
            for (file in room.files.toList()) room.writing.remove(file)
            room.write("")
        }
        settle()
    }

    /** Large words push [tag] out of sight. A finger brings it back: a chat at its end goes there again where something else moved it. */
    private fun up(tag: String) = repeat(6) {
        if (exists(tag) && node(tag).isDisplayed()) return@repeat
        // Slowly and not far: a quick one goes past it.
        node("chat-list").performTouchInput { swipeDown(centerY - height * .15f, centerY + height * .15f, 1_200) }
        settle()
    }

    @Test fun tour() {
        begin()
        part("working") {
            val room = chat(WORKS)
            waitFor("a turn at work", 30_000) { room.state?.working == true && room.items.any { it.id == "i18" } }
            shot("foot-working", 900)
            tap("chat-going")
            shot("foot-going", 500)
            back()
            write(FIELD)
            shot("foot-keyboard")
            type("Measure it on the cover")
            shot("foot-ways")
            node(FIELD).performTextReplacement("Measure it on the cover too, and say how many frames a hidden pane draws there")
            settle()
            shot("foot-two-lines")
            node(FIELD).performTextReplacement("Measure it on the cover too, and say how many frames a hidden pane draws there. Then do the same on the inner " +
                "screen, opened and upright, and write both into one table with the build, the screen and the frames.\n\nLeave the shown panes out of it.")
            settle()
            shot("foot-many-lines")
            hide()
            settle()
            shot("foot-many-lines-resting")
            main { room.write("Why is this slower?") }
            enclose(room, "frames.csv") { it.writeText("pane,frames\nhidden,0\n") }
            val screen = checkNotNull(instrumentation.uiAutomation.takeScreenshot())
            enclose(room, "The inner screen, opened, with both panes.jpg", "image/jpeg") { file ->
                file.outputStream().use { screen.copy(android.graphics.Bitmap.Config.ARGB_8888, false).compress(android.graphics.Bitmap.CompressFormat.JPEG, 70, it) }
            }
            settle()
            shot("foot-files", 500)
            write(FIELD)
            shot("foot-files-keyboard")
            emptied(room)
        }
        part("above") {
            val room = chat(WORKS)
            waitFor("a turn at work", 30_000) { room.items.any { it.id == "i18" } }
            node("chat-list").performTouchInput { swipeDown() }
            seen("chat-end")
            shot("foot-read-above", 500)
            tap("chat-end")
            ui.waitUntil(10_000) { !exists("chat-end") }
        }
        part("menus") {
            val room = chat(WORKS)
            tap("chat-add")
            shot("foot-add", 350)
            back()
            tap("chat-options")
            shot("foot-who", 350)
            tap("chat-model")
            shot("foot-who-model", 350)
            back()
            settle()
            if (exists("chat-may")) back()
            tap("chat-options")
            seen("access-full")
            tap("access-full")
            shot("foot-full-ask", 350)
            back()
            tap("chat-options")
            seen("chat-may")
            tap("chat-may")
            shot("foot-may", 500)
            back()
            tap("chat-options")
            tap("access-plan")
            waitFor("it plans first") { Access.of(room.state)?.plan?.second == true }
            shot("foot-plans", 400)
            main { room.option("mode", "default") }
        }
        part("found") {
            val room = chat(WORKS)
            write(FIELD)
            type("/")
            seen("chat-suggestions")
            shot("foot-slash")
            node(FIELD).performTextReplacement("/co")
            settle()
            shot("foot-slash-some")
            node(FIELD).performTextReplacement("Look at @ first")
            node(FIELD).performTextInputSelection(TextRange(9))
            seen("chat-suggestions")
            settle()
            shot("foot-at", 600)
            emptied(room)
        }
        part("waiting") {
            val room = chat(WORKS)
            queue(room, "Measure the shown panes too")
            shot("foot-one-waits", 500)
            write(FIELD)
            shot("foot-one-waits-keyboard")
            hide()
            for (words in listOf("Then run the bench again, three times, and keep the middle one", "Write what changed into the changelog", "Open a pull request")) queue(room, words)
            settle()
            shot("foot-four-wait", 500)
            tap("queue-all")
            shot("foot-all-wait", 400)
            tap("queue-all")
            write(FIELD)
            shot("foot-four-wait-keyboard")
            hide()
            val first = ui.runOnUiThread { room.waiting.first().id }
            up("waiting-more-$first")
            tap("waiting-more-$first")
            shot("foot-waiting-menu", 350)
            tap("waiting-change-$first")
            settle(14)
            shot("foot-changing-keyboard", 500)
            hide()
            shot("foot-changing", 300)
            tap("chat-cancel-edit")
            settle(10)
            main { room.stop() }
            waitFor("paused", 20_000) { room.state?.working == false && room.state?.held != null }
            shot("foot-paused", 600)
            up("queue-clear-all")
            tap("queue-clear-all")
            shot("foot-clear-asks", 350)
            back()
            main { for (item in room.waiting) room.drop(item.id) }
            waitFor("nothing waits") { room.waiting.isEmpty() }
            shot("foot-idle", 500)
            type("Measure it on the cover")
            hide()
            shot("foot-idle-written")
            emptied(room)
        }
        part("approval") {
            val room = chat("Approve a long command")
            waitFor("the approval", 30_000) { room.asking != null }
            shot("foot-approval", 900)
            write(FIELD)
            shot("foot-approval-keyboard", 400)
            type("Use the short bench")
            shot("foot-approval-no")
            main { room.write("Also bump the version") }
            settle()
            shot("foot-approval-own-words")
            hide()
            shot("foot-approval-own-words-resting", 300)
            emptied(room)
        }
        part("question") {
            val room = chat("Skip idle frames")
            waitFor("the question", 40_000) { room.asking?.id == "i24" }
            shot("foot-question", 900)
            write(FIELD)
            shot("foot-question-keyboard", 400)
            emptied(room)
            hide()
            seen("choice-own")
            scroll("choice-own")
            tap("choice-own")
            write("own-words")
            shot("foot-question-own", 400)
        }
        part("trust") {
            val room = chat("Trust a folder")
            waitFor("the trust question", 30_000) { room.asking != null }
            shot("foot-trust", 900)
        }
        part("limit") {
            val room = chat("Go on after the limit")
            waitFor("the plan's stop", 30_000) { room.stopsAtPlan }
            shot("foot-limit", 900)
            write(FIELD)
            shot("foot-limit-keyboard", 400)
            emptied(room)
        }
        part("switch") {
            chat("Go on after the limit")
            tap("workspace-form")
            shot("foot-switched", 1_500)
            open("notes")
            shot("foot-terminal", 700)
        }
        part("refused") {
            val room = chat("Skip idle frames")
            main { room.writing.say("Go on with the bench", now = true, first = JSONObject().put("do", "option").put("id", "none").put("value", "x")) }
            seen("unsent-why")
            shot("foot-refused", 500)
            tap("unsent-more")
            shot("foot-refused-menu", 350)
            tap("unsent-drop")
        }
        part("offline") {
            val room = chat("Go on after the limit")
            main { host.disconnect() }
            waitFor("no connection", 15_000) { !room.connected }
            shot("foot-offline", 700)
            main { room.write("Then run the bench again"); room.send(true) }
            shot("foot-offline-waits", 1_200)
            write(FIELD)
            shot("foot-offline-keyboard", 300)
            hide()
            main { fleet.connect(room.host) }
            waitFor("it went", 40_000) { room.outbox.isEmpty() }
        }
    }

    private companion object {
        const val FIELD = "chat-field"
        const val WORKS = "Measure the hidden panes"
    }
}
