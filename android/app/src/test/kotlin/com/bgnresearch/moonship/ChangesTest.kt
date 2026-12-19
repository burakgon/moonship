package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ShipStatus
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The heading over a workspace's commits in Changes. */
class ChangesTest {
    private fun status(branch: String, base: String, baseFrom: String = "") = ShipStatus("w", branch, "abc", base, 0, 0, 0, true,
        1, false, "", "", "", false, true, null, "none", "", baseFrom = baseFrom)

    /** Where the base the computer names is the branch itself, or there is none, the heading says the count alone. */
    @Test fun commitsOnTheirOwnBaseAreCountedAlone() {
        // A repository Moonship did not start a workspace in: the computer sends "base":"main" on main, no baseFrom.
        assertNull(commitsSince(status("main", "main")))
        assertNull(commitsSince(status("main", "")))
        assertNull(commitsSince(null))
        assertEquals("main", commitsSince(status("ms/flaky-test", "main", "origin/main")))
        assertEquals("main", commitsSince(status("ms/flaky-test", "main")))
        fun plural(language: String, name: String) = Regex("<plurals name=\"$name\">(.*?)</plurals>", RegexOption.DOT_MATCHES_ALL)
            .find(File("src/main/res/values$language/shipping.xml").readText())!!.groupValues[1]
            .let { items -> Regex("<item quantity=\"(\\w+)\">([^<]*)</item>").findAll(items).associate { it.groupValues[1] to it.groupValues[2] } }
        assertEquals(mapOf("one" to "%1\$d commit", "other" to "%1\$d commits"), plural("", "ship_commits_alone"))
        assertEquals(mapOf("one" to "%1\$d commit", "other" to "%1\$d commit"), plural("-tr", "ship_commits_alone"))
    }
}
