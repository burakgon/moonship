package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.Build
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import com.bgnresearch.moonship.bridge.DevelopmentServer
import com.bgnresearch.moonship.bridge.FarPlace
import com.bgnresearch.moonship.bridge.PageDoor
import com.bgnresearch.moonship.bridge.PageWay
import com.bgnresearch.moonship.bridge.developmentServers
import java.net.Socket
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Turn
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.terminal.TerminalKey
import java.io.File
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
internal class EmulatorHostTest : EmulatorClient() {








    @Test fun aServerOfTheComputerAnswersWhereThePhoneIsSignedIn() {
        loginSSH()
        previewStreams(false)
    }

    @Test fun aServerOfTheComputerAnswersWhereThePhoneIsKnown() {
        loginDirect()
        previewStreams(true)
    }

    private fun previewStreams(paired: Boolean) {
        val apps = runBlocking(Dispatchers.Main) {
            if (paired) host.directService().developmentServers() else host.service().developmentServers()
        }
        assertEquals(listOf(DevelopmentServer(4173, "Vite"), DevelopmentServer(9292, "Python", true)), apps)
        val way = runBlocking(Dispatchers.Main) { if (paired) PageWay.direct(host.directService()) { true } else PageWay.ssh(host.service()) { true } }
        fun body(port: Int, path: String): String {
            Socket("127.0.0.1", port).use { client ->
                client.soTimeout = 8_000
                val head = "GET /$path HTTP/1.1\r\nHost: localhost:$port\r\nConnection: close\r\n\r\n"
                client.getOutputStream().write(head.toByteArray())
                val response = client.getInputStream().readBytes().decodeToString()
                return response.substringAfter("\r\n\r\n", "")
            }
        }
        for (app in apps) {
            runBlocking { PageDoor.leadTo(FarPlace("localhost", app.port), { "" }) { way } }.use {
                assertTrue("Atlas" in body(app.port, ""))
                assertTrue("Ferry" in body(app.port, "detail"))
                assertEquals("01a".repeat(180000), body(app.port, "bytes"))
            }
        }
        ui.runOnUiThread { host.disconnect() }
    }




    /** Exercise the actual service only on the opt-in silent AVD. */







    /** Run in a new process with the private package from the previous test. */








    @Test fun sshWindowUsesVerifiedInputAndRestoresAfterBackgroundAndRotation() {
        loginSSH()
        openTerminal()
        val terminal = ui.runOnUiThread { session }
        submit("printf 'Moonship %s\\n' Android")
        waitFor("program output") { session.screen?.text?.contains("Moonship Android") == true }
        capture("ssh")
        ui.activityRule.scenario.recreate()
        waitFor("same session after rotation") { session === terminal && session.view?.inputEnabled == true }
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        ui.runOnUiThread {
            assertFalse(terminal.acceptsInput)
            assertFalse(terminal.write("not sent".encodeToByteArray()))
        }
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        waitFor("foreground verification") { terminal.acceptsInput && terminal.view?.inputEnabled == true }
        val latest = ui.runOnUiThread { host.health.events.takeLast(2) }
        assertEquals(listOf(LinkEvent.Verifying, LinkEvent.Verified), latest.map { it.kind })
        assertNotNull(latest.last().duration)
        assertFalse(ui.runOnUiThread { session.screen?.text?.contains("not sent") == true })
        ui.runOnUiThread { host.disconnect() }
    }

}
