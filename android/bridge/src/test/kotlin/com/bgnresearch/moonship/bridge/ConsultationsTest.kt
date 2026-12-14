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
            message.copy(target = 5, model = ""), message.copy(target = 5, model = "", replyTo = "r"),
        )) assertNotEquals(prior.key, different.attempt(prior).key)
        assertFalse(message.copy(replyTo = "r").valid)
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
        assertEquals(listOf(14, 18, 7), commands)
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
