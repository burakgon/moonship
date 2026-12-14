package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class ProgramHostTest : EmulatorClient() {
    private fun open(fromList: Boolean = false): OpenProgram {
        openTerminal()
        waitFor("source folder resolved") { session.facts.folder == "/home/guest" && host.programs.isNotEmpty() }
        if (fromList) {
            ui.onNodeWithTag("workspace-sessions").performClick()
            val name = "list-program-${ui.runOnUiThread { host.id }}"
            ui.onNodeWithTag("session-list").performScrollToNode(hasTestTag(name))
            ui.onNodeWithTag(name).performClick()
        } else {
            ui.onNodeWithTag("workspace-tools").performClick()
            click("open-program")
        }
        waitFor("launch form") { (fleet.panel as? OpenProgram)?.editable == true }
        ui.onNodeWithTag("program-helper").assertIsOff()
        ui.onNodeWithTag("program-cwd").assertTextContains("/home/guest")
        return ui.runOnUiThread { fleet.panel as OpenProgram }
    }

    private fun submitReview() {
        ui.onNodeWithTag("program-prepare").performScrollTo().assertIsEnabled()
            .performSemanticsAction(SemanticsActions.OnClick)
    }

    @Test fun directProgramRunsExactlyOnceInTheReviewedFolderAndLeavesTheOriginalAlone() {
        loginDirect()
        val form = open()
        val owner = form.target.session
        val count = ui.runOnUiThread { host.sessions.size }
        val text = "printf 'opened %s\\n' once\npwd\nexec /bin/sh"
        ui.onNodeWithTag("program-command").performTextReplacement(text)
        ui.onNodeWithTag("program-cwd").performTextReplacement("./")
        ui.onNodeWithTag("program-prepare").assertIsNotEnabled()
        ui.onNodeWithTag("program-cwd").performTextReplacement("/tmp")
        submitReview()
        ui.onNodeWithTag("program-preview").assertTextEquals(text)
        ui.onNodeWithText(context.getString(R.string.cancel)).performClick()
        ui.runOnUiThread {
            assertFalse(form.sent)
            assertSame(owner, session)
            assertEquals(count, host.sessions.size)
        }
        submitReview()
        val approval = ui.runOnUiThread { checkNotNull(form.review) }
        ui.onNodeWithTag("confirm-action").performClick()
        ui.runOnUiThread { form.confirm(fleet, approval) }
        waitFor("new program is in its separate tab") {
            fleet.panel == null && session !== owner && session.id !in host.sidebar.parents &&
                session.ready && session.facts.folder == "/tmp" && "opened once" in session.screen!!.text &&
                "/tmp" in session.screen!!.text && session.view?.inputEnabled == true
        }
        ui.runOnUiThread {
            assertEquals(count + 1, host.sessions.size)
            assertSame(owner, host.sessions[owner.id])
            assertEquals("/home/guest", owner.facts.folder)
        }
        submit("printf 'ready %s\\n' now")
        waitFor("new interactive shell") { "ready now" in session.screen!!.text }
    }

    @Test fun sshListOffersAnEmptyHelperShellWithItsOwnInput() {
        loginSSH()
        val form = open(fromList = true)
        val parent = form.target.session
        click("program-helper")
        submitReview()
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("confirmed attached helper") {
            fleet.panel == null && session !== parent && host.sidebar.parents[session.id] == parent.id &&
                session.facts.folder == parent.facts.folder && session.view?.inputEnabled == true
        }
        val helper = ui.runOnUiThread { session }
        submit("printf 'helper %s\\n' online")
        waitFor("helper interactive") { "helper online" in helper.screen!!.text }
        ui.runOnUiThread { host.select(parent.id) }
        waitFor("parent interactive") { session === parent && parent.view?.inputEnabled == true }
        assertFalse(ui.runOnUiThread { "helper online" in parent.screen!!.text })
    }

    @Test fun changedSourceInvalidatesApprovedCommandAndInstalledAgent() {
        loginDirect()
        val form = open()
        val count = ui.runOnUiThread { host.sessions.size }
        click("program-choice-codex")
        click("program-helper")
        submitReview()
        val approval = ui.runOnUiThread {
            val approved = checkNotNull(form.review)
            assertEquals(listOf("codex"), approved.arguments)
            assertTrue(host.bridge!!.write(form.target.id, "cd /tmp\r".encodeToByteArray()))
            approved
        }
        waitFor("current directory invalidated the review") {
            session.facts.folder == "/tmp" && form.review == null && !form.current
        }
        ui.runOnUiThread {
            form.confirm(fleet, approval)
            assertFalse(form.sent)
            assertEquals(count, host.sessions.size)
            assertSame(form.target.session, session)
        }
        ui.onNodeWithTag("program-check").performScrollTo().assertIsDisplayed()
    }

    @Test fun lostHelperReceiptNeverDuplicatesOrStealsFocus() {
        assumeTrue(options.getString("views") == "yes")
        loginDirect()
        val form = open()
        val parent = form.target.session
        remoteFiles { it.upload(byteArrayOf(1), "test-helper-lost-${parent.id}", "/home/guest") }
        click("program-helper")
        submitReview()
        val approval = ui.runOnUiThread { checkNotNull(form.review) }
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("receipt loss was reported after helper launch") {
            form.sent && !form.busy && form.problem == R.string.program_uncertain &&
                host.sidebar.helpers(parent.id).size == 1
        }
        ui.runOnUiThread {
            form.confirm(fleet, approval)
            form.prepare()
            assertNull(form.review)
            assertSame(parent, session)
        }
        ui.onNodeWithTag("program-prepare").assertDoesNotExist()
        click("program-check")
        waitFor("show sessions without guessing the new target") {
            fleet.panel is Panel.Terminals && session === parent && host.sidebar.helpers(parent.id).size == 1
        }
        val trace = remoteFiles { it.revision("/home/guest/trace-${parent.id}").bytes().decodeToString() }
        assertEquals(1, trace.lines().count { it == "helper" })
    }
}
