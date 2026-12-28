package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** What one reads in a conversation, in every look and on windows of several shapes: each of [ReadingScenes] is drawn whole, without a fault. With `capture=yes` it leaves a picture of each; `scenes=`,
 * `looks=` and `shapes=` name those that are wanted alone. */
@RunWith(Parameterized::class)
internal class ReadingGalleryTest(private val look: Look) {
    companion object {
        private fun asked(name: String): List<String>? = InstrumentationRegistry.getArguments().getString(name)?.split(',')?.filter { it.isNotEmpty() }

        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks(): List<Look> =
            asked("looks")?.map { it.split('-').let { (theme, language, text) -> Look(theme, language, text) } }
                ?: listOf(Look("light", "en", "1.0"), Look("dark", "tr", "1.0"), Look("dark", "en", "2.0"))
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    private var shown by mutableStateOf<Triple<ToldChat, Int, Int>?>(null)

    @Test fun whatIsReadInThisLook() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        ui.runOnUiThread {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
        }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    shown?.let { (chat, wide, high) -> key(chat, wide, high) { InWindow(wide.dp, high.dp, look.text.toFloat()) { chat.Front() } } }
                }
            }
        }
        val scenes = ReadingScenes(ui)
        for ((name, scene) in scenes.all.filter { (name) -> asked("scenes")?.contains(name) != false }) for (shape in asked("shapes") ?: listOf("411x820")) {
            val (wide, high) = shape.split('x').map { it.toInt() }
            lateinit var chat: ToldChat
            ui.runOnUiThread { chat = scene.chat(ui.activity).also { scene.begins(it) } }
            ui.runOnUiThread { shown = Triple(chat, wide, high) }
            ui.waitForIdle()
            ui.runOnUiThread { chat.isThere() }
            ui.waitForIdle()
            scene.goesOn(chat)
            ui.waitForIdle()
            // A page of an answer is drawn by a process of its own, a moment later.
            for ((room, page) in listOf("page-room" to "page-web", "page-large-back" to "page-large-web")) if (exists(room)) {
                ui.waitUntil(15_000) { exists(page) }
                Thread.sleep(1_200)
                ui.waitForIdle()
            }
            shot("$name-$shape-$look")
            ui.runOnUiThread { while (chat.fleet.panel != null) chat.fleet.back() }
        }
    }

    private fun exists(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-reading-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        all.recycle()
        image.recycle()
    }
}
