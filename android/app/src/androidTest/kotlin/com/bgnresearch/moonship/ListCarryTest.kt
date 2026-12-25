package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlinx.coroutines.CompletableDeferred
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** Rows of the list held and moved with the finger. No computer and no sign-in is needed: the test tells the list ([ToldList]). Where a row lands is what `MovingCasesTest` asks;
 * here it is what a person sees and feels of it, and what the computer is told. */
internal class ListCarryTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private lateinit var list: ToldList

    private fun show(width: Dp = 411.dp, height: Dp = 860.dp, make: ToldList.() -> Unit) {
        val settings = Preferences(ui.activity)
        ui.runOnUiThread { list = ToldList(ui.activity).apply(make).apply { tells() } }
        ui.setContent {
            MoonTheme(settings) {
                InWindow(width, height) { Home(list.fleet) }
                ListQuestions(list.fleet)
            }
        }
        ui.waitForIdle()
    }

    @Before fun moves() = motion(on = true)
    @After fun nothingIsLeft() {
        motion(on = false)
        main {
            ListFoot.note = null
            ListFoot.naming = null
        }
    }

    private fun px(value: Dp) = with(ui.density) { value.toPx() }
    private fun bounds(tag: String): Rect = ui.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot
    private fun exists(tag: String) = ui.onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.TestTag, tag)).fetchSemanticsNodes().isNotEmpty()
    private fun main(run: () -> Unit) = ui.runOnUiThread(run)

    /** The headings of what stands in the list, from the top down as they are seen. */
    private fun seen(): String = ui.onAllNodes(SemanticsMatcher("a heading") { node ->
        node.config.getOrNull(SemanticsProperties.TestTag)?.let { it.startsWith("workspace-") && it != "workspace-list" && it != "workspace-search" || it.startsWith("group-") && !it.startsWith("group-name") } == true
    }).fetchSemanticsNodes().filter { it.stands }.sortedBy { it.boundsInRoot.top }.joinToString(" ") { it.config[SemanticsProperties.TestTag].substringAfter('-') }

    private val finger by lazy { Finger(ui, "window") }
    private fun hold(tag: String) = finger.hold(bounds(tag))

    private fun four(): ToldList.() -> Unit = {
        project("orbit", 1, 2)
        project("atlas", 3)
        project("lumen", 4)
        project("kite", 5)
    }

    @Test fun aHeldRowHasItsMenuAndGoesAlongWithTheFinger() {
        show(make = four())
        assertEquals("orbit atlas lumen kite", seen())
        val row = bounds("workspace-lumen")
        hold("workspace-lumen")
        // It is in the hand where it stood, and has its menu.
        assertTrue(exists("row-pin") && !exists("row-up") && !exists("row-down"))
        assertEquals(row.center.y, bounds("in-hand").center.y, 1.5f)
        // From the first pixel on it is under the finger; the menu goes once the finger is on its way.
        finger.go(row.center.y - 4, steps = 1)
        assertTrue(exists("row-pin"))
        assertEquals(row.center.y - 4, bounds("in-hand").center.y, 1.5f)
        finger.go(bounds("workspace-atlas").top + 2)
        assertFalse(exists("row-pin"))
        assertEquals(finger.at.y, bounds("in-hand").center.y, 1.5f)
        // The others made room, and nobody was told anything yet.
        finger.pass(400)
        assertEquals("orbit lumen atlas kite", seen())
        assertEquals(emptyList<String>(), list.heard)
        finger.up()
        assertFalse(exists("in-hand"))
        assertEquals(listOf("order lumen after orbit"), list.heard)
        assertEquals("orbit lumen atlas kite", seen())
        assertTrue("its agent went along", bounds("agent-row-4").top in bounds("workspace-lumen").bottom - 1..bounds("workspace-atlas").top)
    }

    /** Who lifts the finger where it came down has the menu, as before. */
    @Test fun heldAndLetGoItHasItsMenu() {
        show(make = four())
        hold("workspace-lumen")
        finger.up()
        assertTrue(exists("row-pin"))
        assertFalse(exists("in-hand"))
        assertEquals(emptyList<String>(), list.heard)
    }

    /** At once it stands where it was let go of. Refused it goes back, and the line says why. */
    @Test fun itStandsThereAtOnceAndGoesBackWhereItWasNotDone() {
        show(make = four())
        main { list.answers = CompletableDeferred() }
        hold("workspace-kite")
        finger.go(bounds("workspace-orbit").top + 2)
        finger.up()
        assertEquals("kite orbit atlas lumen", seen())
        main {
            list.refuses = "The list could not be changed."
            list.answers.complete(Unit)
        }
        ui.waitForIdle()
        assertEquals("orbit atlas lumen kite", seen())
        assertEquals("The list could not be changed.", ListFoot.note?.words)
        assertEquals(listOf("order kite before orbit"), list.heard)
    }

    /** One that goes back does not take a long list along: that stands as it stood, though the row was the first in sight. */
    @Test fun aLongListStaysWhereItIsWhereARowGoesBack() {
        show { for (at in 0 until 15) project("p${10 + at}", at * 4 + 1, at * 4 + 2, at * 4 + 3, at * 4 + 4) }
        val stood = seen().split(' ').map { it to bounds("workspace-$it").top }
        for (late in listOf(false, true)) {
            main {
                list.refuses = "The list could not be changed."
                list.answers = CompletableDeferred<Unit>().apply { if (!late) complete(Unit) }
            }
            hold("workspace-p11")
            finger.go(bounds("workspace-p10").top + 2)
            finger.up()
            if (late) {
                assertEquals("p11", seen().substringBefore(' '))
                main { list.answers.complete(Unit) }
                ui.waitForIdle()
            }
            assertEquals(stood, seen().split(' ').map { it to bounds("workspace-$it").top })
        }
        assertEquals(List(2) { "order p11 before p10" }, list.heard)
    }

    /** What was let go of is on its way to its place for a moment, and nobody's: a finger that comes down meanwhile has the list, and nothing is told twice. */
    @Test fun theNextFingerDoesNotTakeWhatIsOnItsWay() {
        show(make = four())
        hold("workspace-kite")
        finger.go(bounds("workspace-orbit").top + 2)
        finger.pass(400)
        finger.up(waits = false)
        finger.pass(32)
        val on = bounds("in-hand").top
        val place = bounds("workspace-kite").top
        finger.down(bounds("workspace-lumen").center)
        finger.go(finger.at.y + px(90.dp), steps = 3)
        // Where it is by now is on its way to its place, and not under the new finger.
        assertTrue("from $on to $place", place > on && (!exists("in-hand") || bounds("in-hand").top in on - 1..place + 1))
        finger.up()
        assertFalse(exists("in-hand"))
        assertEquals("kite orbit atlas lumen", seen())
        assertEquals(listOf("order kite before orbit"), list.heard)
    }

    /** What the computer tells while something is held is not seen before the finger is up. */
    @Test fun theListStaysUnderTheFingerWhateverComes() {
        show(make = four())
        hold("workspace-orbit")
        finger.go(finger.at.y + px(20.dp))
        main {
            list.gone("lumen")
            list.project("nova", 6)
            list.tells()
        }
        finger.pass(100)
        assertEquals("orbit atlas lumen kite", seen())
        finger.go(bounds("workspace-kite").bottom + px(12.dp))
        finger.up()
        assertEquals("atlas kite orbit nova", seen())
    }

    @Test fun aProjectGoesIntoAGroupAndOutOfItByWhereItIsLetGo() {
        show {
            project("orbit", 1)
            project("atlas", 2, group = "Work")
            project("lumen", 3, group = "Work")
            project("kite", 4)
        }
        assertEquals("orbit Work atlas lumen kite", seen())
        hold("workspace-kite")
        finger.go(bounds("workspace-lumen").top + 2)
        finger.up()
        assertEquals("orbit Work atlas kite lumen", seen())
        hold("workspace-kite")
        finger.go(bounds("workspace-orbit").top + 2)
        finger.up()
        assertEquals("kite orbit Work atlas lumen", seen())
        // The group goes past a project with all that is in it, drawn as one.
        val row = bounds("group-Work").height
        hold("group-Work")
        finger.go(finger.at.y - px(40.dp))
        assertFalse(exists("workspace-atlas") || exists("workspace-lumen"))
        assertEquals(row * 1.02f, bounds("in-hand").height, 3f)
        finger.go(bounds("workspace-kite").top + 2)
        finger.up()
        assertEquals("Work atlas lumen kite orbit", seen())
        assertEquals(listOf("order kite after atlas", "order kite before orbit", "order Work before kite"), list.heard)
    }

    /** Two projects make a group where one is held on the other for half a second, and never by a mere pass. */
    @Test fun twoProjectsMakeAGroupWhereOneIsHeldOnTheOther() {
        show(make = four())
        hold("workspace-kite")
        val from = finger.at.y
        finger.go(bounds("workspace-atlas").center.y)
        // On its way over it, and on at once: it goes past.
        finger.pass(200)
        finger.go(from)
        finger.up()
        assertNull(ListFoot.naming)
        assertEquals("orbit atlas lumen kite", seen())
        fun together() {
            hold("workspace-kite")
            finger.follow { bounds("workspace-atlas").center.y }
            finger.pass(700)
            finger.up()
        }
        together()
        // The name is asked first; without one nothing changes.
        assertTrue(exists("group-name-field"))
        assertEquals("orbit atlas lumen kite", seen())
        main { ListFoot.naming = null }
        ui.waitForIdle()
        assertEquals(emptyList<String>(), list.heard)
        together()
        ui.onNodeWithTag("group-name-field").performTextInput("Work")
        ui.onNodeWithTag("group-name-save").performClick()
        ui.waitForIdle()
        assertEquals(listOf("groups new Work atlas kite"), list.heard)
        assertEquals("orbit Work atlas kite lumen", seen())
    }

    /** What can go nowhere gives way a little, less and less, and goes home. */
    @Test fun aRowWithNoOtherPlaceGivesWayALittle() {
        show(make = four())
        val row = bounds("agent-row-3")
        hold("agent-row-3")
        assertTrue(exists("in-hand"))
        finger.go(row.center.y + px(40.dp))
        val little = bounds("in-hand").center.y - row.center.y
        finger.go(row.center.y + px(300.dp))
        val more = bounds("in-hand").center.y - row.center.y
        assertTrue("$little, $more", little > px(8.dp) && more > little && more < px(48.dp))
        assertEquals("orbit atlas lumen kite", seen())
        finger.up()
        assertFalse(exists("in-hand"))
        assertEquals(row, bounds("agent-row-3"))
        assertEquals(emptyList<String>(), list.heard)
        assertNull(ListFoot.note)
    }

    /** An agent goes among those of its folder. Without a connection its tab cannot be moved: it goes back, and the line says that nobody answered. */
    @Test fun anAgentGoesAmongThoseOfItsFolder() {
        show { project("orbit", 1, 2, 3); project("atlas", 4) }
        fun agents() = (1..4).sortedBy { bounds("agent-row-$it").top }
        hold("agent-row-3")
        finger.go(bounds("agent-row-1").top + 2)
        finger.pass(400)
        // The room for it is before the two, and over the project under them it goes no further.
        assertEquals(listOf(3, 1, 2, 4), agents())
        finger.up()
        assertEquals(listOf(1, 2, 3, 4), agents())
        assertEquals(list.host.app.getString(R.string.list_unanswered, "Studio"), ListFoot.note?.words)
    }

    /** Under a search nothing is moved: what lies between is not seen. A held row has its menu alone. */
    @Test fun underASearchAHeldRowHasItsMenuAlone() {
        show(make = four())
        main { list.fleet.search = "at" }
        ui.waitForIdle()
        hold("workspace-atlas")
        assertTrue(exists("row-pin"))
        finger.go(finger.at.y + px(80.dp))
        assertFalse(exists("in-hand"))
        finger.up()
        assertEquals(emptyList<String>(), list.heard)
    }

    /** The system can take the finger away in the middle of it, as for the way back: then nothing was meant. */
    @Test fun aFingerThatIsTakenAwayMovesNothing() {
        show(make = four())
        hold("workspace-lumen")
        finger.go(bounds("workspace-orbit").top + 2)
        assertEquals("lumen", seen().substringBefore(' '))
        finger.lost()
        assertFalse(exists("in-hand"))
        assertEquals("orbit atlas lumen kite", seen())
        assertEquals(emptyList<String>(), list.heard)
    }

    /** In a long list it goes on by itself near its ends, faster the nearer; and a finger that does not rest scrolls it as before. */
    @Test fun nearItsEndsTheListGoesOnByItself() {
        show { for (at in 0 until 15) project("p${10 + at}", at * 4 + 1, at * 4 + 2, at * 4 + 3, at * 4 + 4) }
        fun list() = bounds("workspace-list")
        val whole = list()
        hold("workspace-p10")
        finger.go(whole.bottom - px(50.dp))
        fun far(time: Long): Float {
            // The last that stands whole in the list, and is not the room: of what an edge cuts off only the rest is told.
            val one = seen().split(' ').filter { it != "p10" }.map { "workspace-$it" }.last { bounds(it).bottom < list().bottom - 1 }
            val top = bounds(one).top
            finger.pass(time)
            return top - bounds(one).top
        }
        val slow = far(160)
        finger.go(whole.bottom - px(4.dp))
        val fast = far(160)
        assertTrue("slow $slow, fast $fast", slow > 0 && fast > slow * 2)
        // Still under the finger, at the end of the list.
        finger.pass(6_000)
        assertTrue(seen(), "p24" in seen())
        assertEquals(finger.at.y, bounds("in-hand").center.y, 1.5f)
        finger.up()
        assertEquals(1, this.list.heard.size)
        assertTrue(this.list.heard.single(), this.list.heard.single().startsWith("order p10 after p2"))
        assertTrue("it is in sight where it landed: ${seen()}", "p10" in seen())
        // And back up to the first.
        hold("workspace-p10")
        finger.go(list().top + px(2.dp))
        finger.pass(8_000)
        finger.up()
        assertEquals("p10 p11", seen().split(' ').take(2).joinToString(" "))
        ui.onNodeWithTag("workspace-list").performTouchInput { swipeUp(durationMillis = 100) }
        ui.waitForIdle()
        assertFalse("p10 " in seen())
        assertEquals(2, this.list.heard.size)
    }

    /** No picture shows the list between two orders: nothing goes up and down again while the finger rests. */
    @Test fun nothingTremblesUnderAFingerThatRests() {
        show { for (at in 0 until 15) project("p${10 + at}", at * 4 + 1, at * 4 + 2, at * 4 + 3, at * 4 + 4) }
        hold("workspace-p11")
        // Every place on the way down, in steps of a few pixels, each looked at for a while.
        repeat(24) {
            finger.go(finger.at.y + px(9.dp), steps = 3)
            finger.pass(450)
            val stands = seen()
            val tops = tops()
            repeat(4) {
                ui.mainClock.advanceTimeByFrame()
                assertEquals(stands, seen())
                tops().zip(tops).forEach { (now, before) -> assertTrue("$now, $before at ${finger.at}", abs(now - before) < 1.5f) }
            }
        }
        finger.up()
    }
    private fun tops() = seen().split(' ').map { bounds("workspace-$it").top }

    /** TalkBack has no finger to hold with: it has a step up and a step down among a row's actions, where there is one. */
    @Test fun talkBackMovesARowByItsActions() {
        show(make = four())
        fun action(tag: String, words: Int) = ui.onNodeWithTag(tag).fetchSemanticsNode().config[SemanticsActions.CustomActions].firstOrNull { it.label == list.host.app.getString(words) }
        assertNull(action("workspace-orbit", R.string.list_up))
        assertNull(action("workspace-kite", R.string.list_down))
        assertNull(action("agent-row-3", R.string.list_down))
        assertTrue(action("agent-row-1", R.string.list_down) != null)
        main { assertTrue(action("workspace-orbit", R.string.list_down)!!.action()) }
        ui.waitForIdle()
        assertEquals(listOf("order orbit after atlas"), list.heard)
        assertEquals("atlas orbit lumen kite", seen())
    }
}
