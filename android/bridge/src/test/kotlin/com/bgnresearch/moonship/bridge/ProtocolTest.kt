package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Test
import java.util.concurrent.LinkedBlockingQueue
import kotlin.coroutines.ContinuationInterceptor

class ProtocolTest {
    private val greeting = Greeting(ByteArray(16) { 7 }.base64(), ByteArray(12) { 3 }.base64())

    @Test fun acceptTrailingConversationAndPendingQuestionsWhileAnAgentWorks() {
        fun facts(vararg tail: Int) = (Reply.decode(Writer().apply {
            tag(14, 7)
            string("work"); string("codex"); flag(false); int(0)
            string("working"); string(""); string("Codex"); string("busy"); long(9)
            flag(false); string("/project"); string("Test")
            tail.forEach(::int)
        }.data()) as Reply.Info).facts
        assertFalse(facts().needsAttention)
        assertFalse(facts(1).needsAttention)
        assertTrue(facts(1).conversation)
        assertTrue(facts(0, 3, 42, 0).needsAttention)
        assertEquals(3, facts(0, 3, 42, 0).openAsyncQuestions)
        assertThrows(LinkException::class.java) { facts(0, 3) }
        assertThrows(LinkException::class.java) { facts(0, 3, 0, 0) }
        assertThrows(LinkException::class.java) { facts(0, 129, 1, 0) }
        assertEquals(0, facts(1).questionRevision)
        assertEquals(0x2_0000_0003L, facts(1, 5, 3, 2, 9).questionRevision)
        assertEquals("working", facts(0, 3, 42, 0).status)
    }

    /** The words of what is asked come behind the number, and nothing of them from a computer of before. */
    @Test fun whatAnAgentAsksBesideItsWorkIsToldInWords() {
        fun facts(tail: Writer.() -> Unit) = (Reply.decode(Writer().apply {
            tag(14, 7)
            string("work"); string("claude"); flag(false); int(0)
            string("working"); string(""); string("claude"); string("busy"); long(9)
            flag(false); string("/project"); string("Test"); flag(true); int(1); long(42)
            tail()
        }.data()) as Reply.Info).facts
        assertEquals("" to false, facts {}.let { it.asksFor to it.elsewhere })
        assertEquals("Asks for npm token" to false, facts { int(0); string("Asks for npm token") }.let { it.asksFor to it.elsewhere })
        assertEquals("Sign in at App Store Connect" to true, facts { int(1); string("Sign in at App Store Connect") }.let { it.asksFor to it.elsewhere })
        assertThrows(LinkException::class.java) { facts { int(1); int(400) } }
    }

    @Test fun askAndStartTabsUseTheSameQuestionPayloadButDistinctCommands() {
        assertArrayEquals(byteArrayOf(5, 0, 0, 0, 40, 14, 0, 0, 0), Request.overview().frame)
        val helper = Request.ask(7, "codex", "model", false, "question", "receipt").frame
        for ((tab, start, code) in listOf(
            Triple(false, false, 1), Triple(false, true, 6), Triple(true, false, 15), Triple(true, true, 17),
        )) {
            val request = Request.ask(7, "codex", "model", false, "question", "receipt", tab, start)
            assertArrayEquals(helper.copyOf().apply { this[5] = code.toByte() }, request.frame)
        }
    }

    @Test fun humanReplyAndReminderCarryExactUserIdentityAndRevision() {
        val normal = Request.reply(12, "id", "reply", "key").frame
        assertEquals(7, normal[5].toInt())
        assertArrayEquals(normal.copyOf().apply { this[5] = 18 }, Request.reply(12, "id", "reply", "key", true).frame)
        assertArrayEquals(
            byteArrayOf(13, 0, 0, 0, 49, 8, 0, 0, 0, -1, -1, -1, -1, 1, 0, 0, 0),
            Request.dismissQuestions(8, 0x1ffffffffL).frame,
        )
    }

    @Test fun reassembleOuterPacketsAndCoreFramesAcrossEveryBoundary() {
        val payload = ByteArray(190_000) { (it % 251).toByte() }
        val request = Request.write(17, payload)
        val bytes = Packet.request(request, 8)
        for (step in listOf(1, 13, 257, 32767, 131072)) {
            val queue = ByteQueue()
            val core = ByteQueue()
            var opening = 0
            var offset = 0
            while (offset < bytes.size) {
                val end = minOf(offset + step, bytes.size)
                queue.append(bytes.copyOfRange(offset, end))
                offset = end
                while (true) {
                    val packet = queue.packet() ?: break
                    assertEquals(8, packet.id)
                    when (packet.kind) {
                        1 -> opening++
                        2 -> {
                            assertTrue(packet.body.size in 1..32768)
                            core.append(packet.body)
                        }
                        else -> fail()
                    }
                }
            }
            assertEquals(1, opening)
            val decoded = Reader(core.frame()!!)
            assertEquals(4, decoded.byte())
            assertEquals(17, decoded.int())
            assertArrayEquals(payload, decoded.blob())
            decoded.finish()
            assertEquals(0, queue.available)
            assertEquals(0, core.available)
        }
    }

    @Test fun rejectOverlargeLengthsBeforeReadingThePayload() {
        for (n in listOf(-1, 32769, Int.MAX_VALUE)) {
            val q = ByteQueue()
            q.append(Writer().apply { tag(2, 1, n) }.data())
            assertThrows(LinkException::class.java) { q.packet() }
        }
        for (n in listOf(-1, 0, 64 * MIB + 1, Int.MAX_VALUE)) {
            val q = ByteQueue()
            q.append(Writer().apply { int(n) }.data())
            assertThrows(LinkException::class.java) { q.frame() }
        }
    }

    @Test fun aProjectOnlyChangeProducesANewLayoutEvenWithTheSameInboxAndTerminals() {
        val frame = Writer().apply { tag(13, 0, 0, 0, 0, 0); long(13) }.data()
        val before = (Reply.decode(frame) as Reply.Layout).sidebar
        val after = (Reply.decode(frame + Writer().apply { long(0x700000002L) }.data()) as Reply.Layout).sidebar
        assertEquals(before.inboxRevision, after.inboxRevision)
        assertEquals(0L, before.projectsRevision)
        assertEquals(0x700000002L, after.projectsRevision)
    }

    @Test fun readNestedLayoutAndHelpersOnceInSidebarOrder() {
        val frame = Writer().apply {
            tag(13, 4)
            int(1); int(2)
            int(0); int(3); long(3)
            int(0); int(1); long(2)
            int(0); int(2)
            int(0); int(4)
            int(0); int(5)
            int(1); int(3) // pins
            int(1); int(4) // unseen
            int(2); int(4); int(1); int(5); int(4)
            int(4) // focused id + 1
        }.data()
        val layout = (Reply.decode(frame) as Reply.Layout).sidebar
        assertEquals(listOf(3, 1, 4, 5, 2), layout.ordered)
        assertEquals(listOf(4, 5), layout.helpers(1))
        assertEquals(3, layout.focus)
        assertEquals(0, layout.inboxRevision)
        val tail = Writer().apply { long(0x700000002L); int(8) }.data()
        assertEquals(layout.copy(inboxRevision = 0x700000002L), (Reply.decode(frame + tail) as Reply.Layout).sidebar)
        // 0.18 names the Terminals that hold a chat after both revisions.
        val chats = Writer().apply { long(7); long(0); int(1); int(4); string("0123456789abcdef0123456789abcdef") }.data()
        assertEquals(mapOf(4 to "0123456789abcdef0123456789abcdef"), (Reply.decode(frame + chats) as Reply.Layout).sidebar.chats)
        // 0.19 names the conversations that go on in their Terminals after the chats, also where there is no chat.
        val session = "5f2c9d1e-0b7a-4c5e-9a51-9d1f4be0a7c3"
        val talks = Writer().apply { int(1); int(5); string(session) }.data()
        (Reply.decode(frame + chats + talks) as Reply.Layout).sidebar.let {
            assertEquals(setOf(4), it.chats.keys)
            assertEquals(mapOf(5 to session), it.talks)
        }
        val alone = Writer().apply { long(7); long(0); int(0); int(2); int(5); string(session); int(1); string("x") }.data()
        assertEquals(mapOf(5 to session, 1 to "x"), (Reply.decode(frame + alone) as Reply.Layout).sidebar.talks)
        (Reply.decode(frame + chats) as Reply.Layout).sidebar.let { assertTrue(it.talks.isEmpty() && !it.follows) }
        // None yet, but they are followed there.
        val none = Writer().apply { int(0) }.data()
        (Reply.decode(frame + chats + none) as Reply.Layout).sidebar.let { assertTrue(it.talks.isEmpty() && it.follows) }
        // A Terminal outside the list, one that holds a chat, the same one twice, and one without a session are refused.
        for (wrong in listOf(listOf(9 to "a"), listOf(4 to "a"), listOf(5 to "a", 5 to "b"), listOf(5 to ""))) {
            val bytes = Writer().apply { int(wrong.size); for ((id, said) in wrong) { int(id); string(said) } }.data()
            assertThrows(LinkException::class.java) { Reply.decode(frame + chats + bytes) }
        }
        val stranger = Writer().apply { long(7); long(0); int(1); int(9); string("0123456789abcdef0123456789abcdef") }.data()
        assertThrows(LinkException::class.java) { Reply.decode(frame + stranger) }
        assertEquals(2, layout.rows.size)
        assertEquals(listOf(3L, 2L), (layout.rows.first() as Pane.Split).weights)
        assertEquals(setOf(4), layout.unseen)
        assertEquals(setOf(3), layout.pins)
    }

    @Test fun sinceWhenEachAgentIsAsItIsComesLastWithTheClockItIsToldBy() {
        // Terminals 1 and 2 in their rows, no pins, none unseen, no Helpers, none in front; both revisions, no chat, no talk.
        val frame = Writer().apply { tag(13, 2, 0, 1, 0, 2, 0, 0, 0, 0); long(7); long(0); int(0); int(0) }.data()
        fun told(vararg pairs: Pair<Int, Long>) = Writer().apply { int(pairs.size); for ((id, second) in pairs) { int(id); long(second) } }.data()
        val clock = Writer().apply { long(5060) }.data()
        fun read(bytes: ByteArray) = (Reply.decode(bytes) as Reply.Layout).sidebar
        // A computer before 0.24 tells none of it: no age then.
        read(frame).let { assertEquals(emptyMap<Int, Long>() to 0L, it.since to it.clock) }
        // A Terminal that is not in the list is left out, and the message is read all the same.
        read(frame + told(1 to 5000, 9 to 4000, 2 to 4400) + clock).let {
            assertEquals(mapOf(1 to 5000L, 2 to 4400L) to 5060L, it.since to it.clock)
            assertEquals(listOf(1, 2), it.ordered)
        }
        read(frame + told() + clock).let { assertEquals(emptyMap<Int, Long>() to 5060L, it.since to it.clock) }
        // What comes after the clock is 0.25's profiles; after those, what comes one day is left unread.
        val none = Writer().apply { int(0) }.data()
        assertEquals(read(frame + told(1 to 5000) + clock), read(frame + told(1 to 5000) + clock + none + Writer().apply { int(3); long(1) }.data()))
        // Cut in the middle: a count the bytes cannot hold, a pair without its second, no clock, half a clock.
        val whole = frame + told(1 to 5000, 2 to 4400) + clock
        for (cut in listOf(frame + Writer().apply { int(3); int(1); long(5000) }.data(), whole.copyOf(whole.size - 8 - 4),
            whole.copyOf(whole.size - 8), whole.copyOf(whole.size - 4), frame + byteArrayOf(1, 0))) {
            assertThrows(LinkException::class.java) { Reply.decode(cut) }
        }
        // Told by a clock an hour behind this phone's: a minute ago is a minute ago here.
        read(whole).byClock(8660).let { assertEquals(mapOf(1 to 8600L, 2 to 8000L) to 0L, it.since to it.clock) }
        // The same message a second later is the same Sidebar: nothing in the list is drawn again for it.
        assertEquals(read(whole).byClock(8660), read(whole).copy(clock = read(whole).clock + 1).byClock(8661))
        // Ahead of it: a second not yet come is now.
        assertEquals(mapOf(1 to 100L, 2 to 100L), read(whole).copy(clock = 4000).byClock(100).since)
        assertEquals(read(frame), read(frame).byClock(100))
    }

    @Test fun theProfileEachTerminalWasStartedThroughComesAfterTheClock() {
        val frame = Writer().apply { tag(13, 2, 0, 1, 0, 2, 0, 0, 0, 0); long(7); long(0); int(0); int(0) }.data()
        val timed = Writer().apply { int(1); int(1); long(5000); long(5060) }.data()
        fun named(vararg pairs: Pair<Int, String>) = Writer().apply { int(pairs.size); for ((id, profile) in pairs) { int(id); string(profile) } }.data()
        fun read(bytes: ByteArray) = (Reply.decode(bytes) as Reply.Layout).sidebar
        // A computer before 0.25 sends nothing after the clock; one with no such Terminal sends nothing either.
        assertEquals(emptyMap<Int, String>(), read(frame + timed).profiles)
        assertEquals(mapOf(2 to "claude@work"), read(frame + timed + named(2 to "claude@work")).profiles)
        // A Terminal that is not in the list is left out, and the rest is read.
        assertEquals(mapOf(1 to "codex@home"), read(frame + timed + named(9 to "claude@work", 1 to "codex@home")).profiles)
        // What may come after them one day is left unread.
        assertEquals(read(frame + timed + named(2 to "claude@work")),
            read(frame + timed + named(2 to "claude@work") + Writer().apply { int(4); long(9) }.data()))
        // The clock goes on to be told by this phone's.
        assertEquals(mapOf(2 to "claude@work"), read(frame + timed + named(2 to "claude@work")).byClock(9000).profiles)
        // Cut in the middle, an empty profile, or one Terminal twice: malformed, as the rest.
        val whole = frame + timed + named(1 to "claude@work", 2 to "codex@home")
        for (wrong in listOf(whole.copyOf(whole.size - 3), whole.copyOf(whole.size - 14), frame + timed + named(1 to ""),
            frame + timed + named(1 to "claude@work", 1 to "codex@home"), frame + timed + Writer().apply { int(5); int(1) }.data())) {
            assertThrows(LinkException::class.java) { Reply.decode(wrong) }
        }
    }

    /** 0.29 tells the list after the awake flag (layout.rs `Sidebar::write`, rows.rs `Told::write`): read forward; a tail
     * of rubbish or one cut short leaves the Sidebar as 0.28 told it, never refused whole. */
    @Test fun theRowsPutAwayAndTheBellComeAfterTheAwakeFlag() {
        val frame = Writer().apply { tag(13, 2, 0, 1, 0, 2, 0, 0, 0, 0); long(7); long(0); int(0); int(0) }.data()
        val timed = Writer().apply { int(1); int(1); long(5000); long(5060) }.data()
        val noProfiles = Writer().apply { int(0) }.data()
        val awake = Writer().apply { int(1) }.data()
        val tail = Writer().apply {
            // Each Terminal's workspace: 2 in "w2", 9 is not in the list.
            int(2); int(2); string("w2"); int(9); string("w9")
            // Rows put away: the workspace w2 snoozed until 5660, Terminal 1 done by a merge, a kind of mark not known.
            int(3)
            int(0); string("w2"); int(1); long(5660); long(5000); int(0)
            int(1); int(1); int(0); long(0); long(4000); int(1)
            int(1); int(2); int(7); long(0); long(4000); int(0)
            // Muted, looked at lately, the bell (changed at 31, 4 unread), and the flag again.
            int(1); string("w2")
            int(1); int(1); int(1); long(5050)
            long(31); int(4)
            int(1)
        }.data()
        fun read(bytes: ByteArray) = (Reply.decode(bytes) as Reply.Layout).sidebar
        val list = read(frame + timed + noProfiles + awake + tail).list!!
        assertEquals(mapOf(2 to "w2"), list.workspaces)
        assertEquals(ListMark.Put.Snoozed, list.mark("w2")!!.put)
        assertEquals(5660L, list.mark("w2")!!.until)
        assertEquals(ListMark(ListMark.Put.Done, 0, 4000, ListMark.Why.Merged), list.mark(1))
        assertNull(list.mark(2))
        assertEquals(setOf("w2"), list.muted)
        assertEquals(mapOf(ListRow(terminal = 1) to 5050L), list.touched)
        assertEquals(31L to 4, list.notices to list.unread)
        // By this phone's clock, an hour ahead: the snooze ends ten minutes from its now, as on the computer.
        read(frame + timed + noProfiles + awake + tail).byClock(8660).list!!.let {
            assertEquals(9260L, it.mark("w2")!!.until)
            assertEquals(8600L, it.mark("w2")!!.at)
        }
        // A computer of 0.28 stops at the flag; one of 0.25 before it: no list, the rest as it was.
        assertNull(read(frame + timed + noProfiles + awake).list)
        assertNull(read(frame + timed + noProfiles).list)
        // Cut anywhere in the tail, or rubbish in it: no list, and the Sidebar is read all the same.
        val whole = frame + timed + noProfiles + awake + tail
        for (end in listOf(6, 20, 40, 90, tail.size - 10)) {
            val cut = read(whole.copyOf(whole.size - end))
            assertEquals(listOf(1, 2), cut.ordered)
        }
        val rubbish = Writer().apply { int(0); int(1); int(5); string("w") }.data()
        assertNull(read(frame + timed + noProfiles + awake + rubbish).list)
    }

    /** 0.29 tells after the bell each Terminal whose conversation waits for its plan (layout.rs `Sidebar::write`,
     * plan_stop.rs `PlanStop::write`), and the awake flag after them: a Core that tells none ends with the flag alone. */
    @Test fun eachTerminalWhoseConversationWaitsForItsPlanComesAfterTheBellAndBeforeTheFlag() {
        val frame = Writer().apply { tag(13, 2, 0, 1, 0, 2, 0, 0, 0, 0); long(7); long(0); int(0); int(0) }.data()
        // The clock says 5060; no profiles, the awake flag, then the list: no workspaces, marks, muted or looked at.
        val before = Writer().apply { int(1); int(1); long(5000); long(5060); int(0); int(1); int(0); int(0); int(0); int(0) }.data()
        val bell = Writer().apply { long(31); int(4) }.data()
        val flag = Writer().apply { int(1) }.data()
        fun plans(vararg told: Triple<Int, String, Pair<Long, String>>) = Writer().apply {
            int(told.size)
            for ((terminal, case, rest) in told) { int(terminal); string(case); long(rest.first); string(rest.second) }
        }.data()
        fun read(bytes: ByteArray) = (Reply.decode(bytes) as Reply.Layout).sidebar
        // Terminal 2 goes on by itself at 5600; 1 is used up with no time and no name; a way of a later version is read past,
        // and so is a Terminal not in the list.
        val told = plans(Triple(1, "sleeps", 9L to "x"), Triple(2, "goes-on", 5600L to "5-hour limit"), Triple(1, "used-up", 0L to ""),
            Triple(9, "passed", 5000L to "weekly limit"))
        read(frame + before + bell + told + flag).list!!.let {
            assertEquals(mapOf(2 to PlanStop(PlanStop.Case.GoesOn, 5600, "5-hour limit"), 1 to PlanStop(PlanStop.Case.UsedUp, 0, "usage limit")), it.plans)
            assertEquals(31L to 4, it.notices to it.unread)
        }
        // With an empty list, and from a Core before it that ends with the flag after the bell: none, the bell as told.
        for (bytes in listOf(frame + before + bell + plans() + flag, frame + before + bell + flag)) read(bytes).list!!.let {
            assertEquals(emptyMap<Int, PlanStop>(), it.plans)
            assertEquals(31L to 4, it.notices to it.unread)
        }
        // A computer of 0.28 tells no list at all.
        assertNull(read(frame + Writer().apply { int(1); int(1); long(5000); long(5060); int(0); int(1) }.data()).list)
        // By this phone's clock, an hour ahead: it goes on an hour later here; no time stays none.
        read(frame + before + bell + told + flag).byClock(8660).list!!.plans.let {
            assertEquals(9200L, it.getValue(2).until)
            assertEquals(0L, it.getValue(1).until)
        }
        // Cut short, or a count the bytes cannot hold: no plan, and the rest of the list as told.
        val whole = frame + before + bell + told + flag
        for (wrong in listOf(whole.copyOf(whole.size - 10), frame + before + bell + Writer().apply { int(5); int(2) }.data() + flag)) {
            read(wrong).list!!.let {
                assertEquals(emptyMap<Int, PlanStop>(), it.plans)
                assertEquals(31L to 4, it.notices to it.unread)
            }
        }
        // A limit's name is kept to 48 bytes, never in the middle of a letter.
        assertEquals("x".repeat(48), PlanStop.called("x".repeat(60)))
        assertEquals("ö".repeat(24), PlanStop.called("ö".repeat(30)))
    }

    /** 0.50 tells last when a person wrote in what the list shows, and when they looked at it (layout.rs `Sidebar::write`, rows.rs `Wrote::write`). These are
     * bytes of a Core: one of 0.49 with Helpers of a chat, an agent asleep and an update, the same with that behind it, and one that knows of nothing yet. */
    @Test fun whenAPersonWroteComesLastAndOneOfBeforeTellsNothingOfIt() {
        fun bytes(hex: String) = hex.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        fun read(bytes: ByteArray) = (Reply.decode(bytes) as Reply.Layout).sidebar
        val before = bytes("0d0200000000000000030000000000000004000000000000000000000000000000000000000000000000000000000000000000000000000000000000000100000003000000881300000000" +
            "0000c4130000000000000000000001000000010000000300000020000000616261626162616261626162616261626162616261626162616261626162616200000000000000000000000000" +
            "000000000000000000000000000000010000000100000004000000200000006364636463646364636463646364636463646364636463646364636463646364010000000100000003000000" +
            "9213000000000000010000002b0000005b7b226964223a312c2270726f66696c65223a22636f646578222c227374617465223a2272756e73227d5d01000000")
        val wrote = bytes("0400000000000000200000006162616261626162616261626162616261626162616261626162616261626162a00f000000000000ba13000000000000010000000100000034000000000000" +
            "0000bf13000000000000020000000b0000002f776f726b2f6f72626974a00f000000000000ba130000000000000200000000000000740e000000000000000000000000000001000000")
        val none = bytes("0d0200000000000000030000000000000004000000000000000000000000000000000000000000000000000000000000000000000000000000000000000100000003000000881300000000" +
            "0000c4130000000000000000000001000000000000000000000000000000000000000000000000000000000000000000000001000000000000000100000000000000010000000000000001" +
            "0000000000000001000000")
        val space = "ab".repeat(16)
        val told = read(before + wrote)
        assertEquals(WroteTimes(mapOf(space to Wrote(4000, 5050)), mapOf(4 to Wrote(0, 5055)), mapOf("/work/orbit" to Wrote(4000, 5050), "" to Wrote(3700, 0))), told.list!!.wrote)
        assertEquals(mapOf(3 to space) to listOf(1L), told.list.workspaces to told.updates.map { it.id })
        // A computer of 0.49 told all but that; one that knows of nothing yet says so.
        assertNull(read(before).list!!.wrote)
        assertEquals(read(before), told.copy(list = told.list.copy(wrote = null)))
        assertEquals(WroteTimes(), read(none).list!!.wrote)
        // By this phone's clock, an hour ahead; what is not known stays so. The same message a second later is the same list.
        val here = told.byClock(8660)
        assertEquals(WroteTimes(mapOf(space to Wrote(7600, 8650)), mapOf(4 to Wrote(0, 8655)), mapOf("/work/orbit" to Wrote(7600, 8650), "" to Wrote(7300, 0))), here.list!!.wrote)
        assertEquals(here, told.copy(clock = 5061).byClock(8661))
        // None of them is still to come.
        assertEquals(Wrote(7000, 7000), told.copy(clock = 3000).byClock(7000).list!!.wrote!!.workspaces[space])
        // Cut short it is not told, and all before it is there. One of a kind that a later version tells is read past.
        for (end in listOf(5, 12, 40, 90)) assertEquals("$end", read(before), read(before + wrote.copyOf(wrote.size - end)))
        val later = wrote.clone().also { it[4] = 9 }
        assertEquals(told.list.wrote!!.copy(workspaces = emptyMap()), read(before + later).list!!.wrote)
        // 0.51 says of the rows whose field holds words that wait; a line of another kind is read past. One of before says nothing of that.
        fun line(words: String) = bytes("%02x000000".format(words.length)) + words.toByteArray()
        val lines = bytes("03000000") + line("kept 4") + line("draft 4") + line("agents 4 2") + bytes("01000000")
        assertNull(told.list.says)
        assertEquals(RowsSaid(setOf(4)), read(before + wrote + lines).list!!.says)
        assertEquals(RowsSaid(), read(before + wrote + bytes("0000000001000000")).list!!.says)
    }

    /** Whether a plan's stop needs the person decides whether its row is under Needs You or Working (plan_stop.rs
     * `needs_you`); a chat tells it in its state, or of a program before it, as `usedUp` and `goOn` (`of_state`). */
    @Test fun aPlansStopNeedsThePersonOnlyWhereNothingGoesOnWithoutThem() {
        fun stop(case: PlanStop.Case, until: Long) = PlanStop(case, until, "5-hour limit")
        val now = 30_000L
        assertFalse(stop(PlanStop.Case.GoesOn, 34_200).needsYou(now))
        assertFalse(stop(PlanStop.Case.UsedUp, 34_200).needsYou(now))
        assertEquals(PlanStop.Case.Anew, stop(PlanStop.Case.UsedUp, 27_000).caseAt(now))
        assertTrue(stop(PlanStop.Case.UsedUp, 27_000).needsYou(now))
        assertTrue(stop(PlanStop.Case.UsedUp, 0).needsYou(now))
        for (case in listOf(PlanStop.Case.Passed, PlanStop.Case.WillNotTerminal, PlanStop.Case.WillNotConversation)) {
            assertTrue(stop(case, 34_200).needsYou(now))
        }
        fun state(text: String) = PlanStop.ofState(org.json.JSONObject(text))
        assertEquals(PlanStop(PlanStop.Case.GoesOn, 1_766_140_440, "5-hour limit"),
            state("""{"planStop":{"case":"goes-on","until":1766140440000,"limit":"5-hour limit"}}"""))
        assertNull(state("""{"planStop":{"case":"sleeps","until":1766140440000}}"""))
        assertEquals(PlanStop(PlanStop.Case.GoesOn, 34_200, "usage limit"), state("""{"usedUp":{"until":34200000},"goOn":{"at":34200000}}"""))
        assertEquals(PlanStop(PlanStop.Case.Passed, 27_000, "usage limit"), state("""{"usedUp":{"until":27000000,"passed":true}}"""))
        assertEquals(PlanStop.Case.WillNotTerminal, state("""{"usedUp":{"missed":"terminal"}}""")?.case)
        assertEquals(PlanStop(PlanStop.Case.UsedUp, 0, "usage limit"), state("""{"usedUp":{}}"""))
        assertNull(state("""{"usedUp":null,"phase":"quiet"}"""))
    }

    /** The bell's list as `moonship list notifications` writes it (notifications.rs `json`), and the request's words. */
    @Test fun theBellsListIsReadEntryByEntryAndAskedInTheListsWords() {
        assertArrayEquals(Writer().apply { tag(130, 3); blob("snooze".encodeToByteArray()); blob("w2".encodeToByteArray()); blob("+3600".encodeToByteArray()) }.frame(),
            Request.list("snooze", "w2", "+3600").frame)
        assertArrayEquals(Writer().apply { tag(130, 2); blob("seen".encodeToByteArray()); blob("7".encodeToByteArray()) }.frame(), Request.seen(7).frame)
        val text = """{"version":1,"unread":2,"revision":31,"notifications":[
            {"number":9,"kind":"asks","title":"Asks you","body":"Allow cargo bench?","workspace":"w2","terminal":4,"link":"","about":"","at":1797000000,"read":false},
            {"number":8,"kind":"checks","title":"Checks failed","body":"lint","workspace":"","terminal":0,"link":"javascript:alert(1)","about":"From Terminal 3","at":1796999000,"read":true},
            {"number":"seven","kind":"done","title":"Rubbish"},
            {"number":6,"kind":"later","title":"   "},
            {"number":5,"kind":"something new","title":"A kind of a later version","terminal":-2,"extra":{"x":1}},
            "not an entry"]}"""
        val notices = Notices.of(text)!!
        assertEquals(2 to 31L, notices.unread to notices.revision)
        assertEquals(listOf(9L, 8L, 5L), notices.list.map { it.number })
        assertEquals("", notices.list[1].link)
        assertEquals(0, notices.list[2].terminal)
        assertEquals("something new", notices.list[2].kind)
        for (rubbish in listOf("", "[]", "{}", """{"version":2,"notifications":[]}""", """{"version":1}""", "{\"version\":1,")) {
            assertNull(rubbish, Notices.of(rubbish))
        }
    }

    @Test fun profilesAndAPlanAreAskedInTheComputersWords() {
        // `profiles` with its words as `open` has them, none to only read.
        assertArrayEquals(Writer().apply { tag(62); int(0) }.frame(), Request.profiles().frame)
        assertArrayEquals(Writer().apply { tag(62); int(2); string("show"); string("claude@work") }.frame(),
            Request.profiles(listOf("show", "claude@work")).frame)
        assertArrayEquals(Writer().apply { tag(64); string("claude@work"); int(0) }.frame(), Request.usage("claude@work").frame)
        assertArrayEquals(Writer().apply { tag(64); string("codex"); int(1) }.frame(), Request.usage("codex", fresh = true).frame)
        // A plan is only read: it never holds a connection that should be replaced.
        assertFalse(Request.usage("codex").blocksRecovery)
    }

    @Test fun rejectInvalidGridsRangesAndDuplicateDestinations() {
        for (body in listOf(
            Writer().apply { tag(8, 0); long(1) },
            Writer().apply { tag(8, (70 shl 16) + 10); long(-1) },
            Writer().apply { tag(11); long(10); long(11); long(14); int(0) },
            Writer().apply { tag(13, 2, 0, 4, 0, 4, 0, 0, 0, 0) },
            Writer().apply { tag(13, 2, 0, 4, 0, 5, 0, 0, 1, 4, 5, 0) },
            Writer().apply { tag(18, 3); raw(byteArrayOf(0xff.toByte(), 0, 0)) },
        )) assertThrows(LinkException::class.java) { Reply.decode(body.data()) }
    }

    @Test fun wheelPressureLeavesAllKeyboardSlotsAndNoReplayBuffer() {
        val receipts = Receipts()
        repeat(32) {
            assertTrue(receipts.canWrite(5, true))
            receipts.add(1, 5, true, it.toLong())
        }
        assertFalse(receipts.canWrite(1, true))
        assertFalse(receipts.awaitingKey)
        repeat(64) {
            assertTrue(receipts.canWrite(1, false))
            receipts.add(2 + it % 2, 1, false, 200L + it)
        }
        assertFalse(receipts.canWrite(1, false))
        assertTrue(receipts.awaitingKey)
        repeat(32) { assertTrue(receipts.acknowledge(300L + it)) }
        assertEquals(263L, receipts.lastKeyAt)
        assertEquals(setOf(2, 3), receipts.clear())
        assertTrue(receipts.clear().isEmpty())
        assertFalse(receipts.acknowledge(350))
        assertFalse(receipts.canWrite(2 * MIB + 1, false))
    }

    @Test fun stalledWriterNeedsANewerPongAndOnlyAnAckRenewsItsBudget() {
        val pending = Receipts()
        pending.pong()
        pending.add(7, 1, true, 0L)
        assertFalse(pending.stalled(90_000L, 0))
        pending.pong()
        pending.add(7, 1, true, 2_400L)
        assertFalse(pending.stalled(2_499, 0))
        assertTrue(pending.stalled(2_500, 0))
        assertFalse(pending.stalled(7_999, 1_000))
        assertTrue(pending.stalled(8_000, 1_000))
        assertTrue(pending.acknowledge(8_000))
        assertFalse(pending.stalled(90_000, 0))
        pending.pong()
        assertFalse(pending.stalled(10_499, 0))
        pending.add(8, 1, false, 13_900)
        assertFalse(pending.stalled(14_000, 0)) // recent key
        assertFalse(pending.stalled(15_899, 0))
        assertTrue(pending.stalled(15_900, 0))
        pending.add(9, 1, false, 19_999)
        assertTrue(pending.stalled(20_000, Long.MAX_VALUE)) // firm cap
        assertEquals(setOf(8, 9), pending.clear())
        pending.pong()
        assertFalse(pending.stalled(1_000_000, 0))
    }

    private class Scripted(greeting: Greeting) : BytePipe {
        private val incoming = LinkedBlockingQueue<ByteArray>().apply { add(greeting.encoded()) }
        val outgoing = LinkedBlockingQueue<ByteArray>()
        var closed = false
        fun feed(bytes: ByteArray) { incoming.add(bytes) }
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            val bytes = incoming.take()
            check(bytes.size <= count)
            bytes.copyInto(target, offset)
            return bytes.size
        }
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            outgoing.add(bytes.copyOfRange(offset, offset + count))
        }
        override fun close() {
            closed = true
            incoming.offer(byteArrayOf())
        }
    }

    @Test fun aSlowGitHubLookupCanFinishAndDoesNotPreventRouteRecovery() = runBlocking {
        var now = 0L
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, clock = { now },
            dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        bridge.start()
        try {
            val response = async { runCatching { ProjectDirectory(bridge::request).call("ship", "workspace", "--refresh") { text("repo") } } }
            withTimeout(1_500) { while (pipe.outgoing.isEmpty()) delay(1) }
            now = 30_000L
            pipe.feed(Packet.make(6, 1))
            delay(650) // pass the clock check with the connection alive
            assertTrue(bridge.canReplace)
            val branch = Writer().apply {
                tag(18)
                string("""{"version":1,"repo":"team/Orbit","pr":null}""")
            }.frame()
            pipe.feed(Packet.make(2, 1, branch))
            assertEquals("team/Orbit", withTimeout(1_500) { response.await().getOrThrow() })
        } finally { bridge.close() }
    }

    @Test fun replacementKeeperStopsBeforeAnySubscriptionOrInput() = runBlocking {
        val pipe = Scripted(greeting)
        val error = runCatching { Bridge.prepare(pipe, greeting.installation, "different") }.exceptionOrNull()
        assertEquals(Failure.Keeper, (error as LinkException).failure)
        assertTrue(pipe.closed)
        assertTrue(pipe.outgoing.isEmpty())
    }

    @Test fun unconfirmedInputIsScopedToOnlyItsOriginalPane() = runBlocking {
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        var missing = setOf<Int>()
        bridge.onLostInput = { missing = it }
        bridge.start()
        assertTrue(bridge.write(5, "x".toByteArray()))
        assertTrue(bridge.write(8, "wheel".toByteArray(), wheel = true))
        assertTrue(bridge.write(9, "y".toByteArray()))
        pipe.feed(Packet.make(2, 1, Writer().apply { tag(3) }.frame()))
        pipe.feed(Packet.make(9, 0))
        withTimeout(2_000) { while (bridge.active) kotlinx.coroutines.delay(1) }
        assertEquals(setOf(9), missing)
        assertFalse(bridge.write(5, "x".toByteArray()))
        assertTrue(pipe.closed)
    }

    @Test fun whoWroteHearsOnceWhetherTheComputerHasIt() = runBlocking {
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        val told = mutableListOf<String>()
        bridge.onLostInput = { told += "lost $it" }
        // Nothing was accepted yet, so there is nothing to hear of it.
        assertFalse(bridge.write(5, "early".toByteArray()) { told += "early $it" })
        bridge.start()
        assertTrue(bridge.write(5, "first".toByteArray()) { told += "first $it" })
        assertTrue(bridge.write(5, "second".toByteArray()) { told += "second $it" })
        assertTrue(bridge.write(5, "third".toByteArray()) { told += "third $it" })
        assertTrue(told.isEmpty())
        // Nothing at all is there at once.
        assertTrue(bridge.write(5, ByteArray(0)) { told += "nothing $it" })
        assertEquals(listOf("nothing true"), told)
        told.clear()
        pipe.feed(Packet.make(2, 1, Writer().apply { tag(3) }.frame()))
        pipe.feed(Packet.make(9, 0))
        withTimeout(2_000) { while (bridge.active) kotlinx.coroutines.delay(1) }
        assertEquals(listOf("first true", "second false", "third false", "lost [5]"), told)
        assertFalse(bridge.write(5, "late".toByteArray()) { told += "late $it" })
        assertEquals(4, told.size)
    }

    @Test fun frozenWriterClearsOnlyThatChannelAndLateReceiptsNeverConfirmNewKeys() = runBlocking {
        var now = 0L
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, clock = { now },
            dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        val losses = mutableListOf<Set<Int>>()
        bridge.onLostInput = { losses += it }
        bridge.interactive = false
        var siblingBytes = 0
        bridge.subscribe(Request.attach(12)) {
            (it.getOrNull() as? Reply.Output)?.let { data -> siblingBytes += data.data.size }
        }
        bridge.start()
        suspend fun feed(data: ByteArray) {
            val target = bridge.receivedBytes + data.size
            pipe.feed(data)
            withTimeout(1_500) { while (bridge.receivedBytes < target) kotlinx.coroutines.delay(1) }
        }
        val complete = Writer().apply { tag(3) }.frame()
        val output = Writer().apply { tag(6); blob(byteArrayOf(65)) }.frame()
        val wheel = byteArrayOf(27, 91, 65)
        try {
            feed(Packet.make(6, 1) + Packet.make(2, 1, Writer().apply { tag(8, 80 shl 16 or 24); long(0) }.frame()))
            repeat(32) { assertTrue(bridge.write(7, wheel, wheel = true)) }
            assertFalse(bridge.write(7, wheel, wheel = true))
            bridge.probe(fresh = true)
            feed(Packet.make(6, 2))
            now = 2_500
            withTimeout(2_000) { while (!bridge.write(7, wheel, wheel = true)) kotlinx.coroutines.delay(5) }
            assertTrue(losses.isEmpty())
            repeat(64) { assertTrue(bridge.write(8 + it % 2, byteArrayOf(120))) }
            assertFalse(bridge.write(10, byteArrayOf(120)))
            assertTrue(bridge.awaitingInput)
            bridge.pause()
            now = 50_000
            bridge.probe(fresh = true)
            feed(Packet.make(6, 3) + Packet.make(2, 2, complete) + Packet.make(2, 1, output))
            assertTrue(bridge.awaitingInput)
            assertTrue(losses.isEmpty())
            now += 6_000
            withTimeout(2_000) { while (losses.isEmpty()) kotlinx.coroutines.delay(5) }
            assertEquals(listOf(setOf(8, 9)), losses)
            assertFalse(bridge.awaitingInput)
            assertTrue(bridge.active)
            assertTrue(bridge.write(12, byteArrayOf(121)))
            feed(Packet.make(2, 3, complete) + Packet.make(3, 3) + Packet.make(2, 1, output))
            assertTrue(bridge.awaitingInput)
            feed(Packet.make(2, 4, complete))
            assertFalse(bridge.awaitingInput)
            assertEquals(2, siblingBytes)
            assertTrue(bridge.active)
            assertEquals(1, losses.size)
        } finally { bridge.close() }
    }

    @Test fun completeTerminalCanIdleForeverButAResizeNeedsItsOwnBytes() {
        val progress = ReadProgress(0)
        assertFalse(progress.stalled(1_999, 2_000))
        assertTrue(progress.stalled(2_000, 2_000))
        progress.received(2_010)
        progress.observe(Reply.Attached(80, 24, 3), 2_010)
        progress.received(3_010)
        progress.observe(Reply.Output(byteArrayOf(4)), 3_010)
        progress.received(4_500) // part of a split output frame
        assertFalse(progress.stalled(6_499, 2_000))
        assertTrue(progress.stalled(6_500, 2_000))
        progress.observe(Reply.Output(byteArrayOf(5, 6)), 6_501)
        progress.received(7_000)
        assertFalse(progress.stalled(700_000, 2_000))
        progress.observe(Reply.Attached(80, 36, 700), 700_005)
        assertTrue(progress.stalled(706_005, 6_000))
        progress.observe(Reply.Attached(80, 24, 0), 710_000)
        assertFalse(progress.stalled(900_000, 2_000))
    }

    @Test fun pongsAndSiblingOutputCannotKeepInitialOrResumedPartialGridsAlive() = runBlocking {
        var now = 0L
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, resumed = 9, clock = { now },
            dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        val lost = mutableMapOf<Int, Failure>()
        var bytes = 0
        fun watch(id: Int) = bridge.subscribe(Request.attach(id)) { result ->
            val output = result.getOrNull() as? Reply.Output
            if (id == 10 && output != null) bytes += output.data.size
            (result.exceptionOrNull() as? LinkException)?.let { lost[id] = it.failure }
        }
        watch(9) // claims the reserved, already-open stream 2
        watch(10)
        watch(11)
        watch(12)
        bridge.start()
        suspend fun feed(data: ByteArray) {
            val target = bridge.receivedBytes + data.size
            pipe.feed(data)
            withTimeout(1500) { while (bridge.receivedBytes < target) kotlinx.coroutines.delay(1) }
        }
        fun attach(number: Long) = Writer().apply { tag(8, 80 shl 16 or 24); long(number) }.frame()
        fun output(count: Int) = Writer().apply { tag(6); blob(ByteArray(count)) }.frame()
        try {
            feed(Packet.make(6, 1) + Packet.make(2, 2, attach(16) + output(6)) +
                Packet.make(2, 3, attach(0) + output(2)) + Packet.make(2, 5, attach(1)))
            // Stream 4 has received nothing. Stream 5 keeps making progress.
            bridge.pause()
            now = 30_000
            bridge.probe(fresh = true)
            feed(Packet.make(6, 2))
            assertEquals(0.0, bridge.latency!!, 0.0)
            now = 31_990
            val last = output(1)
            feed(Packet.make(2, 5, last.copyOf(3)))
            now = 32_010
            bridge.probe(fresh = true)
            feed(Packet.make(6, 3) + Packet.make(2, 3, output(7)))
            withTimeout(1_600) { while (lost.size < 2) kotlinx.coroutines.delay(5) }
            assertEquals(mapOf(9 to Failure.Timeout, 11 to Failure.Timeout), lost)
            feed(Packet.make(2, 5, last.copyOfRange(3, last.size)) +
                Packet.make(2, 2, output(10)) + Packet.make(2, 3, output(9)))
            assertTrue(bridge.active)
            assertEquals(18, bytes)
            assertEquals(2, lost.size)
            assertTrue(bridge.write(10, byteArrayOf(65)))
        } finally { bridge.close() }
    }

    @Test fun invalidGridAndScopedEndLeaveAHealthyBridgeAvailable() = runBlocking {
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        val failures = mutableListOf<Failure>()
        for (id in 1..3) bridge.subscribe(Request.attach(id)) {
            failures += (it.exceptionOrNull() as LinkException).failure
        }
        bridge.start()
        try {
            val malformed = Writer().apply { tag(8, 80 shl 16); long(0) }.frame()
            pipe.feed(Packet.make(2, 1, malformed) + Packet.make(3, 2) +
                Packet.make(2, 3, byteArrayOf(-1, -1, -1, -1)))
            withTimeout(1_500) { while (failures.size < 3) kotlinx.coroutines.delay(1) }
            assertEquals(listOf(Failure.Invalid, Failure.Ended, Failure.Invalid), failures)
            assertTrue(bridge.active)
        } finally { bridge.close() }
    }

    /** What is above the screen of Claude Code: a computer that knows no such request is asked once. */
    @Test fun whatIsAboveAScreenIsAskedOfAComputerThatHasIt() = runBlocking {
        val request = Request.above(5, 512)
        assertArrayEquals(byteArrayOf(9, 0, 0, 0, 77, 5, 0, 0, 0, 0, 2, 0, 0), request.frame)
        assertFalse(request.blocksRecovery)
        assertThrows(LinkException::class.java) { Reply.decode(Writer().apply { tag(28, (37 shl 16) + 513); int(0) }.data()) }
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        bridge.start()
        try {
            val told = mutableListOf<Reply.Above?>()
            suspend fun ask(id: Int, answer: Writer.() -> Unit) {
                val count = told.size
                bridge.above(5, 512) { told += it }
                pipe.feed(Packet.make(2, id, Writer().apply(answer).frame()))
                withTimeout(1_500) { while (told.size == count) delay(1) }
            }
            ask(1) { tag(28, (37 shl 16) + 512); blob("rows".encodeToByteArray()) }
            assertEquals(37 to 512, told.single()?.let { it.columns to it.rows })
            assertEquals("rows", told.single()?.data?.decodeToString())
            // Where its program has none, it is asked again; where it knows no such request, it is not.
            ask(2) { tag(4); string("what is above comes as its wheel is turned") }
            ask(3) { tag(4); string("malformed request") }
            assertEquals(listOf(null, null), told.drop(1))
            val sent = pipe.outgoing.size
            bridge.above(5, 512) { told += it }
            assertEquals(4, told.size)
            assertNull(told.last())
            assertEquals(sent, pipe.outgoing.size)
            assertTrue(bridge.active)
        } finally { bridge.close() }
    }

    @Test fun resumeOpeningContainsOnlyReadOnlySubscriptions() {
        val proof = Bridge.resumeProof(greeting, 12)
        assertEquals(greeting, Greeting.parse(proof.copyOf(36)))
        val q = ByteQueue()
        q.append(proof.copyOfRange(36, proof.size))
        for ((index, request) in listOf(Request.sidebar(), Request.attach(12)).withIndex()) {
            val open = q.packet()!!
            val frame = q.packet()!!
            assertEquals(index + 1, open.id)
            assertEquals(1, open.kind)
            assertEquals(open.id, frame.id)
            assertEquals(2, frame.kind)
            assertArrayEquals(request.frame, frame.body)
        }
        assertEquals(0, q.available)
    }

    @Test fun missingSidebarAndLatePartialFramesRecoverWithoutDiscardingReceipts() = runBlocking {
        var now = 0L
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, resumed = 9, clock = { now },
            dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        val grids = mutableListOf<Failure>()
        val failures = mutableListOf<Failure>()
        var retries = 0
        var layouts = 0
        var losses = 0
        bridge.onLostInput = { losses++ }
        bridge.watchSidebar({ retries++ }) {
            if (it.getOrNull() is Reply.Layout) layouts++
            (it.exceptionOrNull() as? LinkException)?.let { error -> failures += error.failure }
        }
        bridge.subscribe(Request.attach(9)) {
            (it.exceptionOrNull() as? LinkException)?.let { error -> grids += error.failure }
        }
        bridge.start()
        suspend fun feed(data: ByteArray) {
            val target = bridge.receivedBytes + data.size
            pipe.feed(data)
            withTimeout(1_500) { while (bridge.receivedBytes < target) kotlinx.coroutines.delay(1) }
        }
        val layout = Writer().apply { tag(13, 0, 0, 0, 0, 0) }.frame()
        val grid = Writer().apply { tag(8, 80 shl 16 or 24); long(0) }.frame()
        val done = Writer().apply { tag(3) }.frame()
        val output = Writer().apply { tag(6); blob(byteArrayOf(65)) }.frame()
        try {
            feed(Packet.make(6, 1) + Packet.make(2, 2, grid))
            now = 2_001
            bridge.probe(fresh = true)
            feed(Packet.make(6, 2) + Packet.make(2, 2, output))
            withTimeout(2_000) { while (retries == 0) kotlinx.coroutines.delay(5) }
            assertTrue(grids.isEmpty())
            assertEquals(0, layouts)
            assertTrue(bridge.write(9, byteArrayOf(70)))
            // Late stream 1 cannot deliver. A complete list and completed
            // grid both stall on the beginning of the following update.
            feed(Packet.make(2, 1, layout) + Packet.make(2, 3, layout + layout.copyOf(2)) +
                Packet.make(2, 2, output + output.copyOf(6)))
            assertEquals(1, layouts)
            now = 4_002
            bridge.probe(fresh = true)
            feed(Packet.make(6, 3))
            withTimeout(2_000) { while (retries < 2 || grids.isEmpty()) kotlinx.coroutines.delay(5) }
            assertEquals(listOf(Failure.Timeout), grids)
            assertTrue(bridge.active && bridge.awaitingInput)
            feed(Packet.make(2, 4, done) + Packet.make(2, 5, layout))
            assertEquals(2, layouts)
            assertFalse(bridge.awaitingInput)
            assertEquals(0, losses)
            assertTrue(failures.isEmpty())
            // Bound recovery on a repeated close.
            feed(Packet.make(3, 5))
            assertEquals(2, retries)
            assertEquals(listOf(Failure.Ended), failures)
            assertTrue(bridge.active)
        } finally { bridge.close() }
    }

    @Test fun sidebarBudgetRenewsButCancellationAndMalformedEventsNeverRetry() = runBlocking {
        var now = 0L
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, clock = { now },
            dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        var retries = 0
        val failures = mutableListOf<Failure>()
        fun watch() = bridge.watchSidebar({ retries++ }) {
            (it.exceptionOrNull() as? LinkException)?.let { error -> failures += error.failure }
        }
        val first = watch()
        bridge.start()
        suspend fun feed(data: ByteArray) {
            val target = bridge.receivedBytes + data.size
            pipe.feed(data)
            withTimeout(1_500) { while (bridge.receivedBytes < target) kotlinx.coroutines.delay(1) }
        }
        try {
            feed(Packet.make(6, 1) + Packet.make(3, 1) + Packet.make(3, 2))
            assertEquals(2, retries)
            now = 25_000
            bridge.probe(fresh = true)
            feed(Packet.make(6, 2) + Packet.make(3, 3))
            assertEquals(3, retries)
            first.close()
            feed(Packet.make(3, 4))
            assertTrue(failures.isEmpty())
            watch()
            feed(Packet.make(2, 5, Writer().apply { tag(3) }.frame()) + Packet.make(3, 5))
            watch()
            feed(Packet.make(2, 6, byteArrayOf(-1, -1, -1, -1)) + Packet.make(3, 6))
            assertEquals(listOf(Failure.Invalid, Failure.Invalid), failures)
            assertEquals(3, retries)
            assertTrue(bridge.active)
        } finally { bridge.close() }
    }

    @Test fun quietTimingOnlyAcceleratesForResponsiveVerifiedAlternatives() {
        fun delay(rtt: Long?, fast: Boolean = true, active: Boolean = false, returning: Boolean = false) =
            PathChecks.quietDelay(rtt, returning, fast, active)
        assertNull(delay(null, fast = false))
        assertEquals(750L, delay(null, active = true))
        assertEquals(500L, delay(6, fast = false))
        assertEquals(880L, delay(110, fast = false))
        assertNull(delay(240, fast = false))
        assertEquals(180L, delay(6))
        assertEquals(320L, delay(80))
        assertEquals(720L, delay(240))
        assertEquals(825L, delay(275))
        assertEquals(145L, delay(6, active = true))
        assertEquals(240L, delay(80, active = true))
        assertEquals(640L, delay(275, active = true))
        assertEquals(550L, delay(275, active = true, returning = true))
        assertEquals(360L, delay(45, fast = false, returning = true))
        assertEquals(500L, delay(45, fast = false, active = true))
        assertNull(delay(400, active = true))
        assertEquals(1_000L, PathChecks.heartbeat(false, true, 3))
        assertEquals(500L, PathChecks.heartbeat(true, false, 3))
        assertEquals(160L, PathChecks.heartbeat(true, true, 3))
        assertEquals(230L, PathChecks.heartbeat(true, true, 230))
        assertEquals(500L, PathChecks.heartbeat(true, true, 640))
    }

    @Test fun onlyFreshPongPromotesIdleRouteAndEarlyReadsSurviveTheSwitch() = runBlocking {
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        val layout = Writer().apply { tag(13, 0, 0, 0, 0, 0) }.frame()
        val grid = Writer().apply { tag(8, 80 shl 16 or 24); long(0) }.frame()
        suspend fun outgoing(): ByteArray = withTimeout(1_500) {
            while (pipe.outgoing.isEmpty()) delay(2)
            pipe.outgoing.remove()
        }
        try {
            val initial = async { bridge.proveRoute(2_000) }
            assertArrayEquals(Packet.make(5, 1), outgoing())
            pipe.feed(Packet.make(6, 1))
            initial.await()
            assertTrue(pipe.outgoing.isEmpty())
            assertFalse(bridge.write(5, byteArrayOf(65)))
            val next = async { bridge.proveRoute(2_000, reserve = 5) }
            assertArrayEquals(Packet.request(Request.sidebar(), 1) + Packet.request(Request.attach(5), 2), outgoing())
            assertArrayEquals(Packet.make(5, 2), outgoing())
            val early = Packet.make(2, 1, layout) + Packet.make(2, 2, grid) + Packet.make(6, 1)
            val expected = bridge.receivedBytes + early.size
            pipe.feed(early)
            withTimeout(1_500) { while (bridge.receivedBytes < expected) delay(1) }
            assertFalse(next.isCompleted)
            assertFalse(bridge.write(5, byteArrayOf(65)))
            pipe.feed(Packet.make(6, 2))
            next.await()
            val reads = mutableListOf<Reply>()
            bridge.watchSidebar({ fail("unexpected retry") }) { it.getOrNull()?.let(reads::add) }
            bridge.subscribe(Request.attach(5)) { it.getOrNull()?.let(reads::add) }
            assertTrue(reads.isEmpty())
            bridge.start()
            assertEquals(listOf(Reply.Layout(Sidebar()), Reply.Attached(80, 24, 0)), reads)
            assertArrayEquals(Packet.make(5, 3), outgoing())
            assertTrue(bridge.write(5, byteArrayOf(65)))
        } finally { bridge.close() }
    }

    @Test fun lostOrInvalidCandidateClosesOnlyItsOwnPipe() = runBlocking {
        suspend fun check(stream: Int, reason: Failure) {
            val pipe = Scripted(greeting)
            val bridge = Bridge.prepare(pipe, resumed = 5,
                dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
            val result = async { runCatching { bridge.proveRoute(300) } }
            if (stream != 0) pipe.feed(Packet.make(2, stream, byteArrayOf(4)) + Packet.make(6, 1))
            val error = result.await().exceptionOrNull() as LinkException
            assertEquals(reason, error.failure)
            assertFalse(bridge.active)
            assertTrue(pipe.closed)
        }
        check(3, Failure.Ended)
        check(0, Failure.Timeout)
    }

    @Test fun pendingInputDefersSilenceCheckAndAnyNewByteCancelsTheCandidate() = runBlocking {
        var now = 0L
        val pipe = Scripted(greeting)
        val bridge = Bridge.prepare(pipe, clock = { now },
            dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher)
        var quiet = 0
        var cancelled = 0
        bridge.fastRecovery = true
        bridge.onQuiet = { quiet++ }
        bridge.onProgress = { cancelled++ }
        bridge.subscribe(Request.attach(5)) {}
        bridge.start()
        suspend fun feed(bytes: ByteArray) {
            val target = bridge.receivedBytes + bytes.size
            pipe.feed(bytes)
            withTimeout(1_500) { while (bridge.receivedBytes < target) delay(1) }
        }
        try {
            val layout = Writer().apply { tag(8, 80 shl 16 or 24); long(0) }.frame()
            val done = Writer().apply { tag(3) }.frame()
            assertEquals(500L, bridge.heartbeatInterval(now))
            feed(Packet.make(6, 1) + Packet.make(2, 1, layout))
            assertEquals(160L, bridge.heartbeatInterval(now))
            bridge.conserving = true
            assertEquals(500L, bridge.heartbeatInterval(now))
            bridge.conserving = false
            assertTrue(bridge.write(5, byteArrayOf(65)))
            bridge.probe(fresh = true)
            now = 1_100
            delay(250)
            assertEquals(0, quiet)
            assertFalse(bridge.canReplace)
            feed(Packet.make(2, 2, done))
            assertTrue(bridge.canReplace)
            bridge.probe(fresh = true)
            now += 200
            withTimeout(1_500) { while (quiet == 0) delay(5) }
            assertEquals(0, cancelled)
            // Not even a complete packet. New network progress still wins.
            feed(byteArrayOf(6))
            assertEquals(1, cancelled)
            assertEquals(1, quiet)
            assertEquals(500L, bridge.heartbeatInterval(now))
            bridge.pause()
            assertEquals(1_000L, bridge.heartbeatInterval(now))
        } finally { bridge.close() }
    }
}
