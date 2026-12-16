package com.bgnresearch.moonship

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.os.Build
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.*
import kotlinx.coroutines.CompletableDeferred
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
        ui.onNodeWithTag("release-return").performScrollTo().assertIsDisplayed()
        ui.onNodeWithTag("release-preview").performScrollTo().assertIsDisplayed()
        ui.onNodeWithTag("previous-release").performScrollTo().assertIsDisplayed()
            .assertTextContains("0.15.8-dev (6)", substring = true)
        ui.onNodeWithTag("release-paste").performScrollTo().assertIsDisplayed()
        ui.onNodeWithText("0.15.6-dev (5)", substring = true).performScrollTo().assertIsDisplayed()
        ui.onNodeWithText("0.15.5-dev (4)", substring = true).performScrollTo().assertIsDisplayed()
        ui.onNodeWithTag("release-since").performScrollTo().assertTextContains("0.14.0", substring = true)
        for (name in listOf("projects", "tasks", "bots", "host")) {
            ui.onNodeWithTag("release-$name").performScrollTo().assertIsDisplayed()
        }
        capture("release-projects")
        ui.onNodeWithTag("earlier-release").performScrollTo().assertIsDisplayed()
            .assertTextContains("0.15.2-dev (3)", substring = true)
        ui.onNodeWithTag("release-workspace").performScrollTo().assertIsDisplayed()
        capture("previous-release")
    }

    @Test fun openingHistoryDoesNotFetchAndOnlyExplicitRetryLoadsAnotherPreview() {
        settings()
        val waiting = CompletableDeferred<PublicRelease?>()
        val example = "## 0.15.7 · 2026-12-16\n### Preview\n- Example release text."
        var requests = 0
        ui.runOnUiThread {
            val source = fleet
            ui.activity.setContent {
                MoonTheme(source.settings) {
                    CompositionLocalProvider(LocalFleet provides source) {
                        Box(Modifier.safeDrawingPadding()) {
                            ReleaseNotes(load = {
                                if (++requests == 1) waiting.await()
                                else PublicRelease.parse("0.15.7", example.encodeToByteArray())
                            }) {}
                        }
                    }
                }
            }
        }
        ui.onNodeWithTag("release-version").assertIsDisplayed()
        assertEquals(0, requests)
        click("release-preview")
        ui.onNodeWithTag("preview-loading").assertIsDisplayed()
        capture("preview-loading")
        assertEquals(1, requests)
        waiting.complete(null)
        ui.waitUntil(4_000) { ui.onAllNodesWithTag("preview-retry").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithTag("release-github").performScrollTo().assertIsDisplayed()
        capture("preview-retry")
        assertEquals(1, requests)
        click("preview-retry")
        ui.onNodeWithTag("preview-version").assertTextContains("0.15.7", substring = true)
        ui.onNodeWithText("Example release text.").performScrollTo().assertIsDisplayed()
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        ui.onNodeWithTag("release-version").assertIsDisplayed()
        assertEquals(2, requests)
    }

    /** Public, anonymous network check. Supply the exact published version only when requested. */
    @Test fun previewThePublishedReleaseThenReturnToInstalledNotes() {
        val expected = options.getString("publicRelease").orEmpty()
        assumeTrue(PublicRelease.validVersion(expected))
        settings()
        click("settings-release")
        ui.onNodeWithTag("preview-version").assertDoesNotExist()
        click("release-preview")
        ui.waitUntil(16_000) {
            ui.onAllNodes(hasTestTag("preview-version") or hasTestTag("preview-retry"))
                .fetchSemanticsNodes().isNotEmpty()
        }
        capture("public")
        ui.onNodeWithTag("preview-version").assertIsDisplayed().assertTextContains(expected, substring = true)
        ui.onNodeWithTag("preview-comparison").performScrollTo().assertIsDisplayed()
        ui.onNodeWithTag("release-github").performScrollTo().assertIsDisplayed()
        options.getString("heading")?.let { heading ->
            ui.onNodeWithText(heading).performScrollTo().assertIsDisplayed()
            capture("public-heading")
        }
        ui.runOnUiThread { ui.activity.onBackPressedDispatcher.onBackPressed() }
        ui.onNodeWithTag("release-version").assertIsDisplayed()
        capture("public-return")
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
