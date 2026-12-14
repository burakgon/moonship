package com.bgnresearch.moonship

import android.view.inputmethod.EditorInfo
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.Capability
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.readExactly
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.terminal.TerminalKey
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Requires the opt-in, private terminal-fixture.py. The inner Core and
 * interactive raw PTY are real. Faults target one stream at a time. */
@RunWith(AndroidJUnit4::class)
internal class TerminalRecoveryTest : EmulatorClient() {
    private fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun open(direct: Boolean): Session {
        assumeTrue(options.getString("views") == "yes")
        if (direct) loginDirect() else loginSSH()
        openTerminal()
        val owner = ui.runOnUiThread { session }
        submit("nav-client ${owner.id}")
        waitFor("raw interactive chooser") { owner.screen?.alternate == true && "Choose a profile" in owner.screen!!.text }
        press("show-arrows")
        waitFor("dedicated navigation") { owner.arrows && owner.view?.inputEnabled == true }
        return owner
    }

    private fun marker(action: String, owner: Session) {
        remoteFiles { it.upload(byteArrayOf(1), "test-$action-${owner.id}", "/home/guest") }
    }

    private fun events(name: String) = remoteFiles {
        it.revision("/home/guest/$name").bytes().decodeToString().lines().filter(String::isNotBlank)
    }

    private fun assertPromptKeys(owner: Session) {
        for (direction in listOf("down", "up", "right", "left", "enter")) {
            press("arrow-$direction")
            waitFor("application cursor $direction") { owner.screen?.text?.contains("Last $direction") == true }
        }
        assertEquals(listOf("down", "up", "right", "left", "enter"), events("prompt-events-${owner.id}").takeLast(5))
        ui.onNodeWithTag("terminal-${owner.id}").performTouchInput {
            swipe(center + Offset(0f, height * .14f), center - Offset(0f, height * .14f), 380L)
        }
        waitFor("wheel reached program") {
            owner.screen?.text?.contains("Last wheel") == true && owner.history == null && owner.arrows
        }
    }

    @Test fun directPromptUsesDedicatedKeysAndWheelWithOrWithoutTheIme() {
        val owner = open(true)
        assertPromptKeys(owner)
        capture("prompt-arrows")
        ui.activityRule.scenario.recreate()
        waitFor("same navigation controls after recreation") {
            owner.arrows && owner.view?.inputEnabled == true && !owner.view!!.readingHistory
        }
        press("arrow-up")
        waitFor("arrow after recreation") { "Last up" in owner.screen!!.text }
        press("arrow-close")
        waitFor("regular key bar") { !owner.arrows }
        ui.runOnUiThread { owner.keyboard = true; owner.view?.requestKeyboard() }
        waitFor("keyboard") { owner.keyboard && owner.view?.hasFocus() == true }
        press("show-arrows")
        press("arrow-down")
        waitFor("arrow with keyboard") { "Last down" in owner.screen!!.text }
        val old = ui.runOnUiThread { owner.screen }
        marker("end", owner)
        waitFor("only the viewer restarted") {
            owner.screen !== old && owner.ready && owner.view?.inputEnabled == true && owner.arrows && owner.keyboard
        }
        assertTrue(ui.runOnUiThread { owner.issue == null && owner === session })
        press("arrow-enter")
        waitFor("second accepted entry") { "Enter 2" in owner.screen!!.text }
        capture("prompt-ime")
    }

    @Test fun sshInterruptedAndPartialViewLeaveSiblingFocusAndWriteReceiptsAlone() {
        assumeTrue(options.getString("views") == "yes")
        loginSSH()
        openTerminal()
        val sibling = ui.runOnUiThread { session }
        ui.runOnUiThread { host.perform(Request.beside(sibling.id, Side.Right)) }
        waitFor("two visible panes on tablet") {
            host.selected != sibling.id && session.ready && sibling.attached && sibling.view != null &&
                session.view?.inputEnabled == true
        }
        val owner = ui.runOnUiThread { session }
        submit("nav-client ${owner.id}")
        waitFor("ready prompt") { owner.screen?.alternate == true && "Choose a profile" in owner.screen!!.text }
        press("show-arrows")
        assertPromptKeys(owner)
        val stable = ui.runOnUiThread { host.bridge!! }
        val siblingTrace = events("trace-${sibling.id}")
        val before = events("trace-${owner.id}")
        val old = ui.runOnUiThread { owner.screen }
        marker("receipt", owner)
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("new snapshot with original write still outstanding") {
            owner.screen !== old && owner.ready && stable.awaitingInput && owner.view?.inputEnabled == true &&
                owner.screen!!.text.contains("Mark 1")
        }
        marker("release", owner)
        waitFor("original writer confirmed") { !stable.awaitingInput }
        val recovered = ui.runOnUiThread { owner.screen }
        marker("stall", owner)
        ui.runOnUiThread {
            assertTrue(stable.write(sibling.id, "printf 'sibling %s\\n' live\r".toByteArray()))
            stable.probe(fresh = true)
        }
        waitFor("sibling remains live") {
            sibling.screen?.text?.contains("sibling live") == true && stable.latency != null
        }
        waitFor("recover incomplete resize despite pongs") {
            owner.screen !== recovered && owner.ready && owner.view?.inputEnabled == true && !owner.recovering
        }
        assertTrue(ui.runOnUiThread {
            owner === session && host.bridge === stable && sibling.ready && owner.issue == null && owner.arrows &&
                "BAD" !in owner.screen!!.text && "Mark 1" in owner.screen!!.text
        })
        val after = events("trace-${owner.id}")
        assertEquals(siblingTrace, events("trace-${sibling.id}"))
        assertEquals(listOf("attach", "attach"), after.drop(before.size))
        assertEquals(2, ui.runOnUiThread { host.health.restoredViews })
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
        press("arrow-enter")
        waitFor("still interactive") { owner.screen?.text?.contains("Enter 2") == true }
        capture("prompt-recovered")
        // The transport and the other pane stay live even when only the
        // ordered writer stalls. A focus change does not move the warning.
        waitFor("confirmed Enter") { !stable.awaitingInput }
        marker("hold", owner)
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("unconfirmed second mark") { "Mark 2" in owner.screen!!.text && stable.awaitingInput }
        ui.runOnUiThread { host.select(sibling.id) }
        waitFor("only the original pane needs review") {
            owner.issue == InputIssue.Uncertain && owner.ready && sibling.issue == null &&
                sibling.view?.inputEnabled == true && sibling === session && !stable.awaitingInput
        }
        submit("printf 'writer %s\\n' recovered")
        waitFor("sibling can type before acknowledgement") {
            sibling.screen?.text?.contains("writer recovered") == true && host.bridge === stable && !stable.awaitingInput
        }
        marker("release", owner)
        ui.runOnUiThread { host.select(owner.id) }
        waitFor("review survives returning and a late receipt") {
            owner.issue == InputIssue.Uncertain && owner.view?.inputEnabled == false && session === owner
        }
        press("terminal-continue")
        waitFor("prompt accepts new keys") { owner.view?.inputEnabled == true }
        assertEquals(2, events("prompt-events-${owner.id}").count { it == "mark" })
    }

    @Test fun directMissingWriteReceiptsRecoverTheWheelAndWarnOnlyBeforeTypingAgain() {
        val owner = open(true)
        waitFor("initial command confirmed") { !host.bridge!!.awaitingInput }
        val stable = ui.runOnUiThread { host.bridge!! }
        val before = events("trace-${owner.id}")
        val wheel = "\u001b[<65;8;8M".encodeToByteArray()
        marker("hold", owner)
        ui.runOnUiThread {
            repeat(32) { assertTrue(owner.write(wheel, wheel = true)) }
            assertFalse(owner.write(wheel, wheel = true))
        }
        waitFor("all 32 wheel events reached the program") { "Wheel 32" in owner.screen!!.text }
        waitFor("one new wheel on a fresh writer") { owner.write(wheel, wheel = true) }
        waitFor("wheel recovered with no key warning") {
            "Wheel 33" in owner.screen!!.text && owner.issue == null && owner.view?.inputEnabled == true
        }
        marker("hold", owner)
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("one key reached Core with its receipt held") {
            "Mark 1" in owner.screen!!.text && stable.awaitingInput
        }
        // A delayed batch of 32 wheel receipts cannot acknowledge this key.
        marker("release", owner)
        waitFor("uncertain key without dropping terminal or connection") {
            owner.issue == InputIssue.Uncertain && !stable.awaitingInput && owner.view?.inputEnabled == false
        }
        ui.runOnUiThread {
            assertSame(stable, host.bridge)
            assertTrue(owner.ready && stable.active)
            assertFalse(owner.write("x".encodeToByteArray()))
            assertFalse(owner.paste("x"))
        }
        capture("prompt-receipts")
        marker("release", owner)
        press("terminal-continue")
        waitFor("explicitly resumed input") { owner.issue == null && owner.view?.inputEnabled == true }
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("second intentional key confirmed") { "Mark 2" in owner.screen!!.text && !stable.awaitingInput }
        assertEquals(before, events("trace-${owner.id}"))
        val health = ui.runOnUiThread { host.health }
        assertEquals(1, health.stalledInput)
        assertEquals(1, health.stalledScroll)
        assertEquals(0, health.interruptions)
        val actions = events("prompt-events-${owner.id}")
        assertEquals(33, actions.count { it == "wheel" })
        assertEquals(2, actions.count { it == "mark" })
        ui.runOnUiThread { fleet.open(Panel.Diagnostics(host)) }
        for (label in listOf(R.string.verified_login, R.string.round_trip, R.string.first_screen,
            R.string.stalled_input, R.string.stalled_scroll, R.string.transfer_size)
        ) ui.onNodeWithText(ui.activity.getString(label)).performScrollTo().assertIsDisplayed()
        ui.onNodeWithText("Choose a profile", substring = true).assertDoesNotExist()
        capture("prompt-diagnostics")
        val kinds = health.events.map { it.kind }
        assertTrue(kinds.containsAll(listOf(LinkEvent.ScrollTimeout, LinkEvent.InputTimeout,
            LinkEvent.Uncertain, LinkEvent.Resumed)))
        assertTrue(health.events.all { it.transport == LinkTransport.Direct })
        click("copy-diagnostics")
        val report = checkNotNull(ui.runOnUiThread { ui.activity.pasted() })
        assertTrue(report.contains("inputTimeout"))
        assertTrue(report.contains("scrollTimeout"))
        assertTrue(report.contains("resumed"))
        assertFalse(report.contains("Choose a profile") || report.contains("10.0.2.2") ||
            report.contains("Moonship Lab") || report.contains("guest"))
        click("connection-history")
        ui.onNodeWithTag("history-event-0").assertTextContains(ui.activity.getString(R.string.events_input_resumed)).assertIsDisplayed()
        ui.onNodeWithText(ui.activity.getString(R.string.events_scroll_timeout)).performScrollTo().assertIsDisplayed()
        ui.onNodeWithText("Choose a profile", substring = true).assertDoesNotExist()
        capture("prompt-history")
        ui.runOnUiThread {
            host.disconnect()
            assertEquals(Health(), host.health)
        }
    }

    @Test fun directRepeatedViewerLossOffersManualRefreshWithoutReplayingInput() {
        val owner = open(true)
        val bridge = ui.runOnUiThread { host.bridge!! }
        val before = events("trace-${owner.id}").size
        marker("exhaust", owner)
        waitFor("paused view after the bounded retries") { owner.error == Failure.Ended && !owner.recovering }
        val stopped = ui.runOnUiThread { owner.screen }
        assertEquals(5, events("trace-${owner.id}").size - before)
        ui.runOnUiThread {
            assertTrue(host.bridge === bridge && bridge.active)
            assertFalse(owner.write("x".toByteArray()))
            assertFalse(owner.paste("x"))
            assertNotNull(stopped)
            assertFalse(owner.ready)
        }
        capture("prompt-interrupted")
        press("terminal-refresh-${owner.id}")
        waitFor("manual refresh") {
            owner.screen !== stopped && owner.ready && owner.view?.inputEnabled == true && owner.error == null
        }
        press("arrow-enter")
        waitFor("prompt still usable") { owner.screen?.text?.contains("Enter 1") == true }
        val incident = ui.runOnUiThread { host.health.events.map { it.kind } }
        assertTrue(incident.contains(LinkEvent.ViewerClosed))
        assertEquals(listOf(LinkEvent.ManualRefresh, LinkEvent.ViewerRepaired), incident.takeLast(2))
        assertFalse("mark" in events("prompt-events-${owner.id}"))
    }

    @Test fun directPartialSidebarAndOutputRestoreOnlyTheAffectedRead() {
        exerciseTruncatedUpdates(true)
    }

    @Test fun sshPartialSidebarAndOutputRestoreOnlyTheAffectedRead() {
        exerciseTruncatedUpdates(false)
    }

    private fun exerciseTruncatedUpdates(direct: Boolean) {
        val owner = open(direct)
        val original = ui.runOnUiThread { host.bridge!! }
        remoteFiles { it.upload(byteArrayOf(1), "test-list-start-0", "/home/guest") }
        ui.runOnUiThread {
            original.stop(LinkException(Failure.Ended))
        }
        waitFor("initial list is retried on the new live connection") {
            host.interactive && host.bridge !== original && host.health.restoredLists == 1 &&
                owner === session && owner.ready && owner.view?.inputEnabled == true &&
                owner.screen?.text?.contains("Choose a profile") == true
        }
        val stable = ui.runOnUiThread { host.bridge!! }
        val before = events("trace-${owner.id}")
        marker("hold", owner)
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("pending key reached the prompt") {
            stable.awaitingInput && owner.screen!!.text.contains("Mark 1")
        }
        marker("list-tail", owner)
        waitFor("partial list update restores the original request") { host.health.restoredLists == 2 }
        assertTrue(ui.runOnUiThread {
            stable.awaitingInput && host.bridge === stable && owner.ready && owner.issue == null
        })
        assertEquals(before, events("trace-${owner.id}"))
        marker("release", owner)
        waitFor("real receipt completes on the original writer") { !stable.awaitingInput }
        val first = ui.runOnUiThread { owner.screen }
        marker("tail", owner)
        waitFor("partial output after a complete grid is replaced") {
            host.health.restoredViews == 1 && owner.screen !== first && owner.ready && owner.view?.inputEnabled == true
        }
        if (!ui.runOnUiThread { owner.arrows }) press("show-arrows")
        assertTrue(ui.runOnUiThread {
            host.bridge === stable && host.health.interruptions == 1 && owner === session &&
                owner.issue == null && owner.arrows && owner.screen!!.text.contains("Mark 1")
        })
        assertEquals(listOf("attach"), events("trace-${owner.id}").drop(before.size))
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
        assertPromptKeys(owner)
        capture("restored-sidebar")
        ui.runOnUiThread { fleet.open(Panel.Diagnostics(host)) }
        ui.onNodeWithText(ui.activity.getString(R.string.restored_lists)).performScrollTo().assertIsDisplayed()
        ui.onNodeWithText("Choose a profile", substring = true).assertDoesNotExist()
        capture("restored-sidebar-diagnostics")
        val events = ui.runOnUiThread { host.health.events }
        val restored = events.single { it.kind == LinkEvent.ViewerRepaired }
        assertNotNull(restored.duration)
        assertEquals(if (direct) LinkTransport.Direct else LinkTransport.SSH, restored.transport)
        assertTrue(events.any { it.kind == LinkEvent.GridReady })
        assertTrue(events.any { it.kind == LinkEvent.ViewerStalled })
        assertEquals(2, events.count { it.kind == LinkEvent.ListRetry })
    }

    @Test fun directSilentRouteChangesOnlyAfterTheVerifiedCandidateAnswers() {
        val owner = open(true)
        waitFor("command confirmed") { !host.bridge!!.awaitingInput }
        val stable = ui.runOnUiThread { host.bridge!! }
        val token = ui.runOnUiThread { host.connectionId }
        val auxiliary = runBlocking(Dispatchers.Main) {
            host.bind(token, host.directService().open(Capability.Latency))
        }
        auxiliary.use { independent ->
            marker("quiet", owner)
            waitFor("new Direct path answers without a normal reconnect") {
                host.interactive && host.bridge !== stable && host.link?.resumed == owner.id && owner === session &&
                    owner.ready && owner.view?.inputEnabled == true && owner.issue == null
            }
            ui.runOnUiThread {
                assertEquals(1, host.health.handovers)
                assertEquals(0, host.health.interruptions)
                assertEquals(token, host.connectionId)
                assertFalse(stable.active)
                assertTrue(host.health.recovered!! < 1_800L)
            }
            val bytes = "separate".encodeToByteArray()
            independent.write(bytes)
            assertArrayEquals(bytes, independent.readExactly(bytes.size))
        }
        val trace = events("trace-${owner.id}")
        assertEquals(2, trace.count { it == "attach" })
        assertEquals(1, trace.count { it == "quiet" })
        if (!ui.runOnUiThread { owner.arrows }) press("show-arrows")
        assertPromptKeys(owner)
        ui.runOnUiThread { fleet.open(Panel.Diagnostics(host)) }
        ui.onNodeWithText(ui.activity.getString(R.string.path_handovers)).performScrollTo().assertIsDisplayed()
        capture("recovered-route")
    }

    @Test fun directOriginalProgressWinsWhileAnAlternativeIsStillProbing() {
        val owner = open(true)
        waitFor("command confirmed") { !host.bridge!!.awaitingInput }
        val stable = ui.runOnUiThread { host.bridge!! }
        marker("bounce", owner)
        waitEvent(owner, "resumed")
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("confirmed input on the original path") {
            owner.screen?.text?.contains("Mark 1") == true && !stable.awaitingInput && owner.issue == null
        }
        assertPromptKeys(owner)
        ui.runOnUiThread {
            assertSame(stable, host.bridge)
            assertEquals(0, host.health.handovers)
            assertEquals(0, host.health.interruptions)
        }
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
        assertEquals(listOf("attach", "resumed"), events("trace-${owner.id}").dropWhile { it != "quiet" }.drop(1))
    }

    private fun waitEvent(owner: Session, label: String) {
        ui.waitUntil(8_000) {
            // The fixture writes its trace exactly as the challenger
            // opens. A protected file read can straddle that append.
            try {
                label in events("trace-${owner.id}")
            } catch (error: LinkException) {
                if (error.failure != Failure.FileChanged) throw error
                false
            }
        }
    }

    @Test fun directLostRouteWithOutstandingKeyNeverRepeatsUnconfirmedInput() {
        val owner = open(true)
        waitFor("command confirmed") { !host.bridge!!.awaitingInput }
        val stable = ui.runOnUiThread { host.bridge!! }
        marker("blackout", owner)
        ui.runOnUiThread {
            assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x"))
            assertTrue(stable.awaitingInput)
        }
        waitFor("ordinary reconnect requires user review after a lost receipt") {
            host.interactive && host.bridge !== stable && owner === session && owner.ready &&
                owner.issue == InputIssue.Uncertain && owner.view?.inputEnabled == false &&
                owner.screen?.text?.contains("Mark 1") == true
        }
        ui.runOnUiThread {
            assertEquals(0, host.health.handovers)
            assertEquals(1, host.health.interruptions)
            assertFalse(owner.write("x".encodeToByteArray()))
        }
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
        capture("unconfirmed-route")
        press("terminal-continue")
        waitFor("explicit resumption") { owner.issue == null && owner.view?.inputEnabled == true }
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("second deliberate key confirmed") {
            owner.screen?.text?.contains("Mark 2") == true && !host.bridge!!.awaitingInput
        }
        assertEquals(2, events("prompt-events-${owner.id}").count { it == "mark" })
    }

    @Test fun directForegroundHandoverDoesNotAcceptInputWhileAwaitingProof() {
        val owner = open(true)
        waitFor("command confirmed") { !host.bridge!!.awaitingInput }
        val original = ui.runOnUiThread { host.bridge!! }
        marker("quiet", owner)
        waitEvent(owner, "quiet")
        ui.runOnUiThread {
            host.foreground(false)
            assertFalse(owner.paste("x"))
            host.foreground(true)
            assertFalse(owner.write(byteArrayOf(120)))
            assertFalse(original.write(owner.id, byteArrayOf(120)))
        }
        waitFor("return from background validated on replacement route") {
            host.health.handovers == 1 && host.interactive && session === owner && owner.ready &&
                owner.view?.inputEnabled == true && owner.issue == null && host.bridge !== original
        }
        if (!ui.runOnUiThread { owner.arrows }) press("show-arrows")
        assertPromptKeys(owner)
        assertFalse("mark" in events("prompt-events-${owner.id}"))
    }

    private fun enableStandby(owner: Session) {
        val trace = events("trace-${owner.id}")
        ui.runOnUiThread {
            assertFalse(host.profile.usesStandby)
            fleet.open(Panel.Manage(host))
        }
        ui.onNodeWithTag("manage-standby").performScrollTo().assertIsOff().performClick()
        waitFor("idle SSH proved") {
            host.profile.usesStandby && host.standby.state == StandbyState.Ready &&
                host.bridge!!.fastRecovery && host.link?.login?.ssh?.hasSingleChannel == true
        }
        ui.onNodeWithTag("manage-standby").assertIsOn()
        capture("ssh-standby")
        ui.runOnUiThread { fleet.back() }
        waitFor("interactive terminal retained") { session === owner && owner.view?.inputEnabled == true }
        // A dormant SSH bridge has no sidebar, viewer, focus or size offer.
        assertEquals(trace, events("trace-${owner.id}"))
    }

    @Test fun sshStandbyIsVisibleOnlyAndRequiresAFreshResponseToTakeOver() {
        val owner = open(false)
        enableStandby(owner)
        val primary = ui.runOnUiThread { host.bridge!! }
        ui.runOnUiThread {
            host.foreground(false)
            assertEquals(StandbyState.Idle, host.standby.state)
            assertFalse(primary.fastRecovery)
            host.foreground(true)
        }
        waitFor("visible again with a fresh spare") {
            host.interactive && host.standby.state == StandbyState.Ready && owner.view?.inputEnabled == true
        }
        ui.runOnUiThread {
            val original = host
            fleet.home()
            assertEquals(StandbyState.Idle, original.standby.state)
            fleet.show(original)
        }
        waitFor("reopened original workspace") {
            host.interactive && host.standby.state == StandbyState.Ready && owner.view?.inputEnabled == true &&
                host.link?.login?.ssh?.hasSingleChannel == true
        }
        val trace = events("trace-${owner.id}")
        marker("quiet", owner)
        waitFor("verified idle route took over") {
            host.interactive && host.bridge !== primary && host.health.handovers == 1 &&
                host.standby.state == StandbyState.Ready && owner === session &&
                owner.ready && owner.view?.inputEnabled == true && owner.issue == null
        }
        assertEquals(1, events("trace-${owner.id}").drop(trace.size).count { it == "attach" })
        ui.runOnUiThread {
            assertFalse(primary.active)
            assertEquals(0, host.health.interruptions)
            assertNull(host.profile.login)
        }
        if (!ui.runOnUiThread { owner.arrows }) press("show-arrows")
        assertPromptKeys(owner)
        ui.runOnUiThread { fleet.open(Panel.Manage(host)) }
        click("manage-standby")
        waitFor("standby retired immediately") {
            !host.profile.usesStandby && host.standby.state == StandbyState.Idle && !host.bridge!!.fastRecovery
        }
        ui.runOnUiThread { fleet.open(Panel.Diagnostics(host)) }
        ui.onNodeWithText(ui.activity.getString(R.string.path_handovers)).performScrollTo().assertIsDisplayed()
        capture("ssh-standby-switch")
    }

    @Test fun sshPrimaryRespondingDuringFreshProofKeepsTheSameInputChannel() {
        val owner = open(false)
        enableStandby(owner)
        val primary = ui.runOnUiThread { host.bridge!! }
        marker("bounce", owner)
        waitFor("spare consumed, waiting for a fresh pong") { host.standby.state != StandbyState.Ready }
        waitFor("same SSH with a newly proven standby") {
            host.standby.state == StandbyState.Ready && host.bridge === primary && owner.view?.inputEnabled == true
        }
        assertEquals(0, ui.runOnUiThread { host.health.handovers })
        assertEquals(listOf("attach", "resumed"), events("trace-${owner.id}").dropWhile { it != "quiet" }.drop(1))
        assertPromptKeys(owner)
    }

    @Test fun sshFileChannelPreventsSpeculativeReplacement() {
        val owner = open(false)
        enableStandby(owner)
        val primary = ui.runOnUiThread { host.bridge!! }
        val ssh = runBlocking(Dispatchers.Main) { host.service() }
        runBlocking { ssh.files() }.use {
            assertFalse(ssh.hasSingleChannel)
            marker("quiet", owner)
            waitEvent(owner, "quiet")
            ui.runOnUiThread { primary.probe(fresh = true) }
            val start = android.os.SystemClock.elapsedRealtime()
            ui.waitUntil(2_000) { android.os.SystemClock.elapsedRealtime() - start > 1_150 }
            marker("answer", owner)
            waitEvent(owner, "resumed")
            assertFalse(ssh.hasSingleChannel)
            assertTrue(ssh.active && primary.active)
        }
        assertTrue(ssh.hasSingleChannel)
        val trace = events("trace-${owner.id}")
        assertEquals(1, trace.count { it == "attach" })
        assertSame(primary, ui.runOnUiThread { host.bridge })
        assertPromptKeys(owner)
    }

    @Test fun sshWithoutIdleConnectionReconnectsOnlyOnDemand() {
        val owner = open(false)
        val primary = ui.runOnUiThread { host.bridge!! }
        waitFor("primary is the only active channel") {
            host.standby.state == StandbyState.Idle && host.link?.login?.ssh?.hasSingleChannel == true &&
                !primary.awaitingInput && !primary.fastRecovery
        }
        marker("quiet", owner)
        waitFor("new verified SSH route") {
            host.interactive && host.bridge !== primary && host.health.handovers == 1 &&
                owner === session && owner.ready && owner.view?.inputEnabled == true && owner.issue == null
        }
        assertEquals(StandbyState.Idle, ui.runOnUiThread { host.standby.state })
        assertEquals(0, ui.runOnUiThread { host.health.interruptions })
        if (!ui.runOnUiThread { owner.arrows }) press("show-arrows")
        assertPromptKeys(owner)
    }

    @Test fun sshClosedPrimaryConsumesAndRechecksTheDormantLogin() {
        val owner = open(false)
        enableStandby(owner)
        val before = ui.runOnUiThread { host.connectionId }
        val prior = events("trace-${owner.id}")
        ui.runOnUiThread { host.bridge!!.stop(LinkException(Failure.Ended)) }
        waitFor("ordinary disconnect invalidated old actions and rechecked standby") {
            host.interactive && host.connectionId != before && host.health.interruptions == 1 &&
                host.health.handovers == 1 && owner === session && owner.ready && owner.view?.inputEnabled == true
        }
        assertEquals(1, events("trace-${owner.id}").drop(prior.size).count { it == "attach" })
        if (!ui.runOnUiThread { owner.arrows }) press("show-arrows")
        assertPromptKeys(owner)
    }

    private fun grantDirect(viaSettings: Boolean) {
        waitFor("initial optional check completed") { !host.enrolling && host.profile.access == null }
        if (viaSettings) {
            ui.runOnUiThread { fleet.open(Panel.Manage(host)) }
            click("manage-direct")
            assertNull(ui.runOnUiThread { host.profile.access })
            capture("direct-enroll")
            ui.onNodeWithTag("confirm-action").performClick()
        } else ui.runOnUiThread { host.enroll(false) }
        waitFor("grant validated") { host.canUseDirect && !host.enrolling }
        if (viaSettings) ui.runOnUiThread { fleet.back() }
    }

    private fun awaitDirect(owner: Session, count: Int = 1) {
        waitFor("complete Direct view for the same session", 20_000) {
            host.link?.direct != null && host.health.handovers == count && host.interactive && owner === session &&
                owner.ready && owner.view?.inputEnabled == true && owner.issue == null
        }
    }

    @Test fun sshUpgradeWaitsForImeAndPreservesTheActiveFileSubsystem() {
        assumeTrue(options.getString("enroll") == "yes")
        val owner = open(false)
        val primary = ui.runOnUiThread { host.bridge!! }
        val token = ui.runOnUiThread { host.connectionId }
        val ssh = runBlocking(Dispatchers.Main) { host.service() }
        val ime = ui.runOnUiThread { owner.view!!.onCreateInputConnection(EditorInfo())!! }
        ui.runOnUiThread { assertTrue(ime.setComposingText("x", 1)) }
        runBlocking { ssh.files() }.use { file ->
            grantDirect(false)
            val start = android.os.SystemClock.elapsedRealtime()
            ui.waitUntil(3_000) { android.os.SystemClock.elapsedRealtime() - start > 1_600 }
            ui.runOnUiThread {
                assertSame(primary, host.bridge)
                assertTrue(owner.view!!.hasComposingText)
                assertTrue(ime.finishComposingText())
            }
            waitFor("one explicit IME commit") { owner.screen?.text?.contains("Mark 1") == true }
            awaitDirect(owner)
            assertSame(ssh, runBlocking(Dispatchers.Main) { host.service() })
            assertEquals(token, ui.runOnUiThread { host.connectionId })
            assertTrue(ssh.active)
            // Negotiate SFTP on the already open SSH channel after changing
            // transport. Nothing is read from or written to the filesystem.
            runBlocking {
                file.exchange(3_000) {
                    write(byteArrayOf(0, 0, 0, 5, 1, 0, 0, 0, 3))
                    val answer = readExactly(9)
                    assertEquals(2, answer[4].toInt())
                    assertEquals(3, answer[8].toInt())
                }
            }
        }
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
        assertEquals(2, events("trace-${owner.id}").count { it == "attach" })
        assertPromptKeys(owner)
    }

    @Test fun missingUpgradeListLeavesSshInteractiveUntilACompleteRetry() {
        assumeTrue(options.getString("enroll") == "yes")
        val owner = open(false)
        val first = ui.runOnUiThread { host.bridge!! }
        remoteFiles { it.upload(byteArrayOf(1), "test-list-start-0", "/home/guest") }
        grantDirect(true)
        ui.waitUntil(8_000) { events("trace-${owner.id}").count { it == "attach" } == 2 }
        val start = android.os.SystemClock.elapsedRealtime()
        ui.waitUntil(3_000) { android.os.SystemClock.elapsedRealtime() - start > 2_200 }
        ui.runOnUiThread {
            assertSame(first, host.bridge)
            assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x"))
        }
        waitFor("old SSH still interactive") { owner.screen?.text?.contains("Mark 1") == true }
        awaitDirect(owner)
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
        assertEquals(3, events("trace-${owner.id}").count { it == "attach" })
        assertEquals(0, ui.runOnUiThread { host.health.interruptions })
    }

    @Test fun typingDuringAHandoverCancelsTheOptionalUpgrade() {
        assumeTrue(options.getString("enroll") == "yes")
        val owner = open(false)
        val primary = ui.runOnUiThread { host.bridge!! }
        marker("slow-upgrade", owner)
        grantDirect(false)
        waitEvent(owner, "delayed")
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("key confirmed on SSH") {
            owner.screen?.text?.contains("Mark 1") == true && !primary.awaitingInput
        }
        val start = android.os.SystemClock.elapsedRealtime()
        ui.waitUntil(1_500) { android.os.SystemClock.elapsedRealtime() - start > 580 }
        assertSame(primary, ui.runOnUiThread { host.bridge })
        awaitDirect(owner)
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
        assertEquals(3, events("trace-${owner.id}").count { it == "attach" })
    }

    @Test fun automaticFallbackDoesNotHideAChangedKeeper() {
        assumeTrue(options.getString("enroll") == "yes")
        val owner = open(false)
        grantDirect(true)
        awaitDirect(owner)
        remoteFiles { it.upload(byteArrayOf(1), "drop-direct-once", "/home/guest") }
        ui.runOnUiThread { host.bridge!!.stop(LinkException(Failure.Ended)) }
        waitFor("verified SSH fallback") {
            host.link?.login != null && host.interactive && owner === session && owner.view?.inputEnabled == true
        }
        ui.runOnUiThread { assertTrue(owner.view!!.sendKey(TerminalKey.CHAR, text = "x")) }
        waitFor("accepted on fallback") { owner.screen?.text?.contains("Mark 1") == true }
        awaitDirect(owner, 2)
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
        remoteFiles { it.upload(byteArrayOf(1), "change-keeper-once", "/home/guest") }
        ui.runOnUiThread { host.bridge!!.stop(LinkException(Failure.Ended)) }
        waitFor("keeper change stops instead of trying another account") {
            host.failure == Failure.Keeper && !host.wantsConnection && host.link == null
        }
        ui.runOnUiThread {
            assertFalse(owner.paste("x"))
            assertFalse(owner.ready)
        }
        ui.onNodeWithContentDescription(ui.activity.getString(R.string.review_keeper)).performClick()
        capture("changed-keeper")
        assertNull(ui.runOnUiThread { host.link })
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("explicit confirmation creates an entirely new terminal owner") {
            host.interactive && host.link?.direct != null && host.selectedSession !== owner && host.selectedSession?.ready == true
        }
        assertEquals(1, events("prompt-events-${owner.id}").count { it == "mark" })
    }
}
