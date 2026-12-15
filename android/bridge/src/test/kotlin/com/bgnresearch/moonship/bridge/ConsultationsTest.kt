package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class ConsultationsTest {
    @Test fun chooseOnlyProgramsAdvertisedAsAvailable() {
        val list = installedAgents("pi\tavailable\nfoo\tmissing\ncodex\tavailable\npi\tavailable\n@12\tavailable\nA\tavailable")
        assertEquals(listOf("pi", "codex"), list)
    }

    @Test fun modelCatalogIgnoresDoublesAndConfusingOrInvalidRows() {
        val catalog = ModelCatalog.parse(
            "one\tOrbit\tlow\tlow,high\none\tHidden duplicate\t\t\ntwo\tVisible\t\t\n" +
                "bad\tLand\tmissing\tfast\n---\tFlag\t\t\nbad\tConfusing\u200e\t\t\nmalformed\n",
        )
        assertEquals(listOf("one", "two"), catalog.models.map { it.id })
        val model = catalog.models.first()
        assertEquals("one", model.selection("codex", "unsupported"))
        assertEquals("one@high", model.selection("codex", "high"))
        assertEquals("one-high@high", model.selection("agy", "high"))
        assertTrue(ModelCatalog.parse("sign-in\n").signIn)
    }

    @Test fun envelopeBindsTheProgramDestinationTaskTabAndQuestion() {
        val message = AgentMessage(4, "pi", "Analyse this", model = "one")
        val prior = message.attempt(null)
        assertSame(prior, message.copy().attempt(prior))
        for (different in listOf(
            message.copy(parent = 2), message.copy(program = "codex"), message.copy(task = true),
            message.copy(tab = true), message.copy(model = "two"), message.copy(body = "Instead"),
            message.copy(target = 5, model = "", after = "r"), message.copy(target = 5, model = "", replyTo = "r"),
        )) assertNotEquals(prior.key, different.attempt(prior).key)
        assertFalse(message.copy(replyTo = "r").valid)
        assertFalse(message.copy(after = "r").valid)
        assertFalse(message.copy(target = 5, model = "").valid)
        assertFalse(message.copy(target = 5, model = "", after = "r", replyTo = "r").valid)
        assertFalse(message.copy(target = 6, tab = true, model = "").valid)
        assertFalse(message.copy(model = "-options").valid)
        assertTrue(message.copy(body = "😀".repeat(4096)).valid)
        assertFalse(message.copy(body = "😀".repeat(4096) + "!").valid)
        assertFalse(prior.toString().contains(message.body))
        assertFalse(prior.toString().contains(prior.key))
    }

    @Test fun olderBridgeLosesOnlyTheOverviewRequestAndNeverFallsBackAfterSending() = runBlocking {
        val commands = mutableListOf<Int>()
        val peer = Consultations {
            commands.add(it.frame[5].toInt())
            throw LinkException(Failure.Ended)
        }
        assertNull(peer.overview())
        val note = AgentMessage(5, "pi", "test", target = 7, replyTo = "r").attempt(null)
        for (latest in listOf(true, false)) {
            val error = runCatching { peer.send(note, latest) }.exceptionOrNull() as LinkException
            assertEquals(Failure.Ended, error.failure)
        }
        val next = AgentMessage(5, "pi", "more", target = 7, after = "r").attempt(null)
        for (latest in listOf(true, false)) {
            val error = runCatching { peer.send(next, latest) }.exceptionOrNull() as LinkException
            assertEquals(if (latest) Failure.Ended else Failure.Unsupported, error.failure)
        }
        assertEquals(listOf(14, 18, 7, 20), commands)
    }

    @Test fun humanFollowUpCanChangeModeButKeepsTheOriginalConversation() = runBlocking {
        val source = Turn("r", 3, 5, 2, false, true, true, true, 1, "pi", "model", false,
            "hello", "", Turn.State.Answered, "done", "/home/é")
        val next = AgentMessage(1, "pi", "é", task = true, target = 3, after = source.id).attempt(null)
        val result = source.copy(id = "s", key = next.key, question = "é", task = true, number = 6, isUser = true,
            state = Turn.State.Running)
        val peer = Consultations { command ->
            assertArrayEquals(Request.followUp(1, "r", true, "é", next.key).frame, command.frame)
            Reply.Turns(listOf(result))
        }
        assertEquals(result, peer.send(next, true, source))
        for (bad in listOf(result.copy(key = "other"), result.copy(parent = 2), result.copy(terminal = 4),
            result.copy(number = 5), result.copy(isUser = false), result.copy(depth = 1), result.copy(model = ""),
            result.copy(folder = "/home/e\u0301"), result.copy(task = false), result.copy(agent = "claude"),
            result.copy(question = "e\u0301"), result.copy(id = "r"))) {
            val wrong = Consultations { Reply.Turns(listOf(bad)) }
            assertTrue(runCatching { wrong.send(next, true, source) }.exceptionOrNull() is LinkException)
        }
        val wrong = Consultations { fail("The source changed before delivery"); throw AssertionError() }
        for (changed in listOf(source.copy(id = "earlier"), source.copy(state = Turn.State.NeedsInput))) {
            assertTrue(runCatching { wrong.send(next, true, changed) }.exceptionOrNull() is LinkException)
        }
    }

    @Test fun inboxDetailsAndHumanReceiptsAreBoundToTheirFullIdentity() = runBlocking {
        val row = Turn("q", 3, 5, 2, false, true, true, true, 1, "pi", "test", true,
            "hello", "", Turn.State.NeedsInput, "which…", "/home/é")
        val detail = row.copy(shortened = false, answer = "which option?")
        val preview = Consultations { command ->
            assertArrayEquals(Request.history("q").frame.apply { this[size - 4] = 0 }, command.frame)
            Reply.Turns(listOf(detail))
        }
        assertEquals(detail, preview.detail(row))
        for (bad in listOf(row.copy(agent = "claude"), row.copy(task = false), row.copy(model = "alt"),
            row.copy(id = "other"), row.copy(isUser = true), row.copy(parent = 2), row.copy(terminal = 4),
            row.copy(depth = 1), row.copy(number = 2), row.copy(folder = "/home/e\u0301"))) {
            assertFalse(row.sameReceipt(bad))
            val remote = Consultations { Reply.Turns(listOf(bad)) }
            assertTrue(runCatching { remote.detail(row) }.exceptionOrNull() is LinkException)
        }
        val request = AgentMessage(1, "pi", "é", task = true, target = 3, replyTo = "q").attempt(null)
        val answer = detail.copy(id = "r", key = request.key, question = "é", number = 6, isUser = true,
            state = Turn.State.Running)
        for (bad in listOf(answer.copy(number = 5), answer.copy(isUser = false), answer.copy(depth = 1),
            answer.copy(folder = "/home/e\u0301"), answer.copy(task = false), answer.copy(agent = "claude"),
            answer.copy(question = "e\u0301"), answer.copy(id = "q"))) {
            val remote = Consultations { Reply.Turns(listOf(bad)) }
            assertTrue(runCatching { remote.send(request, true, detail) }.exceptionOrNull() is LinkException)
        }
        val remote = Consultations { Reply.Turns(listOf(answer)) }
        assertEquals(answer, remote.send(request, true, detail))
        assertTrue(runCatching { remote.overview() }.exceptionOrNull() is LinkException)
    }

    @Test fun historyAndReceiptMustMatchTheSelectedConversation() = runBlocking {
        val first = Turn("one", 3, 1, 1, false, true, false, false, 1, "pi", "", false,
            "hello", "key", Turn.State.Running, "")
        val second = first.copy(id = "two", number = 2)
        suspend fun read(turns: List<Turn>) = Consultations { Reply.Turns(turns) }.history("one", 3)
        assertEquals(listOf(first, second), read(listOf(first, second)))
        for (turns in listOf(
            listOf(second), listOf(first.copy(terminal = 8)), listOf(first, first), listOf(second, first),
            listOf(first, second.copy(parent = 4)), listOf(first, second.copy(terminal = 6)), listOf(first.copy(number = 0)),
        )) assertTrue(runCatching { read(turns) }.exceptionOrNull() is LinkException)
        val peer = Consultations { Reply.Turns(listOf(first)) }
        val note = AgentMessage(1, "pi", "hello").attempt(null)
        assertTrue(runCatching { peer.send(note, true) }.exceptionOrNull() is LinkException)
    }
}
