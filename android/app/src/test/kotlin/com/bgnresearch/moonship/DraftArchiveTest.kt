package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.base64
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class DraftArchiveTest {
    private val pin = "SHA256:" + ByteArray(32) { 4 }.base64().trimEnd('=')
    private val endpoint = Endpoint("host.example", "guest", 22, listOf(pin))
    private val profile = Profile("Test", endpoint, installation = ByteArray(16) { 3 }.base64(), keeper = ByteArray(12).base64())
    private val destination = checkNotNull(DraftScope.of(profile, 3, DraftKind.Command))
    private var now = 1_800_000_000_000L

    private class Memory : DraftStorage {
        private var saved: Pair<String, String>? = null
        override suspend fun read(generation: String): String? = saved?.takeIf { it.first == generation }?.second
        override suspend fun write(generation: String, text: String?) { saved = text?.let { generation to it } }
        override suspend fun erase(generation: String) { if (generation == saved?.first) saved = null }
    }

    private val storage = Memory()
    private fun open() = DraftArchive(storage, "key") { now }
    private fun DraftArchive.note(text: String, id: String = "a") =
        SavedDraft(id, launch, destination, now, DraftBody(text))

    @Test fun identityUsesVerifiedComputerUserKeeperTerminalAndEditor() {
        assertNotEquals(destination, DraftScope.of(profile, 4, DraftKind.Command))
        assertNotEquals(destination, DraftScope.of(profile, 3, DraftKind.NewAgent))
        assertNotEquals(DraftScope.of(profile, 3, DraftKind.Conversation), DraftScope.of(profile, 3, DraftKind.NewAgent))
        for (changed in listOf(
            profile.copy(id = "other"), profile.copy(endpoint = endpoint.copy(user = "elsewhere")),
            profile.copy(keeper = ByteArray(12) { 7 }.base64()), profile.copy(installation = ByteArray(16).base64()),
        )) assertNotEquals(destination, DraftScope.of(changed, 3, DraftKind.Command))
        assertNull(DraftScope.of(profile.resetKeeper(), 3, DraftKind.Command))
        assertNull(DraftScope.of(profile.copy(endpoint = endpoint.copy(fingerprints = emptyList())), 3, DraftKind.Command))
        assertEquals(destination, DraftScope.of(profile.copy(name = "Renamed"), 3, DraftKind.Command))
    }

    @Test fun wordsStayWithAComputerWhicheverWayItIsReached() {
        val through = Profile("Test", Profile.NOWHERE, installation = profile.installation, keeper = profile.keeper, through = listOf(Via("mac", "test")))
        val scope = checkNotNull(DraftScope.of(through, 3, DraftKind.Command))
        assertEquals("It got an address of its own", scope, DraftScope.of(through.copy(endpoint = endpoint, kept = through.account), 3, DraftKind.Command))
        assertEquals("Another computer leads there too", scope, DraftScope.of(through.copy(through = through.through + Via("mini", "t")), 3, DraftKind.Command))
        assertEquals("One with an address is reached over another", destination, DraftScope.of(profile.copy(through = through.through), 3, DraftKind.Command))
        assertNotEquals("Another computer answers", scope, DraftScope.of(through.copy(installation = ByteArray(16).base64()), 3, DraftKind.Command))
    }

    @Test fun anonymousShellHasNoBindingAndMultiplexerChecksProgramSessionAndPins() {
        val raw = Profile("Test", endpoint, mode = Mode.Shell)
        assertNull(DraftScope.of(raw, 1, DraftKind.Command))
        assertNull(DraftScope.of(raw, 1, DraftKind.NewAgent, Mode.Tmux, "session"))
        assertNull(DraftScope.of(raw, 1, DraftKind.Command, Mode.Tmux, "a/b"))
        val valid = DraftScope.of(raw, 1, DraftKind.Command, Mode.Tmux, "session")
        assertNotNull(valid)
        assertEquals(valid, DraftScope.of(raw, 9, DraftKind.Command, Mode.Tmux, "session"))
        assertNotEquals(valid, DraftScope.of(raw, 1, DraftKind.Command, Mode.Zellij, "session"))
        assertNotEquals(valid, DraftScope.of(raw, 1, DraftKind.Command, Mode.Tmux, "another"))
        val changed = raw.copy(endpoint = endpoint.copy(fingerprints = listOf("SHA256:" + ByteArray(32).base64().trimEnd('='))))
        assertNotEquals(valid, DraftScope.of(changed, 1, DraftKind.Command, Mode.Tmux, "session"))
    }

    @Test fun expiryGenerationOversizeAndLateWritesPruneOldCopies() = runBlocking {
        val app = open()
        val value = app.note("Latest")
        app.store("key", value, 3)
        app.store("key", app.note("Old"), 2)
        assertTrue(app.recover("key", destination).isEmpty())
        val next = open()
        assertEquals(listOf(value), next.recover("key", destination))
        now += DraftArchive.LIFETIME
        assertEquals(listOf(value), next.recover("key", destination))
        now++
        assertTrue(next.recover("key", destination).isEmpty())
        assertNull(storage.read("key"))
        app.store("key", app.note("new"), 4)
        app.store("key", app.note("🌙".repeat(17_000)), 5)
        assertTrue(next.recover("key", destination).isEmpty())
        app.store("key", app.note("valid"), 6)
        app.reset("new-key")
        app.store("key", app.note("late"), 7)
        assertNull(storage.read("key"))
        assertNull(storage.read("new-key"))
    }

    @Test fun lastThirtyTwoAndForgottenComputerCannotReturn() = runBlocking {
        val app = open()
        repeat(40) { app.store("key", app.note("Message $it", "id$it"), 1) }
        val other = open()
        val rows = other.recover("key", destination)
        assertEquals(32, rows.size)
        assertEquals("Message 39", rows.first().body.text)
        assertEquals("Message 8", rows.last().body.text)
        assertFalse(rows.first().toString().contains("Message"))
        app.forget(profile.id)
        app.store("key", app.note("late"), 2)
        assertTrue(other.recover("key", destination).isEmpty())
    }

    @Test fun twoWindowsCanClaimOneCopyAndAbortedReviewRestoresIt() = runBlocking {
        val previous = open()
        val old = previous.note("Review me")
        previous.store("key", old, 1)
        val current = open()
        assertFalse(current.claim("key", old, "aborted", 1) { false })
        assertEquals(listOf(old), current.recover("key", destination))
        val results = (1..8).map { async { current.claim("key", old, "claimed-$it", 1) } }.awaitAll()
        assertEquals(1, results.count { it })
        assertTrue(current.recover("key", destination).isEmpty())
        val rows = open().recover("key", destination)
        assertEquals(1, rows.size)
        assertEquals("Review me", rows.single().body.text)
        current.remove("key", rows.single())
        assertNull(storage.read("key"))
    }

    @Test fun explicitReviewNeverGrantsTaskButSameAttemptKeepsItsKey() {
        val message = AgentMessage(3, "orbit", "Check thresholds", task = true, model = "one@high")
        val attempt = message.attempt(null)
        val row = SavedDraft("id", "past", checkNotNull(DraftScope.of(profile, 3, DraftKind.NewAgent)), now,
            DraftBody(message.body, attempt = attempt))
        val recovered = SavedDraft.restored(row.storage())
        assertEquals(row, recovered)
        val draft = AgentDraft()
        draft.review(recovered.body)
        assertFalse(draft.task)
        assertEquals(message.body, draft.text)
        assertSame(recovered.body.attempt, draft.prepare(message, false))
        val different = AgentDraft()
        different.review(recovered.body)
        assertNotEquals(attempt.key, different.prepare(message.copy(task = false), false).key)
    }

    @Test fun arrivingTaskQuestionCannotAdoptANormalDraft() {
        val waiting = Turn("r", 5, 1, 1, false, true, true, false, 3, "orbit", "", true,
            "Review", "request", Turn.State.NeedsInput, "Which device?")
        val note = AgentDraft()
        note.change("This is a separate request")
        note.arm(waiting)
        assertNull(note.replyTo)
        assertTrue(note.stale(waiting))
        assertFalse(note.task)
        note.readdress(waiting)
        assertFalse(note.stale(waiting))
        assertFalse(note.task)
        assertFalse(AgentMessage(3, "orbit", "\uD83D").valid)
    }

    @Test fun recoveredFollowUpKeepsItsReceiptAndCannotBeRetargetedUntilReviewed() {
        val previous = Turn("r", 5, 1, 1, false, true, true, false, 3, "orbit", "", false,
            "Review", "key", Turn.State.Answered, "Done")
        val current = previous.copy(id = "s", number = 2, question = "Continue")
        val original = AgentDraft().apply { change("Try again", previous) }
        val request = AgentMessage(3, "orbit", original.text, target = 5, after = previous.id)
        original.prepare(request, false)
        val row = SavedDraft("id", "past", checkNotNull(DraftScope.of(profile, 5, DraftKind.Conversation)), now,
            original.savedBody())
        val copy = SavedDraft.restored(row.storage())
        assertEquals(row, copy)
        val draft = AgentDraft().apply { review(copy.body) }
        assertTrue(draft.stale(current))
        assertFalse(draft.stale(previous))
        val next = request.copy(after = current.id)
        assertThrows(com.bgnresearch.moonship.bridge.LinkException::class.java) { draft.prepare(next, false) }
        draft.readdress(current)
        assertNotEquals(copy.body.attempt?.key, draft.prepare(next, false).key)
        val legacy = row.storage().apply { remove("after"); getJSONObject("attempt").remove("after") }
        val restored = SavedDraft.restored(legacy)
        assertNull(restored.body.attempt)
        assertEquals(original.text, restored.body.text)
        assertTrue(AgentDraft().apply { review(restored.body) }.stale(previous))
    }
}
