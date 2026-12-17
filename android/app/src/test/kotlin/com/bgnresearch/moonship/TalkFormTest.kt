package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When a conversation that goes on in its Terminal shows as a chat. */
class TalkFormTest {
    @Test fun itOpensInTheUsualForm() {
        for (usual in listOf(true, false)) {
            val form = TalkForm()
            form.enter(talks = true, usual = usual)
            assertEquals(usual, form.chat)
        }
    }

    @Test fun anAgentStartedWhileItsTerminalIsInViewTurnsNothing() {
        val form = TalkForm()
        form.enter(talks = false, usual = true)
        assertFalse(form.chat)
        // Seen without a conversation, it has no form yet: the next time it is opened, it takes the usual one.
        assertFalse(form.decided)
        form.enter(talks = true, usual = true)
        assertTrue(form.chat)
    }

    @Test fun theFormThatWasChosenComesBackWhateverIsUsual() {
        val form = TalkForm()
        form.enter(talks = true, usual = true)
        form.choose(asChat = false)
        form.enter(talks = true, usual = true)
        assertFalse(form.chat)
        form.choose(asChat = true)
        form.enter(talks = true, usual = false)
        assertTrue(form.chat)
    }

    @Test fun aConversationThatEndedGivesTheTerminalBackAndTheNextOneComesAsItWas() {
        val form = TalkForm()
        form.enter(talks = true, usual = true)
        form.end()
        assertFalse(form.chat)
        form.enter(talks = false, usual = true)
        assertFalse(form.chat)
        form.enter(talks = true, usual = false)
        assertTrue(form.chat)
    }
}
