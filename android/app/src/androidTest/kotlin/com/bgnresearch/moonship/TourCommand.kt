package com.bgnresearch.moonship

import androidx.compose.ui.test.performTextReplacement
import com.bgnresearch.moonship.bridge.Request
import org.junit.Test

/** What takes the place of a Terminal's keys for a while, and what is asked over it: a command that is written, the words that are looked for,
 * a long text that is pasted, and a link that was pressed. Run with the sample work, `sample twob`. */
internal class TourCommand : Tour() {
    private val lines = "git add mobile/App\ngit commit -m \"Fold the field's row\"\ngit push\ncargo test -p orbit-list rows\ncargo bench --bench draw"

    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private val owner get() = ui.runOnUiThread { session }

    /** A shell of its own with something to read and to find in it. */
    private fun work() {
        openTerminal()
        main { host.perform(Request.rename(session.id, "Build")) }
        submit("PS1='orbit % '; clear; seq -f 'step %g draws the rows of the list' 1 120; seq -f 'line %g' 1 60; echo 'The 24 tests of the rows pass'")
        Thread.sleep(900)
    }

    private fun up() {
        ui.waitUntil(8_000) { ime() > 0 }
        Thread.sleep(700)
    }

    private fun write(words: String, name: String) {
        node("draft").performTextReplacement(words)
        shot(name, 400)
    }

    private fun look(words: String, name: String) {
        node("terminal-find-field").performTextReplacement(words)
        // It looks a moment after the last letter, by the clock of the test.
        settle()
        shot(name, 900)
    }

    @Test fun tour() {
        begin()
        part("write") {
            work()
            tap("terminal-attach")
            wait("compose")
            tap("compose")
            wait("draft")
            up()
            shot("write-empty")
            write("cargo test -p orbit-list rows", "write-line")
            write(lines, "write-lines")
            write("$lines\nmake\nmake install\nmake clean", "write-many")
            write("rm -rf \u202Ebuild", "write-hidden")
            hide()
            shot("write-hidden-away", 500)
            write(lines, "write-lines-away")
            main { owner.view?.scrollRows(-60) }
            shot("write-history", 600)
        }
        part("write-full") {
            work()
            main { host.full(); owner.compose(lines) }
            wait("draft")
            shot("write-full", 600)
            tap("compose-close")
            shot("write-full-closed", 400)
        }
        part("write-offline") {
            work()
            main { owner.compose("cargo test -p orbit-list rows"); host.disconnect() }
            wait("draft")
            shot("write-offline", 900)
            main { host.start() }
            waitFor("the connection", 30_000) { host.interactive && session.view?.inputEnabled == true }
        }
        part("find") {
            work()
            main { owner.openFind() }
            wait("terminal-find-field")
            up()
            shot("find-empty")
            look("rows", "find-first")
            tap("terminal-find-previous")
            shot("find-before", 900)
            look("rows of nothing", "find-none")
            look("rows", "find-again")
            repeat(3) { tap("terminal-find-previous"); Thread.sleep(500) }
            hide()
            shot("find-away", 600)
            tap("terminal-find-done")
            shot("find-after", 600)
        }
        part("find-full") {
            work()
            main { host.full(); owner.openFind() }
            wait("terminal-find-field")
            up()
            look("rows", "find-full-keyboard")
            hide()
            shot("find-full", 600)
        }
        part("paste") {
            work()
            main { ui.activity.copy("git add .\r\ngit push\r\n") }
            menu("terminal-attach", "paste-menu")
            tap("terminal-attach")
            wait("terminal-paste")
            tap("terminal-paste")
            wait("draft")
            shot("paste-lines", 500)
            tap("compose-close")
            main { owner.view?.callbacks?.onPaste("$lines\n".repeat(200)) }
            wait("paste-question")
            shot("paste-question", 600)
            tap("paste-cancel")
        }
        part("link") {
            work()
            for ((name, link) in listOf("link-page" to "https://example.invalid/orbit/pull/214", "link-own" to "http://localhost:5173/bench",
                "link-other" to "vscode://file/Users/dev/orbit/src/list/mod.rs", "link-long" to "https://example.invalid/" + "orbit/runs/".repeat(12) + "214")) {
                main { owner.view?.callbacks?.onLink(link) }
                wait("link")
                shot(name, 600)
                back()
            }
        }
    }
}
