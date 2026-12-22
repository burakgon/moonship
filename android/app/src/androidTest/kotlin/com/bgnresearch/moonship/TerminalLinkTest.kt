package com.bgnresearch.moonship

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.hasText
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is asked when a link in a Terminal is pressed. Nothing is opened here on the computer the test runs against: that is its owner's. Run
 * with the sample work, `sample twob`. */
internal class TerminalLinkTest : ShellTour() {
    private fun press(owner: Session, link: String) {
        main { checkNotNull(owner.view).callbacks.onLink(link) }
        wait("link")
        // It takes no press, and no Back, before it has stood there for a moment.
        Thread.sleep(500)
        ui.waitForIdle()
    }

    private fun says(words: String) = ui.onAllNodes(hasText(words), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    @Test fun aLinkThatIsOnlyLookedAtLeavesNothingBehind() {
        val owner = shell()
        val link = "https://example.invalid/docs/a?b=c"
        press(owner, link)
        assertTrue(says("example.invalid/docs/a?b=c"))
        for (tag in listOf("web-in-app", "link-here", "link-copy")) {
            node(tag).assertIsDisplayed()
            node(tag).assertIsEnabled()
        }
        ui.pressOnceSettled("link-cancel")
        gone("link")
        assertTrue("it is not among the pages that were read", ui.runOnUiThread { host.browser.recent.isEmpty() })
        assertNull(ui.runOnUiThread { fleet.panel })
        press(owner, link)
        ui.pressOnceSettled("link-copy")
        gone("link")
        // Whole, as it was in the Terminal.
        assertEquals(link, ui.runOnUiThread { ui.activity.pasted() })
        waitFor("the program has the keys again") { owner.view?.isFocused == true }
    }

    @Test fun whereALinkCanBeOpenedIsWhatIsAsked() {
        val owner = shell()
        // A page of the computer's own is not on the phone.
        press(owner, "http://localhost:5173/bench")
        assertTrue(says("localhost:5173/bench"))
        assertTrue(exists("web-in-app"))
        assertFalse(exists("link-here"))
        ui.pressOnceSettled("link-cancel")
        gone("link")
        // What would open another app says its whole address and is only copied.
        press(owner, "vscode://file/etc/hosts")
        assertTrue(says("vscode://file/etc/hosts"))
        for (tag in listOf("web-in-app", "link-here", "web-on-computer")) assertFalse(tag, exists(tag))
        node("link-copy").assertIsDisplayed()
        ui.pressOnceSettled("link-cancel")
        gone("link")
        // One that is too long for a title stands whole under the place it leads to.
        val long = "example.invalid/" + "a-long-way/".repeat(12) + "end"
        press(owner, "https://$long")
        assertTrue(says("example.invalid"))
        assertTrue(ui.onAllNodes(hasText("a-long-way/end", substring = true), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty())
        node("link-copy").assertIsDisplayed()
        back()
        gone("link")
    }
}
