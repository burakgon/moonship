package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONObject

/** A made-up chat at its own page, in a window whose size, theme, language and size of words can be changed while it stands: so one test presses a thing and, where a run
 * asks for pictures (`-e capture yes`), leaves one of it in each look. */
internal class ChatStage(private val ui: AndroidComposeTestRule<*, ComponentActivity>, private val name: String) {
    data class Look(val theme: String = "light", val language: String = "en", val wide: Int = 411, val high: Int = 860, val text: Float = 1f)

    lateinit var chat: ToldChat
        private set
    lateinit var settings: Preferences
        private set
    private var look by mutableStateOf(Look())
    val room get() = chat.room
    /** What stands in the place of the chat. */
    private var other by mutableStateOf<(@androidx.compose.runtime.Composable () -> Unit)?>(null)
    fun draws(what: @androidx.compose.runtime.Composable () -> Unit) = main { other = what }

    fun draw(vararg can: String = arrayOf("queue", "steer", "stop", "draft", "move"), follows: Boolean = false, agent: Pair<String, String> = "claude" to "Claude Code", version: String = "0.51.0") {
        settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        ui.runOnUiThread { chat = ToldChat(ui.activity, *can, follows = follows, agent = agent, version = version) }
        ui.setContent { MoonTheme(settings) { Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(look.wide.dp, look.high.dp, look.text, look.language) { other?.invoke() ?: chat.Screen() } } } }
        ui.waitForIdle()
        main { chat.isThere() }
    }

    fun main(block: () -> Unit) {
        ui.runOnUiThread(block)
        ui.waitForIdle()
    }

    fun there(tag: String) = ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    fun seen(tag: String, there: Boolean = true) = ui.waitUntil("$tag is there: $there", 5_000) { there(tag) == there }
    fun tap(tag: String) {
        seen(tag)
        ui.onNodeWithTag(tag).performClick()
        ui.waitForIdle()
    }
    /** What a card takes no press before: it has stood there long enough for one to be meant. */
    fun settles() = Thread.sleep(450)
    fun reads(words: String) = ui.onAllNodesWithText(words, substring = true, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
    /** Whether it is the one that is chosen: a step, a tab. */
    fun chosen(tag: String) = ui.onAllNodesWithTag(tag, useUnmergedTree = true).fetchSemanticsNodes().any { it.config.getOrNull(SemanticsProperties.Selected) == true }
    /** All words that carry [tag], or stand in it. */
    fun words(tag: String): String = ui.onNodeWithTag(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text).orEmpty().joinToString("\n") { it.text }

    /** A picture of what stands there in each of [looks], where the run asks for them. */
    fun shows(what: String, vararg looks: Look = LOOKS) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val was = look
        for (one in looks) {
            ui.runOnUiThread { settings.selectTheme(one.theme); look = one }
            ui.waitForIdle()
            ui.mainClock.advanceTimeBy(600)
            val all = ui.picture()
            val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
            val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
            File(ui.activity.cacheDir, "test-$name-$what-${one.theme}-${one.language}-${one.wide}${if (one.text == 1f) "" else "-large"}.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
            all.recycle()
            image.recycle()
        }
        ui.runOnUiThread { settings.selectTheme(was.theme); look = was }
        ui.waitForIdle()
    }

    companion object {
        /** The phone in light and dark, a narrow one in Turkish, and large words. */
        val LOOKS = arrayOf(Look(), Look("dark"), Look("light", "tr", 360, 780), Look("dark", "en", 411, 860, 1.5f))
        val WIDE = Look("light", "en", 840, 700)
        /** The same in the dark. */
        val WIDE_DARK = Look("dark", "en", 840, 700)
        fun item(json: String) = JSONObject(json)
        /** What the chat does since some moments. */
        fun phase(name: String): JSONObject = JSONObject().put("phase", name).put("turn", JSONObject().put("began", System.currentTimeMillis() - 40_000))
        val SIDEWAYS = Look("dark", "tr", 840, 360)
    }
}
