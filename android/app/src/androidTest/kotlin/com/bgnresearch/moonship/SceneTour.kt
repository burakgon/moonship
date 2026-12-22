package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.centerY
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTouchInput
import com.bgnresearch.moonship.bridge.Endpoint

/** A walk through what is made of the agents of `scene=yes`: each of them is found by what its tab is called, each workspace by its name. */
internal abstract class SceneTour : Tour() {
    /** Signs in, and waits until every agent has told how it goes. */
    protected fun scene() {
        begin(workspaces = 5)
        waitFor("the agents of the scene", 60_000) {
            host.sessions.values.count { it.facts.app.isNotEmpty() && it.facts.status.isNotEmpty() } >= 11 && host.sessions.values.any { it.facts.exitStatus != null }
        }
        Thread.sleep(1_500)
    }

    protected fun terminal(title: String): Int = ui.runOnUiThread { host.sessions.values.first { it.facts.title == title }.id }
    protected fun workspace(name: String): String = ui.runOnUiThread {
        host.projects.listing.workspaces.first { it.name == name || it.folder.endsWith("/$name") && it.folder == it.root }.id
    }

    /** A second computer, which nothing answers for. Its id; `host` stands for neither of the two until one is open. */
    protected fun studio(): String {
        main { fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true) }
        waitFor("a second computer") { fleet.saved.size == 2 }
        return ui.runOnUiThread { fleet.saved.last().id }
    }

    protected fun words(id: Int, vararg values: Any): String = context.getString(id, *values)
    protected fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    protected fun gone(tag: String) = ui.waitUntil(12_000) { !exists(tag) }
    protected fun waitForWords(text: String) = ui.waitUntil(12_000) { ui.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty() }

    /** Where something stands, also where it has gone over the list's edge. */
    protected fun place(tag: String): Offset = node(tag).fetchSemanticsNode().positionInRoot

    /** What TalkBack hears of a row. */
    protected fun told(tag: String): String = node(tag).fetchSemanticsNode().config.getOrNull(SemanticsProperties.ContentDescription).orEmpty().joinToString()

    /** Brings a row of [list] into sight. */
    protected fun see(tag: String, list: String) {
        node(list).performScrollToNode(hasTestTag(tag))
        ui.waitForIdle()
    }

    /** Moves a row by a part of its width and leaves the finger on it: more than 0 is toward its end. */
    protected fun drag(tag: String, by: Float) = node(tag).performTouchInput {
        down(Offset(width * if (by > 0) .2f else .8f, centerY))
        repeat(8) { moveBy(Offset(width * by / 8, 0f), 20) }
    }

    protected fun lift(tag: String) = node(tag).performTouchInput { advanceEventTime(200); up() }
}
