package com.bgnresearch.moonship

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onAllNodesWithText
import com.bgnresearch.moonship.bridge.Shell
import com.bgnresearch.moonship.bridge.Sleep
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/** What becomes of words that another part of the app gives to a Terminal, notes for an agent or a file's path, whatever that Terminal is
 * doing: they are in its line, or they wait in the field over its keys, and are never lost. Run with the sample work, `sample twob`. */
internal class HandedToTerminalTest : ShellTour() {
    /** As Changes and a pull request hand them over, with [id] for the workspace's only tab. */
    private fun handed(id: Int, words: String) = main {
        handToAgent(fleet, host, host.projects.listing.workspaces.first().copy(terminals = listOf(id)), words)
    }

    @Test fun notesForAnAgentAreInItsLineOrWaitInTheField() {
        val owner = ears()
        fun written() = ui.runOnUiThread { owner.draft }
        /** To a program that tells of itself that it is an agent. */
        fun told(words: String) {
            main { host.facts[owner.id] = owner.facts.copy(app = "claude") }
            handed(owner.id, words)
            ui.waitForIdle()
        }
        fun emptied() {
            main {
                owner.closeCommand()
                owner.draft = ""
            }
            gone("draft")
        }
        // Return stays the person's.
        told("Say why.\n")
        hears(owner, "Saywhy.")
        Thread.sleep(400)
        assertEquals("Saywhy.", heard(owner))
        // Each of several lines would run as it comes: they are read first.
        told("Line 4: rename it.\nLine 9: why?\n")
        wait("draft")
        assertEquals("Line 4: rename it.\nLine 9: why?", written())
        emptied()
        // It refuses them until the person has looked at what may have arrived.
        main { owner.reportUncertain() }
        told("Rename it.")
        wait("draft")
        assertEquals("Rename it.", written())
        tap("terminal-line-action")
        gone("terminal-line")
        emptied()
        assertEquals("Saywhy.", heard(owner))
        // Another tab was in front, and its screen is only on its way as they come.
        openTerminal()
        told("Fold it.")
        waitFor("its tab in front, with them") {
            host.selected == owner.id && owner.acceptsInput && (owner.draft == "Fold it." || owner.screen?.text?.contains("Fold it.") == true)
        }
    }

    /** What comes into its line while it asks could be taken for the answer. */
    @Test fun anAgentThatAsksIsAnsweredFirst() {
        val owner = ears()
        fun told(status: String, questions: Int = 0) {
            main { host.facts[owner.id] = owner.facts.copy(app = "claude", status = status, openAsyncQuestions = questions) }
            handed(owner.id, "Say why.")
        }
        for ((status, questions) in listOf("blocked" to 0, "working" to 1)) {
            told(status, questions)
            ui.waitUntil(12_000) { ui.onAllNodesWithText(words(R.string.hand_answer_first)).fetchSemanticsNodes().isNotEmpty() }
            shot("hand-answer-first")
            Thread.sleep(400)
            assertEquals("", heard(owner))
            assertEquals("", ui.runOnUiThread { owner.draft })
            main { fleet.notice = null }
        }
        told("working")
        hears(owner, "Saywhy.")
    }

    /** Of several agents the person says which gets them, also after the device was folded meanwhile. Closed, the question gives them to nobody. */
    @Test fun ofSeveralAgentsThePersonSaysWhichGetsTheWords() {
        val one = ears()
        val other = ears()
        fun offer() = main {
            host.facts[one.id] = one.facts.copy(app = "claude", name = "Skip idle frames")
            host.facts[other.id] = other.facts.copy(app = "codex", name = "Release notes and the screenshots for them")
            handToAgent(fleet, host, host.projects.listing.workspaces.first().copy(terminals = listOf(one.id, other.id)), "Say why.")
        }
        fun top(id: Int) = node("send-to-$id").fetchSemanticsNode().boundsInRoot.top
        fun nobody() {
            Thread.sleep(400)
            assertEquals("", heard(one) + heard(other) + ui.runOnUiThread { one.draft + other.draft })
        }
        offer()
        wait("send-to-${one.id}")
        assertTrue("the one in front stands first", top(other.id) < top(one.id))
        shot("hand-which", 500)
        unfold(951, 669)
        wait("send-to-${one.id}")
        folded()
        wait("send-to-${one.id}")
        nobody()
        tap("send-to-cancel")
        gone("send-to")
        nobody()
        offer()
        wait("send-to-${one.id}")
        ui.waitForIdle()
        Thread.sleep(400)
        tap("send-to-${one.id}")
        gone("send-to")
        // Its screen is only on its way as they come: they are in its line, or wait in the field over its keys.
        waitFor("its tab in front, with them") {
            fleet.selected === host && host.selected == one.id && one.acceptsInput && (one.draft == "Say why." || one.screen?.text?.contains("Say why.") == true)
        }
        assertEquals("", heard(other) + ui.runOnUiThread { other.draft })
        // Begins one of two to ask while the question is open, the other alone is left; and where that asks as well, it is said.
        offer()
        wait("send-to-${other.id}")
        main { host.facts[one.id] = one.facts.copy(status = "blocked") }
        gone("send-to-${one.id}")
        assertTrue(exists("send-to-${other.id}"))
        main { host.facts[other.id] = other.facts.copy(status = "blocked") }
        gone("send-to")
        ui.waitUntil(12_000) { ui.onAllNodesWithText(words(R.string.hand_answer_first)).fetchSemanticsNodes().isNotEmpty() }
    }

    /** Notes on a change are offered to the same agents. They stay where they were written until one has them. */
    @Test fun notesOnAChangeGoToTheAgentThatIsChosen() {
        val one = ears()
        val other = ears()
        val source = ReviewSource("draw.rs", staged = false, revision = null)
        fun left() = ui.runOnUiThread { one.review.notes(one.facts.folder).size }
        main {
            host.facts[one.id] = one.facts.copy(app = "claude", name = "Skip idle frames")
            host.facts[other.id] = other.facts.copy(app = "codex", name = "Release notes")
            one.review.save(one.facts.folder, ReviewComment(source, "", 1..1, "draw.rs:12\n\n    +    if idle {", "Say why."))
            one.review.save(one.facts.folder, ReviewComment(source, "", 3..3, "draw.rs:14\n\n    +    }", "And this?"))
            fleet.open(ReviewPage(one))
        }
        wait("review-send")
        shot("notes", 400)
        tap("review-send")
        wait("send-to-${other.id}")
        shot("notes-which", 400)
        tap("send-to-cancel")
        gone("send-to")
        assertEquals("nobody has them", 2, left())
        node("review-send").assertIsDisplayed()
        tap("review-send")
        wait("send-to-${other.id}")
        ui.waitForIdle()
        Thread.sleep(400)
        tap("send-to-${other.id}")
        waitFor("its tab in front, with them in its field") { host.selected == other.id && fleet.panel == null && "Say why." in other.draft && "And this?" in other.draft }
        assertEquals(0, left())
        assertEquals("", heard(one) + heard(other) + ui.runOnUiThread { one.draft })
    }

    /** They wait in the field over its keys, and it sleeps on until the person sends them. */
    @Test fun wordsForASleeperDoNotWakeIt() {
        val owner = ears()
        main { host.facts[owner.id] = owner.facts.copy(app = "claude", status = "done", sleep = Sleep.Asleep) }
        handed(owner.id, "Say why.")
        wait("draft")
        assertEquals("Say why.", ui.runOnUiThread { owner.draft })
        Thread.sleep(600)
        assertEquals("", heard(owner))
        assertEquals(Sleep.Asleep, ui.runOnUiThread { owner.facts.sleep })
    }

    @Test fun severalLinesGoIntoThePromptOfAProgramThatTakesThemAsOneText() {
        val owner = shell()
        submit("stty raw -echo; printf '\\033[?2004hMode %s\\r\\n' on; x=\$(dd bs=1 count=19 2>/dev/null | od -An -tx1 | tr -d ' \\n'); " +
            "printf '\\033[?2004l'; stty sane; printf 'GOT:%s\\n' \"\$x\"")
        waitFor("a program that takes lines") { owner.screen?.bracketedPaste == true && owner.screen?.text?.contains("Mode on") == true }
        main { host.facts[owner.id] = owner.facts.copy(app = "claude") }
        handed(owner.id, "ONE\nTWO")
        waitFor("what came") {
            owner.screen?.text?.lineSequence()?.joinToString("") { it.trimEnd() }?.contains("GOT:1b5b3230307e4f4e450a54574f1b5b3230317e") == true
        }
        assertEquals("", ui.runOnUiThread { owner.draft })
    }

    @Test fun wordsForAConversationThatNobodyLookedAtYetAreInTheFieldThatIsSeen() {
        begin()
        val id = ui.runOnUiThread { host.sidebar.talks.keys.firstOrNull { it !in host.sidebar.chats && host.sessions[it]?.talk?.decided == false } }
        assumeTrue("a conversation in a Terminal", id != null)
        handed(checkNotNull(id), "Fold it.")
        val room = ui.runOnUiThread { host.talk(id) }
        assertEquals("Fold it.", ui.runOnUiThread { room?.draft })
        main { room?.write("") }
    }

    @Test fun aFilesPathIsInTheLineOrGoesOnInTheCommandThatIsWritten() {
        val owner = ears()
        fun insert(path: String) = main {
            FileBrowser(host, owner).let {
                it.insert(fleet, path)
                it.close()
            }
        }
        insert("/tmp/one two.txt")
        hears(owner, Shell.pathForPaste("/tmp/onetwo.txt"))
        main { owner.compose("open") }
        wait("draft")
        insert("/tmp/three.txt")
        assertEquals("open " + Shell.pathForPaste("/tmp/three.txt"), ui.runOnUiThread { owner.draft })
        assertEquals(Shell.pathForPaste("/tmp/onetwo.txt"), heard(owner))
    }
}
