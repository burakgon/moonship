package com.bgnresearch.moonship.kit

import android.app.LocaleManager
import android.graphics.Bitmap
import android.os.Build
import android.os.LocaleList
import android.os.ParcelFileDescriptor
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.MoonTheme
import com.bgnresearch.moonship.Preferences
import com.bgnresearch.moonship.picture
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** One way the app can look: the theme, the language, the size of the words. */
internal data class Look(val theme: String, val language: String, val text: String) {
    override fun toString() = "$theme-$language-$text"
}

/** Gives the phone the text size and the app the language of [look] before the test's window opens, and gives them back. They are
 * the system's own: a menu, a dialog and a sheet have windows of their own, which a value given to the page does not reach. */
internal class LookRule(private val look: Look) : ExternalResource() {
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private var size = "1.0"
    private var languages = LocaleList.getEmptyLocaleList()

    override fun before() {
        assumeTrue(Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU)
        size = shell("settings get system font_scale").ifEmpty { "1.0" }.let { if (it == "null") "1.0" else it }
        val manager = instrumentation.targetContext.getSystemService(LocaleManager::class.java)
        languages = manager.applicationLocales
        shell("settings put system font_scale ${look.text}")
        manager.applicationLocales = LocaleList.forLanguageTags(look.language)
        // The app's process hears of both a moment later; a window opened before that would be made anew under the test.
        val until = System.currentTimeMillis() + 5_000
        while (System.currentTimeMillis() < until && !there()) Thread.sleep(50)
    }

    private fun there() = instrumentation.targetContext.applicationContext.resources.configuration.let {
        it.fontScale == look.text.toFloat() && it.locales[0].language == look.language
    }

    override fun after() {
        shell("settings put system font_scale $size")
        instrumentation.targetContext.getSystemService(LocaleManager::class.java).applicationLocales = languages
    }

    private fun shell(command: String) = ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(command))
        .use { it.readBytes().decodeToString().trim() }
}

/** Draws every piece of the kit in every state and every look, 360 dp wide, and holds what is true of all of them: a control is large
 * enough for a finger and has a name, no word is cut or broken, and no two controls lie on each other. With `capture=yes` it leaves a
 * picture of each. */
@RunWith(Parameterized::class)
internal class KitGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "2.0").map { Look(theme, language, it) } } }
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private var page by mutableStateOf("")
    private var scroll = ScrollState(0)
    private val wrong = mutableListOf<String>()

    @Test fun everyPieceInThisLook() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        ui.runOnUiThread {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
        }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().background(Plane.ground).safeDrawingPadding()) {
                    key(page) {
                        val place = rememberScrollState().also { scroll = it }
                        KitGallery.pages[page]?.let { Column(Modifier.widthIn(max = 360.dp).verticalScroll(place), content = it) }
                        KitGallery.overlays[page]?.invoke()
                    }
                }
            }
        }
        assertEquals(look.text.toFloat(), ui.activity.resources.configuration.fontScale)
        for (name in KitGallery.pages.keys + KitGallery.overlays.keys) {
            ui.runOnUiThread { page = name }
            ui.waitForIdle()
            // What waits before it shows itself is there now.
            ui.mainClock.advanceTimeBy(1_000)
            ui.waitForIdle()
            // A name goes wrong while it is typed.
            if (name == "name-wrong") ui.onNodeWithTag("name-field").performTextInput(KitGallery.TOO_LONG)
            hold(name)
            picture(name)
            if (name == "menu" || name == "menu-more") {
                inside(if (name == "menu") "menu-actions" else "menu-model")
                hold("$name-in")
                shot("$name-in")
            }
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    private fun inside(tag: String) {
        ui.onNode(androidx.compose.ui.test.hasTestTag(tag)).fetchSemanticsNode().config[SemanticsActions.OnClick].action!!.let { ui.runOnUiThread { it() } }
        ui.waitForIdle()
    }

    /** What is true of every piece in every look. */
    private fun hold(name: String) {
        val density = ui.activity.resources.displayMetrics.density
        // A strip keeps rows it does not show, which stand nowhere; and what lies behind a sheet covers the whole window.
        val pressed = ui.onAllNodes(hasClickAction()).fetchSemanticsNodes().filter { it.layoutInfo.isPlaced && it.size != it.root?.semanticsOwner?.rootSemanticsNode?.size }
        for (node in pressed) {
            val said = said(node)
            if (said.isEmpty()) wrong += "$look $name: a control has no name (${node.config.getOrNull(SemanticsProperties.TestTag)})"
            if (node.size.width < 48 * density - 1 || node.size.height < 48 * density - 1)
                wrong += "$look $name: “$said” is ${(node.size.width / density).toInt()} × ${(node.size.height / density).toInt()} dp"
        }
        for ((n, one) in pressed.withIndex()) for (other in pressed.drop(n + 1)) {
            if (one.root != other.root || holds(one, other) || holds(other, one)) continue
            val both = one.boundsInRoot.intersect(other.boundsInRoot)
            if (both.width > 1 && both.height > 1) wrong += "$look $name: “${said(one)}” and “${said(other)}” lie on each other"
        }
        for (node in ui.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult), useUnmergedTree = true).fetchSemanticsNodes()) {
            val laid = mutableListOf<TextLayoutResult>()
            if (node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid) != true) continue
            for (result in laid) {
                val text = result.layoutInput.text.text
                val lines = 0 until result.lineCount
                val cut = result.multiParagraph.didExceedMaxLines || lines.any { result.isLineEllipsized(it) } || result.multiParagraph.height > node.size.height + 1 ||
                    lines.any { result.getLineRight(it) - result.getLineLeft(it) > node.size.width + 1 }
                if (cut && text.replace("\u200B", "") !in KitGallery.long && node.config.getOrNull(SemanticsActions.SetText) == null) wrong += "$look $name: “${text.take(40)}” is cut"
                if (breaksWord(text, lines.toList().dropLast(1).map { result.getLineEnd(it) })) wrong += "$look $name: “${text.take(40)}” breaks a word"
            }
        }
    }

    private fun holds(outer: SemanticsNode, inner: SemanticsNode): Boolean = generateSequence(inner.parent) { it.parent }.any { it.id == outer.id }

    private fun said(node: SemanticsNode) = (node.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
        node.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }).filter(String::isNotEmpty).joinToString(", ")

    private fun picture(name: String) {
        shot(name)
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        var part = 1
        while (scroll.canScrollForward) {
            val before = scroll.value
            // At once, without waiting for a scroll that is under way: the one that shows a field over the keyboard would never end then.
            ui.runOnUiThread { scroll.dispatchRawDelta(scroll.viewportSize * 0.9f) }
            ui.waitForIdle()
            if (scroll.value == before) break
            shot("$name-${++part}")
        }
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val image = ui.picture()
        File(instrumentation.targetContext.cacheDir, "test-kit-$look-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        image.recycle()
    }
}
