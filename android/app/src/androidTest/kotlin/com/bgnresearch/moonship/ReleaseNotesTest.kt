package com.bgnresearch.moonship

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.os.Build
import androidx.compose.ui.test.*
import java.io.File
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Uses a disposable emulator profile. A connection and credentials are unnecessary. */
internal class ReleaseNotesTest : EmulatorClient() {
    private fun settings() {
        assumeTrue(BuildConfig.DEBUG && options.getString("fresh") == "yes" &&
            Build.FINGERPRINT.contains("sdk_gphone"))
        waitFor("empty lab profile") { fleet.loaded && fleet.panel == null && fleet.saved.isEmpty() }
        ui.onNodeWithContentDescription(context.getString(R.string.settings)).performClick()
        waitFor("settings") { fleet.panel == Panel.Settings }
    }

    @Test fun settingsExplainsThisBuildAndThePreviousAndroidReleaseOffline() {
        settings()
        ui.onNodeWithTag("settings-release").performScrollTo().assertIsDisplayed().performClick()
        ui.onNodeWithTag("release-version").assertIsDisplayed()
            .assertTextContains("${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})", substring = true)
        capture("release")
        ui.onNodeWithTag("release-since").performScrollTo().assertTextContains("0.14.0", substring = true)
        for (name in listOf("projects", "tasks", "bots", "host")) {
            ui.onNodeWithTag("release-$name").performScrollTo().assertIsDisplayed()
        }
        capture("release-projects")
        ui.onNodeWithTag("previous-release").performScrollTo().assertIsDisplayed()
            .assertTextContains("0.15.2-dev (3)", substring = true)
        ui.onNodeWithTag("release-workspace").performScrollTo().assertIsDisplayed()
        capture("previous-release")
    }

    @Test fun githubReleaseNotesOpenOnlyOnRequestAndCarryNoProfileData() {
        val requests = mutableListOf<Intent>()
        val monitor = object : Instrumentation.ActivityMonitor() {
            override fun onStartActivity(intent: Intent): Instrumentation.ActivityResult {
                requests.add(intent)
                return Instrumentation.ActivityResult(Activity.RESULT_CANCELED, null)
            }
        }
        instrumentation.addMonitor(monitor)
        try {
            settings()
            ui.onNodeWithTag("settings-release").performScrollTo().performClick()
            val link = ui.onNodeWithTag("release-github").performScrollTo().assertIsDisplayed()
            assertTrue(requests.isEmpty())
            link.performClick()
            ui.waitForIdle()
            val request = requests.single()
            assertEquals(Intent.ACTION_VIEW, request.action)
            assertTrue(request.hasCategory(Intent.CATEGORY_BROWSABLE))
            assertEquals("https://github.com/burakgon/moonship/releases/latest", request.dataString)
            assertNull(request.extras)
            assertNull(request.clipData)
        } finally {
            instrumentation.removeMonitor(monitor)
        }
    }

    @Test fun onlyOpeningTheNotesClearsTheSettingsShortcut() {
        settings()
        val shortcut = ui.onNodeWithTag("release-unread")
        shortcut.assertIsDisplayed()
        capture("release-unread")
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        settings()
        shortcut.assertIsDisplayed().performClick()
        ui.onNodeWithTag("release-version").assertIsDisplayed()
        ui.activityRule.scenario.recreate()
        ui.onNodeWithTag("release-version").assertIsDisplayed()
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        shortcut.assertDoesNotExist()
        ui.onNodeWithTag("settings-release").performScrollTo().assertIsDisplayed()
        capture("release-about")
    }

    /** Start a new process on the profile from onlyOpeningTheNotesClearsTheSettingsShortcut. */
    @Test fun aReadReleaseRemainsSearchableAfterRestart() {
        assumeTrue(options.getString("read") == "yes")
        settings()
        ui.onNodeWithTag("release-unread").assertDoesNotExist()
        val term = if (context.resources.configuration.locales[0].language == "tr") "sürüm" else "version"
        val query = ui.onNode(hasSetTextAction())
        query.performTextReplacement(term)
        ui.onNodeWithTag("settings-release").assertIsDisplayed().performClick()
        ui.onNodeWithTag("release-github").performScrollTo().assertIsDisplayed()
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        query.assertTextContains(term)
        capture("release-search")
        query.performTextReplacement("GitHub")
        ui.onNodeWithTag("settings-release").assertIsDisplayed()
        ui.onNodeWithTag("release-unread").assertDoesNotExist()
    }

    /** Continue on the isolated Direct computer used in the two draft recovery tests. */
    @Test fun theUpdatedAppReturnsToTheOriginalTerminalBeforeAndAfterReadingNotes() {
        val marker = File(context.cacheDir, "test-cold")
        assumeTrue(BuildConfig.DEBUG && options.getString("upgrade") == "yes" &&
            Build.FINGERPRINT.contains("sdk_gphone") && marker.isFile)
        val original = marker.readText().toInt()
        waitFor("lab session restored without a prompt") {
            fleet.saved.size == 1 && fleet.panel == null && fleet.selected?.profile?.name == "Moonship Lab" &&
                host.profile.directOnly && host.selected == original && host.selectedSession?.view?.inputEnabled == true
        }
        val terminal = ui.runOnUiThread { session.also { it.draft = "check the release" } }
        computerTools()
        ui.onNodeWithText(context.getString(R.string.settings)).performScrollTo().performClick()
        ui.onNodeWithTag("release-unread").assertIsDisplayed().performClick()
        ui.onNodeWithTag("release-version").assertIsDisplayed()
        capture("updated-release")
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        ui.onNodeWithTag("release-unread").assertDoesNotExist()
        ui.onNodeWithContentDescription(context.getString(R.string.back)).performClick()
        waitFor("same live terminal and draft") {
            fleet.panel == null && host.selectedSession === terminal && terminal.view?.inputEnabled == true &&
                terminal.draft == "check the release" && "check the release" !in terminal.screen?.text.orEmpty()
        }
    }
}
