package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.isPopup
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import kotlin.math.abs
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** The one list of all computers, on computers that are told ([ToldList]): on a quiet day and a busy one, with many projects on three of them, with a computer that does not answer, with
 * work in no project, with a project on its way, with what is pinned and new work that starts, with what an agent began and what was closed, with what was put away, with long names, with
 * one computer alone, with none of them having anything; on a narrow phone, an ordinary one and beside the work of a wide window; and what the menus of its rows offer. It holds what is
 * true of all of it: what can be pressed is large enough for a finger, the names of the projects stand in one column, those of what is in them a step in and those under a branch or an
 * agent one more, what is at the end of a row stands in another, the arrow lies on no word, no name that has room is cut, and no branch is there that one cannot read. With `capture=yes`
 * it leaves a picture of each; `looks`, `sizes` and `pages` name the few that are wanted. */
@RunWith(Parameterized::class)
internal class ListGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "1.3", "2.0").map { Look(theme, language, it) } } }
                .filter { look -> asked("looks")?.let { "$look" in it } ?: (look.text != "1.3" || look.theme == "dark") }

        /** Of one kind these alone, where whoever runs this names them: `looks=light-tr-1.0,dark-en-1.0`. */
        private fun asked(kind: String) = InstrumentationRegistry.getArguments().getString(kind)?.split(',')

        private val NARROW = DpSize(320.dp, 700.dp)
        private val PHONE = DpSize(411.dp, 860.dp)
        /** The place of the list beside the work. */
        private val BESIDE = DpSize(300.dp, 720.dp)
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    private val wrong = mutableListOf<String>()
    private lateinit var list: ToldList
    private var shown by mutableStateOf<Pair<String, DpSize>?>(null)

    private fun put(how: ListMark.Put) = (System.currentTimeMillis() / 1000).let { now -> ListMark(how, now + 90_000, now - 600, ListMark.Why.Person) }

    /** What the computers have, by the name of the picture. */
    private val pages: Map<String, ToldList.() -> Unit> = linkedMapOf(
        "day" to {
            computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still under a finger", wrote = hours(1)), works = listOf(
                    ToldWork("w1", ToldTab(2, "Retry uploads that break off", wrote = hours(3)), branch = "retry-uploads", pull = ToldComputer.pull(41)),
                    ToldWork("w2", ToldTab(3, "Say why a build failed", wrote = hours(9)))), mark = "O", color = 2)
                project("notes", ToldTab(4, "Sort the drafts", wrote = days(2)), color = 4)
                project("lumen", ToldTab(5, "zsh", maker = null, looked = days(3)), color = 6)
            }
            computer("workbench") {
                project("hava-durumu", ToldTab(1, "Rüzgârı haritada göster", wrote = hours(5)), ToldTab(2, "Eksik istasyonları bul", wrote = hours(7)), color = 1)
                project("atlas", ToldTab(3, "Name the layers", wrote = days(4)), ToldTab(4, "Read the tiles once", wrote = days(5)), color = 3)
                project("kite", ToldTab(5, "Count the threads", wrote = days(12)), branch = "wind-tunnel", color = 5)
            }
        },
        "busy" to {
            computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still under a finger", "working", since = minutes(4), wrote = minutes(12)),
                    ToldTab(6, "Which rows move at all", "working", since = minutes(2), under = 1, maker = AgentProgram.Codex), works = listOf(
                        ToldWork("w1", ToldTab(2, "Retry uploads that break off", "blocked", "Should a file of more than 2 GB be tried again from its start?", since = minutes(6), wrote = minutes(40)),
                            pull = ToldComputer.pull(41, checks = "running")),
                        ToldWork("w2", ToldTab(3, "Say why a build failed", "done", "The log of the last build is read from its end now, and the first error stands over it.", since = hours(1), wrote = hours(2))),
                        ToldWork("w3", ToldTab(4, "Move the settings", "error", "The disk is full.", since = hours(3), wrote = hours(4), maker = AgentProgram.Codex)),
                        ToldWork("w4", ToldTab(5, "Take the old icons out", wrote = days(2))), ToldWork("w5", ToldTab(7, "Draw the tiles once", wrote = days(3))),
                        ToldWork("w6", ToldTab(8, "Name the threads", wrote = days(9)))), mark = "O", color = 2, pull = ToldComputer.pull(13, "merged"))
                project("notes", ToldTab(9, "Sort the drafts", wrote = days(2)), color = 4)
            }
            computer("workbench") {
                project("hava-durumu", ToldTab(1, "Rüzgârı haritada göster", "working", since = minutes(1), wrote = hours(5)), color = 1)
                project("atlas", ToldTab(3, "Name the layers", wrote = days(4)), ToldTab(4, "Read the tiles once", wrote = days(5)), color = 3)
            }
        },
        "many" to {
            computer("Studio") {
                profiles = listOf(AgentProfile("claude", "claude"), AgentProfile("claude@work", "claude", "Claude Code · Work", colour = "teal"), AgentProfile("codex", "codex"))
                project("orbit", ToldTab(11, "Keep the list still", "done", "Nothing moves under a finger any more.", since = minutes(5), wrote = minutes(20)),
                    ToldTab(12, "Say why a build failed", wrote = hours(2), maker = AgentProgram.Codex), ToldTab(18, "Count the open files", wrote = hours(6), profile = "claude@work"), mark = "O", color = 2)
                project("coastal-tide-tables", works = listOf(
                    ToldWork("w1", ToldTab(13, "Retry the last upload", "working", since = minutes(3), wrote = minutes(48)), branch = "retry-uploads"),
                    ToldWork("w2", ToldTab(14, "Read the tiles once", wrote = hours(3)), ToldTab(15, "Draw the coast again", "working", since = minutes(8), wrote = hours(4), maker = AgentProgram.Codex),
                        branch = "northern-coastline")), color = 4)
                project("hava-durumu-haritası", ToldTab(16, "Rüzgârı haritada göster", "blocked", "Hangi istasyonlar?", since = minutes(9), wrote = hours(5), maker = AgentProgram.Antigravity), color = 1,
                    branch = "next")
                project("lumen", ToldTab(17, "zsh", maker = null, wrote = hours(9)), color = 6)
                for ((n, name) in listOf("notes", "museum-audio-guides", "old-letters-archive", "kite", "receipts-by-the-year", "paper-cut-generator", "atlas", "seed-catalogue-2026").withIndex())
                    project(name, ToldTab(20 + 2 * n, "Look after $name", wrote = days(n + 1)), ToldTab(21 + 2 * n, "Read it again", wrote = days(n + 2)), color = n % 7)
            }
            computer("workbench") {
                // Its shell was given a command since: no row there says so, and the heading does.
                project("station-log-reader", ToldTab(1, "Name the stations", wrote = hours(30)), ToldTab(5, "zsh", maker = null, wrote = minutes(90)), color = 3)
                project("orbit", ToldTab(2, "Measure the slow frames", wrote = days(3)), ToldTab(3, "Count the threads", wrote = days(4)), mark = "O", color = 2)
                project("photo-names", ToldTab(4, "Name them by their day", wrote = days(6)), color = 5, branch = "sort-by-the-day-they-were-taken")
            }
            computer("render-node") {
                project("atlas", ToldTab(1, "Render the coast", wrote = hours(40)), color = 3)
                project("glass-plate-scanner", ToldTab(2, "Scan the last box", wrote = days(5)), color = 0)
                project("tide", ToldTab(3, "Which of the two is right", wrote = days(9)), color = 4)
            }
        },
        "lost" to {
            computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still under a finger", wrote = hours(2)), mark = "O", color = 2)
                project("notes", ToldTab(4, "Sort the drafts", wrote = days(2)), color = 4)
            }
            computer("workbench") {
                project("hava-durumu", ToldTab(1, "Rüzgârı haritada göster", "working", since = minutes(3), wrote = hours(1)), ToldTab(2, "Eksik istasyonları bul", wrote = hours(7)), color = 1)
                project("atlas", ToldTab(3, "Name the layers", wrote = days(1)), color = 3)
            }.answers(false)
        },
        "alone" to {
            computer("Studio") {
                temp("/home/ada", ToldTab(1, "What takes the room on this disk", wrote = hours(1)), ToldTab(2, "zsh", maker = null, looked = hours(3)))
                temp("/home/ada/Downloads/receipts", ToldTab(3, "Add up the receipts of 2026", "blocked", "Is a deposit a receipt?", since = minutes(3), wrote = hours(4)))
                temp("/home/ada/away", missing = true, wrote = days(3))
                temp("/tmp/try", ToldTab(5, "htop", maker = null, looked = hours(8)))
                project("orbit", ToldTab(6, "Keep the list still under a finger", wrote = days(1)), mark = "O", color = 2)
            }
            computer("workbench") { temp("/home/ada", ToldTab(1, "zsh", maker = null, looked = days(2))) }
        },
        "coming" to {
            computer("Studio") {
                comes("gum")
                comes("lumen", chat = ToldTab(3, "Say in three lines what this is", wrote = minutes(1)))
                comes("kite", Coming.State.Failed, why = "github.com did not answer.", since = 120)
                comes("tide", Coming.State.Failed, stopped = true, since = 180)
                comes("atlas", Coming.State.Stopping)
                project("orbit", ToldTab(1, "Keep the list still under a finger", wrote = hours(2)), mark = "O", color = 2)
                wire()
            }
        },
        "pinned" to {
            // Pinned are a project of each computer, though all of the others were written in later, and in one that is not a conversation, work on a branch and a branch with several.
            val studio = computer("Studio") {
                profiles = listOf(AgentProfile("claude", "claude"), AgentProfile("claude@work", "claude", "Claude Code · Work", colour = "teal"), AgentProfile("codex", "codex"))
                project("orbit", ToldTab(1, "Keep the list still", wrote = hours(30), pinned = true), ToldTab(2, "Count the threads", wrote = hours(1), maker = AgentProgram.Codex), works = listOf(
                    ToldWork("w1", ToldTab(3, "Retry the last upload", wrote = hours(40), pinned = true), branch = "retry-uploads"),
                    ToldWork("w2", ToldTab(4, "Read the tiles once", wrote = hours(28)), ToldTab(5, "Draw the coast again", wrote = hours(29), pinned = true), branch = "northern-coastline")),
                    mark = "O", color = 2)
                project("notes", ToldTab(6, "Sort the drafts", wrote = days(6)), color = 4, pinned = true)
                project("lumen", ToldTab(7, "Name the layers", wrote = days(2)), color = 6)
            }
            starts(studio, "Make the frames steady", "claude@work")
            starts(studio, "Say why a build failed", "codex", "This branch exists already.")
            computer("workbench") {
                project("hava-durumu", ToldTab(1, "Rüzgârı haritada göster", wrote = days(3)), ToldTab(2, "Eksik istasyonları bul", wrote = days(4)), color = 1, branch = "next", pinned = true)
                project("museum-audio-guides", ToldTab(3, "Cut the pauses", wrote = days(5)), color = 5, branch = "sort-by-the-day-they-were-taken")
            }
            computer("render-node") { project("tide", ToldTab(1, "Which of the two is right", wrote = days(8)), color = 3, pinned = true) }.answers(false)
        },
        "begun" to {
            // In two of them an agent began a tab minutes ago where nobody wrote for days: they stand by that all the same, the one shut and the other open for as long as it works there. Of
            // what was begun in a project's own folder there is what is open, and a branch is there also with nothing open.
            computer("Studio") {
                project("lumen", ToldTab(1, "Name the layers", wrote = hours(2)), works = listOf(ToldWork("Look at the report", apart = false),
                    ToldWork("w2", ToldTab(2, "Say why a build failed", wrote = hours(4)), ToldTab(3, "zsh", maker = null), apart = false),
                    ToldWork("Retry uploads", branch = "retry-uploads")), color = 6)
                project("orbit", ToldTab(4, "Keep the list still under a finger", wrote = days(3)), ToldTab(5, "Read what came in overnight", wrote = minutes(9), begun = true), mark = "O", color = 2)
                project("notes", ToldTab(6, "Sort the drafts", wrote = hours(20)), ToldTab(7, "Read them again", wrote = hours(22)), color = 4)
            }
            computer("workbench") {
                project("hava-durumu", ToldTab(1, "Rüzgârı haritada göster", wrote = days(4)), ToldTab(2, "Count the stations", "working", since = minutes(3), wrote = minutes(3), begun = true,
                    maker = AgentProgram.Codex), color = 1)
                project("atlas", ToldTab(3, "Read the tiles once", wrote = days(6)), color = 3)
            }
        },
        "done" to {
            // Beside the work the first of them is what is open there.
            computer("Studio") {
                project("orbit", ToldTab(1, "Say why a build failed", wrote = hours(9), put = put(ListMark.Put.Done)), ToldTab(2, "Keep the list still under a finger", wrote = hours(1)),
                    works = listOf(ToldWork("w1", ToldTab(3, "Retry uploads that break off", wrote = hours(3)), branch = "retry-uploads"),
                        ToldWork("w2", ToldTab(4, "Name the threads", "error", "The disk is full.", wrote = hours(10)), put = put(ListMark.Put.Snoozed))), mark = "O", color = 2)
                project("notes", ToldTab(5, "Sort the drafts", wrote = days(2)), color = 4)
            }
        },
        "long" to {
            val long = "a-library-that-reads-every-station-of-the-northern-sea"
            computer("Ada’s MacBook Pro in the Office") {
                project(long, ToldTab(1, "Read the stations of the northern sea again once an hour, and once a day those that did not answer", "working", since = minutes(14), wrote = hours(1)),
                    ToldTab(2, "Read the stations of the northern sea again once an hour, and say which", "done", "Fourteen of them did not answer for a week. They are in the list with the day of their last word.",
                        since = hours(2), wrote = hours(3), maker = AgentProgram.Antigravity), pull = ToldComputer.pull(12_345, checks = "failing"), branch = "ada/stations-that-do-not-answer", color = 0)
                project("tide", ToldTab(4, "Ελληνικά, עברית, العربية ve 日本語 aynı satırda", wrote = days(2)), branch = "release/2026-12", color = 4)
            }
            computer("orbit-render-node-eu-west-1") {
                project(long, ToldTab(1, "Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft", wrote = hours(4)), color = 1)
                project("tide", ToldTab(2, "Which of the two is right", wrote = days(3)), ToldTab(3, "A second one", wrote = days(3)), color = 3)
                project("海の天気", ToldTab(5, "潮の高さを一時間ごとに読む", wrote = days(4)), color = 6)
                project("every-station-of-the-northern-sea-by-the-year", ToldTab(6, "Read the stations of the northern sea again, those that did not answer first", wrote = days(6), pinned = true), color = 5,
                    pinned = true)
            }
        },
        "one" to {
            computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still under a finger", wrote = hours(1)), ToldTab(2, "Say why a build failed", wrote = hours(9)), mark = "O", color = 2)
                project("notes", ToldTab(4, "Sort the drafts", wrote = days(2)), color = 4)
                project("atlas", color = 3, wrote = days(40))
            }
        },
        "away" to {
            computer("Studio") {
                project("orbit", ToldTab(1, "Keep the list still under a finger", wrote = hours(1)), works = listOf(
                    ToldWork("w1", ToldTab(2, "Retry uploads that break off", wrote = hours(3)), put = put(ListMark.Put.Done)),
                    ToldWork("w2", ToldTab(3, "Say why a build failed", "done", "It says it now.", wrote = hours(9)), put = put(ListMark.Put.Snoozed))), mark = "O", color = 2)
                project("notes", ToldTab(4, "Sort the drafts", wrote = days(2)), color = 4, archived = true)
            }
        },
        "shells" to {
            computer("old-nas", shells = true) {
                temp("/", ToldTab(1, "zsh", maker = null), ToldTab(2, "Backups", maker = null))
            }
        },
        "empty" to {
            computer("Studio")
            computer("workbench")
        },
        "empty-one" to { computer("Studio") },
    )

    @After fun over() = ui.runOnUiThread { list.over() }

    /** The list as it is in this look, with nothing in it before [show]. */
    private fun begin() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        ui.runOnUiThread {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
            list = ToldList(ui.activity)
        }
        ui.setContent {
            MoonTheme(settings) {
                Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                    shown?.let { now -> key(now) {
                        InWindow(now.second.width, now.second.height, look.text.toFloat()) {
                            Box(Modifier.fillMaxSize().background(Plane.ground)) { Home(list.fleet, beside = now.second == BESIDE) }
                        }
                    } }
                }
            }
        }
    }

    private fun show(name: String, size: DpSize) {
        ui.runOnUiThread {
            shown = null
            list.over()
            pages.getValue(name)(list)
            // Beside the work what is open there is lit.
            if (size == BESIDE) list.fleet.saved.first().let { host -> host.sessions.keys.minOrNull()?.let { list.fleet.show(host, it) } }
            shown = name to size
        }
        ui.waitForIdle()
        ui.mainClock.advanceTimeBy(3_000)
        ui.waitForIdle()
    }

    private fun wanted(name: String, size: DpSize) = asked("sizes")?.let { "${size.width.value.toInt()}" in it } != false && asked("pages")?.let { name in it } != false

    /** What the rows of a project offer: itself, a conversation and a piece of work in its own folder, a branch with several and one of those. */
    @Test fun theMenusInThisLook() {
        if (!wanted("menus", PHONE)) return
        begin()
        for ((page, row, name) in listOf(Triple("many", "workspace-w-coastal-tide-tables-w2", "branch"), Triple("many", "agent-row-14", "on-branch"), Triple("many", "agent-row-12", "own"),
            Triple("begun", "workspace-w-lumen-w2", "work"), Triple("pinned", "project-orbit", "project"), Triple("pinned", "agent-row-1", "pinned"))) {
            show(page, PHONE)
            ui.onNodeWithTag(row).performTouchInput { longClick() }
            ui.waitUntil(5_000) { ui.onAllNodes(hasClickAction() and hasAnyAncestor(isPopup())).fetchSemanticsNodes().isNotEmpty() }
            ui.mainClock.advanceTimeBy(1_000)
            ui.waitForIdle()
            val dp = ui.density.density
            for (one in ui.onAllNodes(hasClickAction() and hasAnyAncestor(isPopup())).fetchSemanticsNodes()) if (one.size.height < 47.5f * dp || one.size.width < 43.5f * dp)
                wrong += "$look menu of $name: ${one.tag} is too small for a finger, ${one.size.width / dp} by ${one.size.height / dp}"
            shot("$look-411-menu-$name")
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    @Test fun everyStateInThisLook() {
        begin()
        for (size in listOf(NARROW, PHONE, BESIDE)) for (name in pages.keys) {
            if (!wanted(name, size)) continue
            show(name, size)
            // How far each of them is its computer is asked for.
            if (name == "coming") ui.waitUntil(5_000) { ui.onAllNodesWithText("43", substring = true, useUnmergedTree = true).fetchSemanticsNodes().size == 2 }
            if (name == "away") for (line in listOf("away-snoozed", "away-done", "away-archived")) {
                ui.onNodeWithTag(line).fetchSemanticsNode().config[SemanticsActions.OnClick].action!!.let { press -> ui.runOnUiThread { press() } }
                ui.waitForIdle()
                ui.mainClock.advanceTimeBy(1_000)
            }
            hold("$look ${size.width.value.toInt()} $name", name, size)
            shot("$look-${size.width.value.toInt()}-$name")
            if (name == "many") {
                ui.onNodeWithTag("workspace-list").performScrollToIndex(ui.onNodeWithTag("workspace-list").fetchSemanticsNode().config[SemanticsProperties.CollectionInfo].rowCount - 1)
                ui.waitForIdle()
                hold("$look ${size.width.value.toInt()} $name at its end", name, size)
                shot("$look-${size.width.value.toInt()}-$name-end")
            }
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    private class Named(val tag: String, val place: Rect)
    private val SemanticsNode.place get() = Rect(positionInRoot, Size(size.width.toFloat(), size.height.toFloat()))
    private val SemanticsNode.tag get() = config.getOrNull(SemanticsProperties.TestTag)

    private fun hold(at: String, name: String, size: DpSize) {
        val window = ui.onNodeWithTag("window").fetchSemanticsNode().place
        val dp = window.width / size.width.value
        val all = ui.onAllNodes(hasClickAction()).fetchSemanticsNodes().mapNotNull { node -> node.tag?.let { Named(it, node.place) } }
        for (one in all) {
            // Nothing can be pressed by itself in the field that is searched in.
            if (one.tag != "workspace-search" && (one.place.height < 47.5f * dp || one.place.width < 43.5f * dp)) wrong += "$at: ${one.tag} is too small for a finger, ${one.place.size / dp}"
            if (one.place.left < window.left - 1 || one.place.right > window.right + 1) wrong += "$at: ${one.tag} is not inside, ${one.place}"
        }
        val rows = all.filter { one -> ROWS.any(one.tag::startsWith) }
        val under = ui.runOnUiThread<Set<String>> { list.fleet.saved.flatMap { host -> host.projects.listing.workspaces.filter { it.apart && it.terminals.size > 1 } }
            .flatMapTo(HashSet()) { work -> work.terminals.map { "agent-row-$it" } } }
        val start = window.left + ListSize.words.value * dp
        // The names need the room in a narrow list and in large words.
        val step = (if (size == PHONE && look.text == "1.0") ListSize.step else ListSize.least).value * dp
        val end = window.right - (ListSize.outside + ListSize.inside).value * dp
        for (row in rows) {
            // The letters of a tile are no word of the row.
            val texts = texts(row.tag).filter { it.second.right > start }
            val first = texts.minByOrNull { it.second.left + it.second.top / 1_000 } ?: continue
            // The projects' names stand in one column, what is in them in the next, and what is under a branch or an agent there in the one after that.
            val steps = when {
                EDGE.any(row.tag::startsWith) -> 0
                row.tag.startsWith("helper-") || row.tag in under -> 2
                else -> 1
            }
            if (abs(first.second.left - start - steps * step) > 1.5f) wrong += "$at: “${first.first}” begins at ${(first.second.left - window.left) / dp}"
            // Nothing of a row goes over its end, and its words lie on no other.
            for ((words, place) in texts) if (place.right > end + 1.5f) wrong += "$at: “$words” ends at ${(place.right - window.left) / dp}"
            for ((n, one) in texts.withIndex()) for (two in texts.drop(n + 1)) if (one.second.deflate(1f).overlaps(two.second.deflate(1f))) wrong += "$at: “${one.first}” lies on “${two.first}”"
        }
        // A branch beside a project is there where one can read it: all of it, or enough of it.
        for (branch in ui.runOnUiThread<Set<String>> { list.fleet.saved.flatMap { it.projects.listing.workspaces }.mapTo(HashSet()) { it.on } }) for (row in rows) if (row.tag.startsWith("project-"))
            for ((_, place) in texts(row.tag).filter { it.first == branch }) if (branch in ui.cutIn(row.tag) && place.width < (ListSize.branch.value * look.text.toFloat() - 1) * dp)
                wrong += "$at: of “$branch” there is ${place.width / dp}"
        // The arrow lies over the tile alone, and a sign that leads somewhere over no word.
        for (one in all.filter { it.tag.startsWith("fold-") || it.tag.startsWith("sign-") }) {
            val row = one.tag.substringAfter('-')
            for ((words, place) in texts("project-$row").filter { it.second.right > start }) if (one.place.deflate(1f).overlaps(place)) wrong += "$at: ${one.tag} lies on “$words”"
        }
        if (name != "long" && size == PHONE && look.text == "1.0") for (words in ui.cutIn("workspace-list")) if (words !in SHORTENED) wrong += "$at: “$words” is cut"
        // One word that is longer than any line there has to go on in the next.
        for (words in ui.brokenIn("workspace-list")) if (words.any { it == ' ' || it == '-' }) wrong += "$at: “$words” ends a line in a word"
    }

    /** The words in the row [tag], and where what is seen of each stands. */
    private fun texts(tag: String): List<Pair<String, Rect>> =
        ui.onAllNodes(hasAnyAncestor(hasTestTag(tag)) and SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult), useUnmergedTree = true).fetchSemanticsNodes()
            .filter { it.layoutInfo.isPlaced }.mapNotNull { node ->
                val laid = mutableListOf<TextLayoutResult>()
                val _ = node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid)
                val text = laid.singleOrNull() ?: return@mapNotNull null
                val from = (0 until text.lineCount).minOf(text::getLineLeft)
                val to = (0 until text.lineCount).maxOf(text::getLineRight)
                text.layoutInput.text.text to Rect(node.positionInRoot.x + from, node.positionInRoot.y, node.positionInRoot.x + minOf(to, node.size.width.toFloat()), node.positionInRoot.y + node.size.height)
            }

    private val ROWS = listOf("project-", "coming-", "workspace-w", "agent-row-", "helper-", "folder-", "start-row", "shell-row-", "older-", "away-")
    /** Those of them that are in no project: the shells of a computer without Moonship that stands alone too. */
    private val EDGE = listOf("project-", "coming-", "away-archived", "shell-row-")
    /** What an agent said has one line, whatever its length, and a branch the room that the names leave it. */
    private val SHORTENED = listOf("Should a file of more than 2 GB be tried again from its start?", "The log of the last build is read from its end now, and the first error stands over it.", "sort-by-the-day-they-were-taken")

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val all = ui.picture()
        val at = ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow
        val image = Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        File(ui.activity.cacheDir, "test-list-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        if (image !== all) image.recycle()
        all.recycle()
    }
}
