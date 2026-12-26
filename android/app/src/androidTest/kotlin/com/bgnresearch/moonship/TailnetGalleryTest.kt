package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.Tailnet
import com.bgnresearch.moonship.bridge.Tailnet.Stands
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** Tailscale in the app on a network that is made up: its page however it stands, its computers to choose one from, its row on the page Computers, and what stands where a
 * computer is not reached. It holds that nothing there is cut, and that what can be pressed is large enough for a finger. With `capture=yes` it leaves a picture of each;
 * `looks`, `sizes` and `pages` name the few that are wanted. */
@RunWith(Parameterized::class)
internal class TailnetGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "2.0").map { Look(theme, language, it) } } }
                .filter { look -> asked("looks")?.let { "$look" in it } != false }

        private fun asked(kind: String) = InstrumentationRegistry.getArguments().getString(kind)?.split(',')
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    private val wrong = mutableListOf<String>()

    private class Shown(val content: @Composable () -> Unit)
    private var page by mutableStateOf<Pair<Shown, DpSize>?>(null)

    private val computers = listOf("attic" to false, "MacBook-Pro" to true, "orbit-render-node-eu-west-1" to true, "studio" to true)
        .mapIndexed { at, (name, online) -> Tailnet.Machine("n$at", name, "$name.example.ts.net", "100.64.0.${at + 7}", "linux", online) }
    private fun stand(stands: Stands, why: String = "", computers: List<Tailnet.Machine> = this.computers) = TailnetStand(Tailnet.State(1, stands, signedIn = true, account = "ada@example.com",
        network = "example.com", name = "moonship-pixel-10-pro", address = "100.64.0.3", why = why, command = if (stands == Stands.Locked) "tailscale lock sign nodekey:${"5e1f".repeat(16)} tlpub:${"9a0c".repeat(16)}" else "",
        computers = computers))
    private val nobody = TailnetStand()

    private fun page(stand: TailnetStand) = Shown { TailnetView(stand, TailnetActs()) {} }
    private fun list(stand: TailnetStand) = Shown {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            tailnetComputers(stand, TailnetActs(), "", {}, { it.name == "MacBook-Pro" }, {}) {}
        }
    }
    /** As they stand under one another on the pages of a computer that was not reached. */
    private fun beside(vararg stands: TailnetStand) = Shown {
        Column(Modifier.padding(16.dp), Arrangement.spacedBy(28.dp)) { stands.forEach { TailnetOffer(it, TailnetActs()) } }
    }

    private val pages by lazy {
        val off = stand(Stands.Off).copy(paused = true)
        linkedMapOf(
            "nobody" to page(nobody),
            "waits" to page(nobody.copy(signingIn = true)),
            "unreached" to page(nobody.copy(broken = R.string.tailscale_unreached)),
            "on" to page(stand(Stands.On)),
            "off" to page(off),
            "starting" to page(stand(Stands.Starting)),
            "approval" to page(stand(Stands.Approval)),
            "locked" to page(stand(Stands.Locked)),
            "expired" to page(stand(Stands.Expired)),
            "failed" to page(stand(Stands.Failed, "open state: no space left on device")),
            "list" to list(stand(Stands.On)),
            "list-none" to list(stand(Stands.On, computers = emptyList())),
            "list-starting" to list(stand(Stands.Starting)),
            "list-off" to list(off),
            "list-nobody" to Shown { Column(Modifier.padding(16.dp)) { TailnetSignIn(nobody, TailnetActs()) } },
            "beside" to beside(nobody, nobody.copy(signingIn = true), off),
            "beside-needs" to beside(stand(Stands.Approval), stand(Stands.Expired), stand(Stands.Failed)),
            "rows" to Shown { Column(Modifier.padding(16.dp), Arrangement.spacedBy(12.dp)) {
                for (one in listOf(nobody, stand(Stands.On), stand(Stands.Approval), off)) Group { TailnetRow(one) {} }
            } },
            "why" to Shown { WhyView("studio", {}, listOf(t(R.string.net_address) to "studio.example.ts.net", t(R.string.panel_account) to "ada"), t(R.string.net_why_silent), null,
                listOf(t(R.string.net_why_open), t(R.string.net_why_near)), { TailnetOffer(nobody, TailnetActs(), Modifier.padding(start = 17.dp, end = 17.dp, bottom = 14.dp)) }) {} },
        )
    }

    @Test fun everyStateInThisLook() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        ui.runOnUiThread {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
        }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    page?.let { now -> key(now) {
                        InWindow(now.second.width, now.second.height, look.text.toFloat()) { Box(Modifier.fillMaxSize().background(Plane.ground)) { now.first.content() } }
                    } }
                }
            }
        }
        val small = DpSize(360.dp, 780.dp)
        for (size in if (look.text == "1.0") listOf(small, DpSize(411.dp, 860.dp), DpSize(590.dp, 660.dp), DpSize(840.dp, 900.dp)) else listOf(small)) for ((name, one) in pages) {
            if (asked("sizes")?.let { "${size.width.value.toInt()}" in it } == false || asked("pages")?.let { name in it } == false) continue
            ui.runOnUiThread { page = one to size }
            ui.waitForIdle()
            hold("$look ${size.width.value.toInt()} $name")
            shot("$look-${size.width.value.toInt()}-$name")
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    private fun hold(at: String) {
        val scale = ui.onNodeWithTag("window").fetchSemanticsNode().size.width / checkNotNull(page).second.width.value
        val all = ui.onAllNodes(hasClickAction()).fetchSemanticsNodes().mapNotNull { node -> node.config.getOrNull(SemanticsProperties.TestTag)?.let { it to node } }
        for ((tag, node) in all) if (node.size.height < 47.5f * scale || node.size.width < 47.5f * scale) wrong += "$at: $tag is too small for a finger, ${node.size}"
        // Of a row that goes on under the page's end only what is seen can be pressed.
        for ((a, one) in all.withIndex()) for (two in all.drop(a + 1))
            if (one.second.boundsInRoot.deflate(1f).overlaps(two.second.boundsInRoot.deflate(1f))) wrong += "$at: ${one.first} lies on ${two.first}"
        for (words in ui.cutIn("window")) wrong += "$at: “$words” is cut"
    }

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-tailnet-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        if (image !== all) image.recycle()
        all.recycle()
    }
}
