package com.bgnresearch.moonship.kit

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.Constraints
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Signal
import com.bgnresearch.moonship.bridge.AgentProgram
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the kit's pieces decide by the room they have: beside each other or under each other, whole or shorter. */
class KitFitTest {
    @Test fun twoAnswersStandBesideEachOtherWhileTheLongerFitsInHalfTheRow() {
        assertTrue(answersBeside(plain = 146, main = 100, gap = 8, room = 300))
        assertFalse(answersBeside(plain = 147, main = 100, gap = 8, room = 300))
        // The longer one decides, whichever it is: both are equally wide.
        assertFalse(answersBeside(plain = 60, main = 147, gap = 8, room = 300))
    }

    @Test fun theEndOfALineGoesUnderTheWordsBeforeItBreaksOneOfThem() {
        assertTrue(endBeside(longest = 90, lines = 2, alone = 1, room = 90))
        assertFalse(endBeside(longest = 91, lines = 1, alone = 1, room = 90))
        // Nor are the words pressed into more lines than they need by themselves, beyond two.
        assertFalse(endBeside(longest = 40, lines = 3, alone = 2, room = 90))
        assertTrue(endBeside(longest = 40, lines = 3, alone = 3, room = 90))
        // A row whose end is wanted in one place has room for one more.
        assertTrue(endBeside(longest = 40, lines = 3, alone = 2, room = 90, most = 3))
        assertFalse(endBeside(longest = 40, lines = 4, alone = 2, room = 90, most = 3))
    }

    @Test fun aStepKeepsItsRoomFirstAndTheTimeIsNeverCut() {
        fun fit(step: Int, room: Int, count: Int = 20, detail: Int = 150, short: Int = 60) = stepFit(step, count, detail, short, gap = 8, room = room, least = 96)
        // 100 + 8 + 20 + 8 + 150
        assertEquals(StepFit.Whole, fit(step = 100, room = 286))
        assertEquals(StepFit.Short, fit(step = 100, room = 285))
        // A long step is shortened beside the short time while something of it stays readable.
        assertEquals(StepFit.Short, fit(step = 400, room = 96 + 8 + 20 + 8 + 60))
        assertEquals(StepFit.Under, fit(step = 400, room = 96 + 8 + 20 + 8 + 59))
        // A step that is short itself needs no more than it has.
        assertEquals(StepFit.Short, fit(step = 50, room = 50 + 8 + 20 + 8 + 60))
    }

    @Test fun aStepAloneOrWithACountAloneHasTheWholeLine() {
        assertEquals(StepFit.Whole, stepFit(step = 300, count = 0, detail = 0, short = 0, gap = 8, room = 300, least = 96))
        assertEquals(StepFit.Whole, stepFit(step = 272, count = 20, detail = 0, short = 0, gap = 8, room = 300, least = 96))
        // Longer than the line: it is cut, and nothing goes under it.
        assertEquals(StepFit.Short, stepFit(step = 500, count = 20, detail = 0, short = 0, gap = 8, room = 300, least = 96))
    }

    @Test fun aFootKeepsItsPlaceUntilWhatIsOverItWouldBeAStrip() {
        assertEquals(280, roomOver(foot = 120, room = 400, least = 72))
        // The foot alone nearly fills the room: what is over it keeps a few lines, and both scroll together.
        assertEquals(72, roomOver(foot = 160, room = 200, least = 72))
        assertEquals(Constraints.Infinity, roomOver(foot = 160, room = Constraints.Infinity, least = 72))
    }

    @Test fun theOtherWaysStandOverTheFieldAndInALowWindowBesideItOrWait() {
        fun place(ways: Int, room: Int, low: Boolean) = waysPlace(ways, room, gap = 8, least = 240, low = low)
        assertEquals(Ways.Over, place(ways = 200, room = 328, low = false))
        // However wide the page is: over the keyboard of a phone held upright they have their row.
        assertEquals(Ways.Over, place(ways = 200, room = 620, low = false))
        assertEquals(Ways.Beside, place(ways = 372, room = 620, low = true))
        assertEquals(Ways.Waiting, place(ways = 373, room = 620, low = true))
    }

    @Test fun aFieldTakesWholeLinesAndAlwaysOne() {
        assertEquals(144f, wholeLines(room = 144f, line = 24f, around = 24f))
        assertEquals(120f, wholeLines(room = 143.9f, line = 24f, around = 24f))
        assertEquals(48f, wholeLines(room = 71f, line = 24f, around = 24f))
        assertEquals(48f, wholeLines(room = 20f, line = 24f, around = 24f))
    }

    @Test fun whatWasSentGoesFromTheFieldAndWhatWasTypedSinceStays() {
        assertEquals("", afterSent("Yes, they are skipped.", "Yes, they are skipped."))
        // It goes trimmed; the space round it goes with it.
        assertEquals("", afterSent("  Yes, they are skipped.\n", "Yes, they are skipped."))
        assertEquals("Or are they?", afterSent("Yes, they are skipped.\nOr are they?", "Yes, they are skipped."))
        // Written anew meanwhile: the words that went are no longer in it.
        assertEquals("No, they are drawn.", afterSent("No, they are drawn.", "Yes, they are skipped."))
        assertEquals(" kept as it is ", afterSent(" kept as it is ", "  "))
        assertEquals("", afterSent("", "Yes"))
    }

    @Test fun aFieldLosesOnlyWhatWasSentAndKeepsItsCaretInTheRest() {
        val field = TextFieldState("Yes.\nOr are they?", TextRange(8))
        field.sent("Yes.")
        assertEquals("Or are they?", field.text.toString())
        assertEquals(TextRange(3), field.selection)
        field.sent("Yes.")
        assertEquals("Or are they?", field.text.toString())
        field.sent("Or are they?")
        assertEquals("", field.text.toString())
    }

    @Test fun aWordIsWholeWhereItsLineEndsAtASpaceAHyphenOrASlash() {
        val words = "Değişiklikler ve src/pane.rs pull-request"
        assertFalse(breaksWord(words, listOf(words.indexOf("ve"), words.indexOf("pane"), words.indexOf("request"))))
        assertTrue(breaksWord(words, listOf(6)))
        assertFalse(breaksWord(words, emptyList()))
        assertFalse(breaksWord(words, listOf(words.length)))
    }

    @Test fun aNameHasAPlaceToBreakAfterEachHyphenAndNothingElseDoes() {
        val name = atHyphens("moonship-navigation_and list")
        assertEquals(listOf("moonship-", "navigation_", "and list"), name.split('\u200B'))
        assertFalse(breaksWord(name, listOf(name.indexOf("navigation"), name.indexOf("and"))))
        // An option of a command begins with its hyphens, and a minus belongs to its number.
        assertEquals(listOf("git push --force-", "with-", "lease -u +3 -1"), atHyphens("git push --force-with-lease -u +3 -1").split('\u200B'))
        assertEquals("Marked done", atHyphens("Marked done"))
    }

    @Test fun theOpenTabComesToTheMiddleOfWhatIsSeen() {
        // A chip of 100 from 300 on, in a strip that shows 0 to 200: its middle is 350, the strip's 100.
        assertEquals(250f, toMiddle(start = 300, size = 100, from = 0, to = 200))
        assertEquals(-60f, toMiddle(start = 0, size = 80, from = 0, to = 200))
        assertEquals(0f, toMiddle(start = 50, size = 100, from = 0, to = 200))
    }

    @Test fun aTabsNameIsWholeWhileAllOfThemHaveRoomAndTheLongestGivesWayFirst() {
        assertEquals(Constraints.Infinity, nameRoom(listOf(60, 240, 100), room = 400, least = 160))
        assertEquals(Constraints.Infinity, nameRoom(listOf(340), room = 340, least = 160))
        assertEquals(Constraints.Infinity, nameRoom(emptyList(), room = 340, least = 160))
        // The long one has what the short ones leave, and two that are long have it in equal parts.
        assertEquals(239, nameRoom(listOf(60, 240, 100), room = 399, least = 160))
        assertEquals(170, nameRoom(listOf(60, 240, 300), room = 400, least = 160))
    }

    @Test fun aTabsNameHoldsItsMeasureOnlyInALineThatScrolls() {
        assertEquals(160, nameRoom(listOf(60, 240, 300), room = 380, least = 160))
        assertEquals(160, nameRoom(listOf(60, 240, 300), room = 379, least = 160))
        // What stands round the names is wider than the line already.
        assertEquals(160, nameRoom(List(9) { 240 }, room = -20, least = 160))
    }

    @Test fun aTabSaysHowItGoesBeforeWhoseItIs() {
        val chat = TabChip(1, "Fix the list", Status.Working, AgentProgram.Claude)
        assertEquals(TabMark.State, tabMark(chat))
        assertEquals(TabMark.Agent, tabMark(chat.copy(status = Status.Idle)))
        assertEquals(TabMark.Shell, tabMark(chat.copy(shell = true)))
        assertEquals(TabMark.Icon, tabMark(chat.copy(icon = G.File)))
        assertEquals(TabMark.None, tabMark(TabChip(2, "Page")))
    }

    @Test fun everySignalOfTheListHasItsStatus() {
        assertEquals(mapOf(Signal.Asleep to Status.Asleep, Signal.None to Status.Idle, Signal.Waking to Status.Waking, Signal.Plan to Status.Limit,
            Signal.Done to Status.Done, Signal.Working to Status.Working, Signal.PlanNeedsYou to Status.Limit, Signal.Waiting to Status.Question,
            Signal.Failed to Status.Failed), Signal.entries.associateWith(Status::of))
    }

    @Test fun aSessionsFootIsLowerOnlyInAShortWindow() {
        assertEquals(56f, Measure.foot(short = false).value)
        assertEquals(48f, Measure.foot(short = true).value)
    }
}
