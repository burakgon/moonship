package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.RepositoryLook
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

/** The headings of the repositories in Changes by themselves, on the narrowest phone. No computer and no sign-in is needed. */
internal class RepositoryPiecesTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    /** What is done in one, what it waits for and its branch stand under its name there, and each is whole. With `capture=yes` it leaves a picture of each look. */
    @Test fun whatStandsUnderANameIsWholeWithTheLargestWords() {
        val settings = Preferences(ui.activity)
        var shown by mutableStateOf("light" to "en")
        val look = RepositoryLook("ms/fix-the-sign-in-page", files = 3, added = 42, removed = 7)
        ui.setContent {
            MoonTheme(settings) { key(shown) { InWindow(360.dp, 1_100.dp, 2f, shown.second) { Column(Modifier.fillMaxSize().background(ink.base)) {
                Heading(look, Say.of(R.string.changes_opening))
                Heading(look.copy(paused = "cherry-pick"))
                Heading(look.copy(ahead = 2), branch = look.branch)
                Heading(look.copy(waits = true))
            } } } }
        }
        for (theme in listOf("light", "dark")) for (language in listOf("en", "tr")) {
            ui.runOnUiThread {
                settings.selectTheme(theme)
                shown = theme to language
            }
            ui.waitForIdle()
            shot("$theme-$language")
            ui.onAllNodesWithText("server", useUnmergedTree = true).assertCountEquals(4)
            assertEquals("$theme $language", emptyList<String>(), ui.cutIn("window") + ui.brokenIn("window"))
        }
    }

    @Composable
    private fun Heading(look: RepositoryLook, doing: Say? = null, branch: String? = null) =
        RepositoryHeading("server", look, gone = false, there = true, chosen = false, changed = true, open = false, branch, doing) {}

    private fun shot(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        val image = ui.picture()
        File(ui.activity.cacheDir, "test-repository-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        image.recycle()
    }
}
