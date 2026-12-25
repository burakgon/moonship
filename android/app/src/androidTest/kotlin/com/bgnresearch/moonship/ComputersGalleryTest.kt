package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.NetworkAsk
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** The page of the computers, the row at the end of the list of agents and an agent's question, on computers that are made up: from one to twelve, here and away, on a
 * narrow phone, on a larger one and in the place beside the list of a wide window. It holds what is true of all of it: no name that has room is cut, what can be pressed
 * is large enough for a finger, and no two of these lie on each other. With `capture=yes` it leaves a picture of each; `looks`, `sizes` and `pages` name the few
 * that are wanted. */
@RunWith(Parameterized::class)
internal class ComputersGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "2.0").map { Look(theme, language, it) } } }
                .filter { look -> asked("looks")?.let { "$look" in it } != false }

        /** Of one kind these alone, where whoever runs this names them: `looks=light-tr-1.0,dark-en-1.0`. */
        private fun asked(kind: String) = InstrumentationRegistry.getArguments().getString(kind)?.split(',')

        private val MAC = One("MacBook Pro", DeviceKind.Laptop)
        private val BEHIND = listOf(One("studio", DeviceKind.Desktop), One("mac-mini", DeviceKind.Server), One("pc", DeviceKind.Desktop))
        private val MORE = listOf("attic", "build-1", "build-2", "Mac Studio", "lab", "office", "render", "backup").mapIndexed { at, name ->
            One(name, if (at in 1..2) DeviceKind.Server else DeviceKind.Desktop) }
        private fun List<One>.now(reach: Reach, through: String? = null) = map { it.copy(reach = reach, through = through) }
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    private val wrong = mutableListOf<String>()

    /** A computer as it is told: how it stands, over which other one it is reached, what is said of it and helps where something is the matter, and whether it waits for
     * the person. [account]: another one has its name. */
    private data class One(val name: String, val kind: DeviceKind, val reach: Reach = Reach.Connected, val through: String? = null, val says: String? = null, val helps: WayBack? = null,
        val asks: Boolean = false, val account: String? = null) {
        val id = name + account.orEmpty()
    }

    private class Shown(val content: @Composable () -> Unit)
    private var page by mutableStateOf<Pair<Shown, DpSize>?>(null)

    private fun page(all: List<One>, comes: Boolean = false) = Shown {
        val here = all.filter { it.reach != Reach.Offered }
        val more = all - here.toSet()
        // The one that has the others is away: none of them can come.
        val ready = all.firstOrNull()?.reach != Reach.Away
        ComputersView(MapDevice(listOf("phone"), "Pixel 10 Pro", DeviceKind.Phone, Reach.Connected, t(R.string.net_this_phone), "map-phone") {}, all.map { one ->
            val reach = if (comes && one.reach == Reach.Offered) Reach.Coming else one.reach
            MapDevice(listOf(one.id), one.name, one.kind, reach, when (reach) {
                Reach.Connected -> t(R.string.connected)
                Reach.Coming -> t(R.string.connecting)
                Reach.Away -> t(R.string.not_connected)
                Reach.Offered -> t(if (ready) R.string.net_add else R.string.not_connected)
            }, "map-" + one.id, press = {}.takeIf { reach != Reach.Offered || ready })
        }, if (more.isEmpty() || !ready) null else MoreToAdd(more.map { it.name }, comes) {}, {}, {},
            here.filter { it.reach == Reach.Away && it.helps == WayBack.Connect }.map { it.name }, {}, if (here.isEmpty()) null else ({
            here.forEachIndexed { at, one ->
                if (at > 0) Between()
                val said = when {
                    one.says != null -> one.says
                    one.reach == Reach.Connected -> runs(BuildConfig.VERSION_NAME, one.through != null)
                    one.reach == Reach.Coming -> t(R.string.connecting)
                    // Of one that waits for the computer in between only the way there is said.
                    else -> t(R.string.not_connected).takeIf { one.through == null || one.helps != null }
                }
                ComputerFace(one.name, one.kind, one.reach, listOfNotNull(one.through?.let { t(R.string.net_through, it) }, said).joinToString(" · "), if (one.asks) ink.warning else ink.muted,
                    one.id, account = one.account, needs = one.helps?.let { t(it.short) }, open = {}) { Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("more-computer-menu-${one.id}")) {} }
            }
        }))
    }

    private fun line(content: @Composable () -> Unit) = Shown {
        Column(Modifier.fillMaxSize().background(Plane.ground), horizontalAlignment = Alignment.CenterHorizontally) { content() }
    }

    private fun asks(ask: NetworkAsk) = Shown { QuestionSheet(ask, {}) {} }
    private val question = NetworkAsk(7, "Claude Code", "moonship", "Pixel 10 Pro", true, listOf("studio", "pc"), emptyList(), true)

    private val pages by lazy {
        val over = MAC.name
        linkedMapOf(
            "none" to page(emptyList()),
            "one" to page(listOf(MAC)),
            "three-more" to page(listOf(MAC) + BEHIND.now(Reach.Offered)),
            "one-more" to page(listOf(MAC) + BEHIND.take(1).now(Reach.Offered)),
            "coming" to page(listOf(MAC) + BEHIND.now(Reach.Offered), comes = true),
            "connecting" to page(listOf(MAC) + BEHIND.now(Reach.Coming, over)),
            "all" to page(listOf(MAC) + BEHIND.now(Reach.Connected, over)),
            // It sleeps before the others came, and after: then it alone says so.
            "asleep-more" to page(listOf(MAC.copy(reach = Reach.Away, helps = WayBack.Connect)) + BEHIND.now(Reach.Offered)),
            "asleep" to page(listOf(MAC.copy(reach = Reach.Away, says = said(R.string.net_silent_more, 3), helps = WayBack.Connect)) +
                BEHIND.now(Reach.Away, over)),
            "one-away" to page(listOf(MAC, BEHIND[0].copy(through = over), BEHIND[1].copy(reach = Reach.Away, through = over, helps = WayBack.Connect), BEHIND[2])),
            "forgotten" to page(listOf(MAC.copy(reach = Reach.Away, says = said(R.string.net_forgot_under), helps = WayBack.Again, asks = true)) + BEHIND.now(Reach.Away, over)),
            // Each waits for something else from the person.
            "waiting" to page(listOf(MAC, BEHIND[0].copy(reach = Reach.Away, says = said(R.string.line_sign_in_needed), helps = WayBack.SignIn, asks = true),
                BEHIND[1].copy(reach = Reach.Away, says = said(R.string.line_another, "mac-mini.local"), helps = WayBack.Look, asks = true),
                BEHIND[2].copy(reach = Reach.Away, says = said(R.string.net_restarted), helps = WayBack.Review, asks = true))),
            "same-name" to page(listOf(MAC.copy(account = "ada@10.0.0.4"), MAC.copy(reach = Reach.Away, helps = WayBack.Connect, account = "ada@studio.local"))),
            "nine" to page(listOf(MAC) + BEHIND.now(Reach.Connected, over) + MORE.take(3).now(Reach.Offered) + MORE.subList(3, 5).now(Reach.Away).map { it.copy(helps = WayBack.Connect) }),
            "twelve" to page(listOf(MAC) + (BEHIND + MORE).now(Reach.Connected, over)),
            "long" to page(listOf(One("Ada’s MacBook Pro in the Office", DeviceKind.Laptop), One("orbit-render-node-eu-west-1", DeviceKind.Server, Reach.Connected, "Ada’s MacBook Pro in the Office"))),
            "why" to Shown { WhyView(over, {}, listOf(t(R.string.net_address) to "macbook-pro.local", t(R.string.connection) to t(R.string.net_directly),
                t(R.string.address_alt) to "macbook-pro.tail1234.ts.net", t(R.string.panel_account) to "ada", t(R.string.net_why_sign_in) to t(R.string.net_why_code)), t(R.string.net_why_silent),
                t(R.string.reconnecting), listOf(t(R.string.net_why_open), t(R.string.net_why_near), t(R.string.net_why_listed), t(R.string.net_why_login))) {} },
            "why-through" to Shown { WhyView("studio", {}, listOf(t(R.string.connection) to t(R.string.net_through, over)), saidSentences("studio does not answer."), null,
                listOf(t(R.string.net_why_open), t(R.string.net_has_it, over))) {} },
            "unknown" to Shown { UnknownComputer(Profile("studio", Endpoint("studio.local", "ada", 22, listOf("SHA256:" + "k7Qf".repeat(10) + "k7Q"))), {}) {} },
            "row-all" to line { QuietRow(t(R.string.net_has_more, over, 3), t(R.string.net_add_all), "network-more", Modifier, leave = {}) {} },
            "row-one" to line { QuietRow(t(R.string.net_has_one, over, "studio"), t(R.string.net_add), "network-more", Modifier, leave = {}) {} },
            "row-comes" to line { QuietRow(t(R.string.net_connecting, 3), null, "network-more") {} },
            "row-asks" to line { QuietRow(t(R.string.net_asks_change, "Claude Code"), t(R.string.net_answer), "network-ask", Modifier) {} },
            "row-again" to line { QuietRow(t(R.string.net_forgot, over), t(R.string.net_again), "network-again", Modifier) {} },
            "question" to asks(question.copy(all = false)),
            "question-all" to asks(question),
            "question-other" to asks(question.copy(phone = "Pixel Tablet", you = false, all = false, project = "", leaves = listOf("attic"))),
        )
    }
    /** In the language of this look. */
    private fun said(words: Int, vararg values: Any) = ui.activity.getString(words, *values)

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
        // Beside the list of a wide window, and on a phone of the usual size.
        for (size in if (look.text == "1.0") listOf(small, DpSize(411.dp, 860.dp), DpSize(590.dp, 660.dp)) else listOf(small)) for ((name, one) in pages) {
            if (asked("sizes")?.let { "${size.width.value.toInt()}" in it } == false || asked("pages")?.let { name in it } == false) continue
            ui.runOnUiThread { page = one to size }
            ui.waitForIdle()
            ui.mainClock.advanceTimeBy(1_500)
            ui.waitForIdle()
            hold("$look ${size.width.value.toInt()} $name", name)
            shot("$look-${size.width.value.toInt()}-$name")
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    private fun hold(at: String, name: String) {
        val scale = ui.onNodeWithTag("window").fetchSemanticsNode().size.width / checkNotNull(page).second.width.value
        val all = ui.onAllNodes(hasClickAction()).fetchSemanticsNodes().mapNotNull { node ->
            node.config.getOrNull(SemanticsProperties.TestTag)?.let { it to Rect(node.positionInRoot, Size(node.size.width.toFloat(), node.size.height.toFloat())) }
        }
        for ((tag, place) in all) if (place.height < 47.5f * scale || place.width < 47.5f * scale) wrong += "$at: $tag is too small for a finger, ${place.size / scale}"
        // A row can be pressed as a whole, and so can what stands at its end: two rows and two of these never lie on each other.
        val menus = all.filter { it.first.startsWith("more-computer-menu-") }.associate { it.first.removePrefix("more-computer-menu-") to it.second }
        for (kind in listOf("more-computer-", "computer-act-", "map-")) all.filter { it.first.startsWith(kind) && "menu" !in it.first }.let { alike ->
            for ((a, one) in alike.withIndex()) for (two in alike.drop(a + 1))
                if (one.second.deflate(1f).overlaps(two.second.deflate(1f))) wrong += "$at: ${one.first} lies on ${two.first}"
        }
        // "…" is at the end of every row, however long its words are.
        for ((tag, row) in all) menus[tag.removePrefix("more-computer-")]?.let { if (it.right < row.right - scale || it.width > 60 * scale) wrong += "$at: $tag has its “…” at $it, and ends at ${row.right}" }
        if (name != "long" && look.text == "1.0") for (words in cut(if (name.startsWith("row") || name.startsWith("why") || name == "unknown") "window" else if (name.startsWith("question")) "sheet" else "computers-page")) wrong += "$at: “$words” is cut"
    }

    private fun cut(tag: String) = if (ui.onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.TestTag, tag)).fetchSemanticsNodes().isEmpty()) emptyList() else ui.cutIn(tag)

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        // A sheet has the whole screen.
        val image = if ("question" in name) all else Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()),
            at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-computers-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        if (image !== all) image.recycle()
        all.recycle()
    }
}
