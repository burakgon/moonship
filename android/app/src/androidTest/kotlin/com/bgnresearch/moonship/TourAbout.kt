package com.bgnresearch.moonship

import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import org.junit.Test

/** About as it stands on a size of window: over the session, or in the column beside it where there is one, with the pages under it and the ways
 * that lead there. Run with the sample work, `sample twob`. */
internal class TourAbout : Tour() {
    private fun seen(tag: String) = ui.waitUntil(12_000) { exists(tag) }

    /** The conversation in which everything of About is known: it works, with two that go on by themselves and a list of what is to do. */
    private fun about(): ChatRoom {
        val room = chat(WORKS)
        waitFor("a turn at work", 30_000) { room.items.any { it.id == "i18" } }
        choose("chat-status")
        seen("about-list")
        settle()
        return room
    }

    private fun down(list: String, tag: String) {
        node(list).performScrollToNode(hasTestTag(tag))
        settle()
    }

    @Test fun tour() {
        begin()
        part("top") {
            about()
            shot("about", 900)
            if (exists("about-more")) {
                tap("about-more")
                shot("about-menu", 350)
                back()
            }
            down("about-list", "chat-shows")
            tap("chat-shows")
            shot("about-shows", 350)
            back()
            down("about-list", "about-changes")
            shot("about-end")
        }
        part("agent") {
            about()
            tap("about-agent")
            seen("about-version")
            shot("about-agent", 500)
            down("about-agent-rows", "chat-continue")
            shot("about-agent-end")
            tap("chat-continue")
            seen("continue-list")
            shot("about-continue", 500)
        }
        part("context") {
            about()
            tap("about-context")
            seen("about-fullness")
            shot("about-context", 500)
            down("about-context-rows", "panel-compact")
            shot("about-context-end")
        }
        part("servers") {
            about()
            down("about-list", "about-mcp")
            tap("about-mcp")
            seen("mcp-orbit-docs")
            shot("about-servers", 500)
            tap("mcp-orbit-docs")
            settle()
            shot("about-servers-tools", 400)
        }
        part("ways") {
            chat(WORKS)
            seen("chat-going")
            tap("chat-going")
            seen("about-list")
            shot("about-going", 700)
            if (exists("about-back")) tap("about-back")
            write("chat-field")
            node("chat-field").performTextInput("/todos")
            seen("suggest-/todos")
            tap("suggest-/todos")
            seen("panel-todos")
            shot("about-todos", 700)
        }
        part("changes") {
            about()
            down("about-list", "about-changes")
            tap("about-changes")
            shot("about-review", 1_500)
        }
        part("offline") {
            val room = about()
            main { host.disconnect() }
            waitFor("no connection", 15_000) { !room.connected }
            // It is said once it has lasted for a moment, by the clock of the test.
            settle(16)
            seen("about-net")
            shot("about-offline")
            tap("about-context")
            settle(16)
            seen("about-net")
            shot("about-context-offline")
            // As its own Connect does, which takes nobody from the page.
            main { room.host.start() }
            waitFor("it is there again", 40_000) { room.ready }
            seen("about-fullness")
            shot("about-context-again", 700)
        }
    }

    private companion object {
        const val WORKS = "Measure the hidden panes"
    }
}
