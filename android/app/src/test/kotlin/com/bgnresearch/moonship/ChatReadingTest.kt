package com.bgnresearch.moonship

import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.junit.Assert.assertEquals
import org.junit.Test
import kotlin.math.roundToInt

/** How large the words of a chat are, and how its code stands. */
class ChatReadingTest {
    @Test fun twoFingersGoInStepsAndHoldAtTheOwnSize() {
        assertEquals(listOf(100, 100, 110, 200, 200, 80, 90), listOf(1f, 1.06f, 1.09f, 2f, 5f, .3f, .92f).map { ChatReading.pinched(100, it) })
        // On the way back it holds there again.
        assertEquals(listOf(150, 120, 100, 100, 90), listOf(1f, .8f, .7f, .64f, .6f).map { ChatReading.pinched(150, it) })
    }

    @Test fun whatWasSetIsKeptAndWhatDoesNotReadIsAsUsual() {
        val set = ChatReading(135, ChatReading.Code.Larger, ChatReading.Lines.Tight, serif = true, wraps = false)
        assertEquals(set, ChatReading.of(set.json()))
        assertEquals(listOf(ChatReading(), ChatReading(), ChatReading()), listOf(null, "{", "{}").map(ChatReading::of))
        assertEquals(ChatReading(200), ChatReading.of("""{"size":900,"code":"Huge","lines":""}"""))
    }

    /** Words grow with it, whatever the phone makes of large words by itself; room that is not of words does not. */
    @Test fun onlyWordsGrow() {
        val phone = Density(2f, 1.5f)
        val here = phone.reads(ChatReading(120))
        assertEquals(phone, phone.reads(ChatReading()))
        assertEquals(listOf((with(phone) { 16.sp.toPx() } * 12).roundToInt(), 200, 18), with(here) { listOf(16.sp.toPx(), 10.dp.toPx(), fontScale) }.map { (it * 10).roundToInt() })
        assertEquals(10f, with(here) { 10.dp.toSp().toDp() }.value, .001f)
        assertEquals(here, phone.reads(ChatReading(120)))
    }

    /** The head of a long block stays at the upper edge until the block ends under it. */
    @Test fun theHeadOfCodeStaysWhileItsLinesGoBy() {
        assertEquals(listOf(0f, 0f, 300f, 920f, 920f), listOf(-50f, 0f, 300f, 930f, 2000f).map { HeadStays.shift(it, 1000f, 40f) })
        // One that is no higher than its head goes with it.
        assertEquals(0f, HeadStays.shift(30f, 60f, 40f))
    }
}
