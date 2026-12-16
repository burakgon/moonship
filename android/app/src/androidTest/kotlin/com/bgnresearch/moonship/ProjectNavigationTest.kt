package com.bgnresearch.moonship

import android.content.res.Configuration
import android.view.KeyEvent
import androidx.activity.compose.setContent
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import java.util.Locale
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

internal class ProjectNavigationTest : ProjectClient() {
    @Test fun openingANewTabReportsAMovedWorkspaceWithoutFallingBackToHome() {
        assumeTrue(options.getString("projects") == "yes")
        loginDirect()
        val folder = runBlocking(Dispatchers.Main) { host.files().makeFolder(".", "Stale") }
        val id = terminal(folder, "Build")
        waitFor("saved workspace") { host.projects.active?.let { it.id.isNotBlank() && it.folder == folder } == true }
        submit("cd && mv Stale Renamed && printf 'Moved %s\\n' Folder")
        waitFor("workspace moved") { "Moved Folder" in session.screen!!.text && session.facts.folder != folder }
        press("workspace-new-tab")
        press("launch-shell")
        val message = context.getString(R.string.projects_check)
        ui.waitUntil(5_000) { ui.onAllNodesWithText(message).fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText(message).assertIsDisplayed()
        assertEquals(id, ui.runOnUiThread { host.selected })
        assertEquals(1, ui.runOnUiThread { host.sessions.size })
    }

}
