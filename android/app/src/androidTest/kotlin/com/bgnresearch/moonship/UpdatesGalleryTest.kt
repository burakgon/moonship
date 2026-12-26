package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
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
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentSetup
import com.bgnresearch.moonship.bridge.ByItself
import com.bgnresearch.moonship.bridge.UpdateAbility
import com.bgnresearch.moonship.bridge.UpdateEntry
import com.bgnresearch.moonship.bridge.UpdateThing
import com.bgnresearch.moonship.bridge.VersionReading
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import java.util.Locale
import java.util.TimeZone
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** The page of updates on computers that are made up: what is behind, each way an update goes, what comes by itself, what Moonship gives to agents, an older Moonship, and
 * nothing to do; on a narrow phone, a larger one, an open fold and in the place beside a list. It holds that nothing there is cut, and that what can be pressed is large enough for a finger. With `capture=yes` it leaves a
 * picture of each; `looks`, `sizes` and `pages` name the few that are wanted. */
@RunWith(Parameterized::class)
internal class UpdatesGalleryTest(private val look: Look) {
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

    private val can = UpdateAbility(versions = true, agents = true, moonship = true)
    private fun reading(from: String, to: String = from, runs: Boolean = true) =
        VersionReading("/bin/$from$to", from, to, if (from == to) VersionReading.State.Current else VersionReading.State.Behind, runs = runs)
    private fun moonship(from: String, to: String = from, entry: UpdateEntry? = null) = UpdateThing(emptyList(), reading(from, to), entry)
    private fun agent(id: String, from: String, to: String = from, entry: UpdateEntry? = null) = UpdateThing(listOf(AgentProfile(id, id)), reading(from, to), entry)
    private fun entry(state: UpdateEntry.State, says: String = "", moonship: Boolean = false, terminal: Int? = null, atWork: Int = 0, minutes: Int = 0, kept: Int = 0, window: Boolean = false,
        itself: Boolean = false, at: Long = 0) = UpdateEntry(1, if (moonship) UpdateEntry.Kind.Moonship else UpdateEntry.Kind.Update, emptyList(), "", state = state, atWork = atWork,
            minutes = minutes, says = says, terminal = terminal, kept = kept, windowWaits = window, byItself = itself, at = at)

    /** 26 December 2026, 16:05 in Istanbul. */
    private val now = 1_798_290_300L
    private val clock get() = PlanClock(now, TimeZone.getTimeZone("Europe/Istanbul"), Locale.forLanguageTag(look.language))
    private fun setup(vararg rows: Pair<String, AgentSetup.State>, able: Boolean = true) =
        AgentSetup(rows.map { (id, state) -> AgentSetup.Row(id, state, if (state == AgentSetup.State.Cannot) "it is not valid JSON" else "") })
            .let { SetupRow(it.lines(emptyList(), able), able && it.wishes.isNotEmpty()) }
    private val whole get() = setup("claude" to AgentSetup.State.Set, "codex" to AgentSetup.State.Set, "pi" to AgentSetup.State.Set)

    private fun card(name: String, vararg things: UpdateThing, can: UpdateAbility = this.can, reads: Boolean = false, setup: SetupRow? = null, itself: ByItself? = null,
        net: (@Composable () -> Unit)? = null): UpdateCard {
        val starts = startable(things.toList(), can, itself)
        val rows = UpdateThing.inOrder(things.toList()).map { UpdateRow(it, it.acts(it.startable && (it.isMoonship || can.agents))) }
        return UpdateCard(name, name, rows, UpdateSum(starts.count { it.isMoonship }, starts.count { !it.isMoonship }, things.count { it.underWay }), reads,
            later = !can.agents && things.any { !it.isMoonship && it.reading.updatable }, setup, itself, clock = clock, net = net)
    }

    private fun page(vararg cards: UpdateCard, place: (@Composable () -> Unit)? = null) = Shown {
        val sum = cards.map { it.sum }.fold(UpdateSum(), UpdateSum::plus)
        UpdatesView(cards.toList(), { _, _, _ -> }, {}, {}, { _, _ -> }, {}, place = place, foot = if (sum.starts || sum.going > 0) ({ UpdatesFoot(sum, cards.size == 1) {} }) else null)
    }

    private val pages by lazy {
        val both = UpdateThing(listOf(AgentProfile("claude", "claude"), AgentProfile("claude@work", "claude", "Claude Code · Work", "Work")), reading("2.1.40", "2.1.44"))
        val mac = card("MacBook Pro", moonship("0.46.0", "0.47.0"), both, agent("codex", "0.178.0", "0.179.0"), agent("pi", "0.58.1"), agent("opencode", "1.4.2"),
            setup = whole, itself = ByItself.of(false))
        linkedMapOf(
            "one" to page(mac),
            "several" to page(mac, card("studio", moonship("0.45.2", "0.47.0"), agent("claude", "2.1.40", "2.1.44"), agent("agy", "1.0.12"), can = UpdateAbility(versions = true)),
                card("mac-mini", net = { NetLine(Net.Offline, t(R.string.kit_offline, "mac-mini"), Modifier.padding(horizontal = Measure.margin, vertical = 4.dp),
                    action = t(R.string.connect)) }), card("pc", reads = true)),
            "going" to page(card("MacBook Pro", moonship("0.46.0", "0.47.0", entry(UpdateEntry.State.Runs, moonship = true)), both.copy(entry = entry(UpdateEntry.State.Waits, atWork = 2)),
                agent("codex", "0.178.0", "0.179.0", entry(UpdateEntry.State.Queued)), agent("pi", "0.58.1", "0.59.0", entry(UpdateEntry.State.Asks, "Replace the old version?", terminal = 12)),
                agent("opencode", "1.4.2", "1.5.0", entry(UpdateEntry.State.Quiet, minutes = 4, terminal = 13))),
                card("studio", moonship("0.46.0", "0.47.0", entry(UpdateEntry.State.Done, moonship = true, window = true)))),
            "ended" to page(card("MacBook Pro", moonship("0.46.0", "0.47.0", entry(UpdateEntry.State.Failed, moonship = true, terminal = 7)),
                agent("codex", "0.178.0", "0.179.0", entry(UpdateEntry.State.Failed, "The disk is full. Make room, then try again", terminal = 9)),
                agent("pi", "0.58.1", "0.59.0", entry(UpdateEntry.State.Cut, "the computer restarted")), agent("opencode", "1.5.0", entry = entry(UpdateEntry.State.Done, kept = 2)),
                agent("agy", "1.0.12", "1.0.13").let { it.copy(reading = it.reading.copy(runs = false, command = "sudo npm i -g it", said = "Its folder belongs to another user. Run the command yourself with sudo.")) },
                agent("claude", "2.1.40", "2.1.44").let { it.copy(reading = it.reading.copy(runs = false, method = "nix")) })),
            "itself" to page(card("MacBook Pro", moonship("0.47.1", entry = entry(UpdateEntry.State.Done, moonship = true, itself = true, at = now - 7_200)),
                agent("claude", "2.1.44", entry = entry(UpdateEntry.State.Done, itself = true, at = now - 90_000)), agent("codex", "0.178.0", "0.179.0"),
                agent("pi", "0.58.1", "0.59.0", entry(UpdateEntry.State.Waits, atWork = 1, itself = true)), setup = whole, itself = ByItself.of(true)),
                card("studio", moonship("0.47.0", "0.47.1"), agent("codex", "0.178.0", "0.179.0", entry(UpdateEntry.State.Failed, "It asked “Replace it?”. Update it yourself to answer", itself = true)),
                    setup = setup("claude" to AgentSetup.State.Set, "codex" to AgentSetup.State.Never), itself = ByItself(ByItself.How.Check, ByItself.How.Install))),
            "given" to page(card("MacBook Pro", moonship("0.47.1"), agent("codex", "0.179.0"), setup = setup("claude" to AgentSetup.State.Never, "codex" to AgentSetup.State.Gone), itself = ByItself.of(true)),
                card("studio", moonship("0.47.1"), agent("claude", "2.1.44"), setup = setup("claude" to AgentSetup.State.Changed, "codex" to AgentSetup.State.Asks, "pi" to AgentSetup.State.Cannot),
                    itself = ByItself(ByItself.How.Off, ByItself.How.Off)),
                card("pc", moonship("0.46.0", "0.47.1"), can = UpdateAbility(versions = true, agents = true), setup = setup("claude" to AgentSetup.State.Never, able = false))),
            "calm" to page(card("MacBook Pro", moonship("0.47.0"), agent("claude", "2.1.44"), agent("codex", "0.179.0"))),
            "none" to page(place = { PlaceState(PlaceState.Empty, "", tag = "updates-place", failed = "", empty = PlaceWords(t(R.string.updates_none), t(R.string.tasks_from), icon = G.Download)) }),
            "sentence" to Shown { UpdateSentence(t(R.string.net_older, "MacBook Pro"), Modifier.padding(start = Measure.margin, top = 24.dp)) {} },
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
        File(ui.activity.cacheDir, "test-updates-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        if (image !== all) image.recycle()
        all.recycle()
    }
}
