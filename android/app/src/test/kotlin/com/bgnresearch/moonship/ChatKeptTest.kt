package com.bgnresearch.moonship

import androidx.compose.runtime.snapshots.Snapshot
import com.bgnresearch.moonship.bridge.ChatHeld
import com.bgnresearch.moonship.bridge.ChatLine
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** When a chat shows what the phone kept of it, what it says of that, and when it writes it anew. */
class ChatKeptTest {
    private class Shelf : ChatKept.Store {
        var there: ChatCopies.Copy? = null
        val written = ArrayList<Pair<Int, Long>>()
        val same = ArrayList<Long>()
        override suspend fun read(): ChatCopies.Copy? { delay(10); return there }
        /** There is no room for it. */
        var full = false
        override suspend fun write(held: ChatHeld, at: Long): Boolean {
            written += held.items.size to at
            if (!full) there = ChatCopies.Copy(ChatHeld.of(held.lines(500, 1 shl 20)!!), at)
            return !full
        }
        override suspend fun same(at: Long) { same += at; there = there?.let { ChatCopies.Copy(it.held, at) } }
    }

    /** The app from when it is started until it is ended, with a chat and what is kept of it on its [shelf]. */
    private inner class Phone(scope: CoroutineScope, shelf: Shelf?) {
        val line = ChatLine(1, "test", "phone")
        val kept: ChatKept = ChatKept(line, scope, shelf, { clock }, { System.nanoTime() / 1_000_000 }, patience = 60, rest = 50, longest = 300)
        val drawn = ArrayList<List<String>>()
        var ready = 0

        init {
            line.onChange = { kept.told(it.gone); drawn += line.items.map { it.id } }
            line.onEnd = { kept.parted() }
            kept.read { ready++ }
        }

        fun state() = listOf(kept.shows, kept.pale, kept.late, kept.asOf)
    }

    private var clock = 1_000_000_000L

    private fun played(block: suspend CoroutineScope.(ChatProgram) -> Unit) = runBlocking<Unit> {
        val job = Job(coroutineContext[Job])
        val scope = CoroutineScope(coroutineContext + job)
        scope.block(ChatProgram(scope))
        job.cancelChildren()
        job.complete()
    }

    private fun words(id: String, at: Int) = JSONObject().put("id", id).put("kind", "text").put("at", at).put("text", "Words of $id")

    private fun ChatProgram.opens(phone: Phone) { phone.kept.connects(); connect(phone.line) }

    @Test fun whatWasSaidStandsThereAndWhatIsNewComesToIt() = played { program ->
        val shelf = Shelf()
        val first = Phone(this, shelf)
        assertTrue("the line waits for it", first.kept.reads)
        delay(30)
        assertEquals("nothing is kept of it", listOf(1, false, false), listOf(first.ready, first.kept.reads, first.kept.shows))
        program.set(words("a", 1))
        program.opens(first)
        delay(100)
        assertEquals(listOf(1 to clock), shelf.written)

        clock += 600_000
        program.set(words("b", 2))
        val next = Phone(this, shelf)
        delay(30)
        assertEquals(listOf(listOf("a")), next.drawn)
        assertEquals("as of when it was known", listOf(true, false, false, 1_000_000_000L), next.state())
        delay(60)
        assertEquals("and paler after a moment, its computer away", listOf(true, true, false, 1_000_000_000L), next.state())
        program.opens(next)
        assertEquals(listOf("a", "b"), next.drawn.last())
        assertEquals(listOf(false, false, false, null), next.state())
        assertNotNull("what changed since was asked for", next.line.hello)
    }

    /** Its computer is there, and does not say yet what is new. */
    @Test fun whatTakesLongIsSaidToBeOnItsWay() = played { program ->
        val shelf = Shelf()
        val before = Phone(this, shelf)
        program.set(words("a", 1))
        program.opens(before)
        delay(100)
        clock += 5_000
        val phone = Phone(this, shelf)
        delay(30)
        phone.kept.connects()
        phone.line.connect { _, _, _ -> object : com.bgnresearch.moonship.bridge.ChatPipe { override fun write(bytes: ByteArray) = true; override fun close() = Unit } }
        assertFalse("most of it is here at once", phone.kept.late)
        delay(90)
        assertEquals(listOf(true, true, true, 1_000_000_000L), phone.state())
        program.opens(phone)
        assertEquals(listOf(false, false, false, null), phone.state())
    }

    /** Its computer is tried again and again, and does not answer: that it is a copy is seen as soon as where it is not tried. */
    @Test fun aConnectionThatIsTriedAgainAndAgainPutsNothingOff() = played { program ->
        val shelf = Shelf()
        val before = Phone(this, shelf)
        program.set(words("a", 1))
        program.opens(before)
        delay(100)
        clock += 90_000
        val phone = Phone(this, shelf)
        for (n in 1..10) { delay(15); phone.kept.parted() }
        assertEquals(listOf(true, true, false, 1_000_000_000L), phone.state())
        // One that is told and loses its connection says so as soon, too.
        program.opens(phone)
        clock += 5_000
        program.lose()
        for (n in 1..6) { delay(15); phone.kept.parted() }
        assertEquals(listOf(false, false, false, clock), phone.state())
    }

    /** What stands there after the connection was lost is as of then, and no copy. */
    @Test fun whatWasKnownUntilTheConnectionEndedSaysSo() = played { program ->
        val phone = Phone(this, null)
        assertEquals("nothing is kept: nothing is waited for", listOf(1, false), listOf(phone.ready, phone.kept.reads))
        program.set(words("a", 1))
        program.opens(phone)
        assertEquals(null, phone.kept.asOf)
        clock += 90_000
        program.lose()
        assertNull("one that comes back at once says nothing", phone.kept.asOf)
        delay(90)
        assertEquals(listOf(false, false, false, clock), phone.state())
        program.opens(phone)
        assertNull(phone.kept.asOf)
        // The app was away, and found the connection dead as it came back: nothing was heard since it left.
        clock += 1_000
        phone.kept.leaves()
        val left = clock
        clock += 3_600_000
        program.lose()
        delay(90)
        assertEquals(left, phone.kept.asOf)
    }

    @Test fun itIsWrittenOnceNothingCameForAMomentAndNowAndThenMeanwhile() = played { program ->
        val shelf = Shelf()
        val phone = Phone(this, shelf)
        delay(20)
        program.opens(phone)
        for (n in 1..5) { program.set(words("w$n", n)); delay(15) }
        assertEquals("more may come", emptyList<Any>(), shelf.written)
        delay(90)
        assertEquals(listOf(5), shelf.written.map { it.first })
        // It goes on without a rest.
        for (n in 6..30) { program.set(words("w$n", n)); delay(20) }
        assertEquals("written meanwhile: " + shelf.written, true, shelf.written.size in 2..3)
        delay(90)
        assertEquals(30, shelf.written.last().first)
        // Nothing is new: only that it was so still.
        val count = shelf.written.size
        clock += 7_000
        phone.kept.leaves()
        delay(20)
        assertEquals(listOf(count, listOf(clock)), listOf(shelf.written.size, shelf.same))
    }

    @Test fun whoMovesTheListHasThePhoneForThat() = played { program ->
        val shelf = Shelf()
        val phone = Phone(this, shelf)
        delay(20)
        program.opens(phone)
        phone.kept.moves = true
        program.set(words("a", 1))
        delay(120)
        assertEquals(emptyList<Any>(), shelf.written)
        phone.kept.moves = false
        Snapshot.sendApplyNotifications()
        delay(30)
        assertEquals(listOf(1), shelf.written.map { it.first })
    }

    @Test fun asTheAppIsLeftItIsWrittenAtOnce() = played { program ->
        val shelf = Shelf()
        val phone = Phone(this, shelf)
        delay(20)
        program.opens(phone)
        program.set(words("a", 1))
        phone.kept.leaves()
        delay(10)
        assertEquals(listOf(1), shelf.written.map { it.first })
        // What stands there is the copy itself: there is nothing to write.
        val next = Phone(this, shelf)
        delay(30)
        next.kept.leaves()
        delay(20)
        assertEquals(1, shelf.written.size)
    }

    /** A program that began anew, or was not asked for a while, tells the last part alone: what is further up was here, and stays. */
    @Test fun whatWasFurtherUpStaysWhereTheLastPartAloneIsToldAnew() = played { program ->
        val shelf = Shelf()
        val first = Phone(this, shelf)
        delay(20)
        for (n in 1..300) program.items["w$n"] = words("w$n", n)
        program.part = JSONObject().put("from", 1).put("more", false)
        program.opens(first)
        delay(120)
        assertEquals(300, shelf.there!!.held.items.size)

        // Two hours later, in another run of the program.
        clock += 2 * 3_600_000L
        program.epoch = "l"
        for (n in 301..305) program.items["w$n"] = words("w$n", n)
        program.longAgo += (1..265).map { "w$it" }
        program.part = JSONObject().put("from", 266).put("more", true)
        val next = Phone(this, shelf)
        delay(30)
        assertEquals(300, next.drawn.last().size)
        program.opens(next)
        assertEquals("the screen has what was told", 40, next.drawn.last().size)
        next.kept.leaves()
        delay(30)
        val copy = shelf.there!!.held
        assertEquals((1..305).map { "w$it" }, copy.items.map { it.id })
        assertEquals(listOf(1.0, false, "l"), listOf(copy.floor, copy.more, copy.epoch))
        // And so with all that is told from then on, of which some goes again: also from what is not on the screen.
        program.set(words("w306", 306))
        program.leaves(listOf("w20", "w306"))
        delay(120)
        assertEquals((1..305).filter { it != 20 }.map { "w$it" }, shelf.there!!.held.items.map { it.id })

        // Where more came than was told, nobody knows what is between: the last part stands alone.
        program.epoch = "m"
        for (n in 400..500) program.items["w$n"] = words("w$n", n)
        program.longAgo += (266..460).map { "w$it" }
        program.part = JSONObject().put("from", 461).put("more", true)
        val last = Phone(this, shelf)
        delay(30)
        program.opens(last)
        delay(120)
        assertEquals((461..500).map { "w$it" }, shelf.there!!.held.items.map { it.id })
        assertTrue(shelf.there!!.held.more)
    }

    /** What stands there then is how it was, and is not said to be of now. */
    @Test fun whereThereIsNoRoomTheCopyOfBeforeKeepsItsTime() = played { program ->
        val shelf = Shelf()
        val phone = Phone(this, shelf)
        delay(20)
        program.opens(phone)
        program.set(words("a", 1))
        delay(120)
        shelf.full = true
        clock += 3_600_000
        program.set(words("b", 2))
        delay(120)
        clock += 60_000
        phone.kept.leaves()
        delay(20)
        assertEquals("it is tried once more", listOf(1, 2, 2), shelf.written.map { it.first })
        assertEquals(emptyList<Long>(), shelf.same)
        assertEquals(1_000_000_000L, shelf.there!!.at)
    }

    /** Its agent goes on with it under another name, as after a going back: it is kept under that too, also where nothing else of it changed. */
    @Test fun underAnotherNameItIsWrittenAnew() = played { program ->
        val shelf = Shelf()
        val phone = Phone(this, shelf)
        delay(20)
        program.opens(phone)
        program.set(words("a", 1))
        delay(120)
        assertEquals(listOf(1), shelf.written.map { it.first })
        phone.kept.renamed()
        delay(120)
        assertEquals(listOf(1, 1), shelf.written.map { it.first })
        phone.kept.leaves()
        delay(20)
        assertEquals("written once", listOf(2, 1), listOf(shelf.written.size, shelf.same.size))
    }

    @Test fun whenItWasIsSaidAsShortAsItCanBe() {
        val zone = TimeZone.getTimeZone("Europe/Istanbul")
        val hour = 3_600_000L
        val now = 1_798_443_120_000 // 28 Dec 2026, 10:32 there: a Monday.
        val times = listOf(now - hour, now - 11 * hour, now - 3 * 24 * hour, now - 7 * 24 * hour, now - 100 * 24 * hour)
        assertEquals(listOf("09:32", "Sun 23:32", "Fri 10:32", "21 Dec", "19 Sept"), times.map { asOfSaid(it, now, zone, Locale.UK) })
        assertEquals(listOf("09:32", "Paz 23:32", "Cum 10:32", "21 Ara", "19 Eyl"), times.map { asOfSaid(it, now, zone, Locale.forLanguageTag("tr")) })
    }
}
