package com.bgnresearch.moonship

import androidx.compose.ui.test.performTextReplacement
import org.junit.Test

/** Changes in its states, as a branch goes from changed files to its pull request, and what it asks and tells on the way. Run with
 * `sample`, `twob` and `ship=yes`. */
internal class TourChanges : SceneTour() {
    /** Changes of the workspace [name], from the session's own menu. */
    private fun changesOf(name: String, read: (ChangesBook) -> Boolean = { it.ship?.step != null }): ChangesBook {
        open(name)
        waitFor("its Git state", 20_000) { host.ships.answers[host.projects.active!!.id] != null }
        press("workspace-changes")
        return changes(done = read)
    }

    private fun ChangesBook.over() = waitFor("the step is over", 40_000) { step == null && doing == null }

    /** The pages of a part go, and its session is in front again. */
    private fun leave() {
        hide()
        main { fleet.reset() }
        ui.waitForIdle()
    }

    @Test fun tour() {
        begin()
        part("files") {
            val book = changesOf("Draw only the rows that changed")
            shot("changes", 900)
            tap("changes-more")
            shot("changes-menu", 500)
            back()
            settle(10)
            tap("next-step")
            wait("commit-field")
            node("commit-field").performTextReplacement("Draw only the rows that changed")
            write("commit-field")
            shot("changes-message", 500)
            hide()
            shot("changes-message-low", 500)
            tap("commit-cancel")
            gone("commit-field")
            hold("change-NOTES.md")
            wait("discard-NOTES.md")
            shot("changes-held", 500)
            tap("discard-NOTES.md")
            wait("git-confirm")
            shot("changes-discard", 500)
            tap("git-confirm")
            wait("changes-undo")
            shot("changes-discarded", 500)
            tap("changes-undo")
            waitFor("it is there again", 30_000) { book.files.any { it.path == "NOTES.md" } && book.step == null }
            leave()
        }
        part("push") {
            val book = changesOf("Push the list")
            shot("changes-unpushed", 900)
            settle(10)
            tap("next-step")
            waitFor("it goes, or asks first", 20_000) { book.question != null || book.step != null || book.ship?.ahead == 0 }
            if (exists("git-confirm")) {
                shot("changes-push", 500)
                tap("git-confirm")
            }
            book.over()
            waitFor("it is there", 30_000) { book.ship?.ahead == 0 }
            shot("changes-pushed", 900)
            leave()
        }
        part("behind") {
            changesOf("Pull the moons")
            shot("changes-behind", 900)
            leave()
        }
        part("conflict") {
            val book = changesOf("Resolve the conflicts") { it.ship?.paused != null }
            shot("changes-conflict", 900)
            tap("changes-more")
            shot("changes-conflict-menu", 500)
            back()
            val torn = ui.runOnUiThread { checkNotNull(book.ship?.paused).unresolved.first() }
            val how = ui.runOnUiThread { Conflict.takes(checkNotNull(book.ship?.paused), torn, checkNotNull(book.ship).branch).first().how }
            tap("settle-$how-$torn")
            waitFor("it is settled", 20_000) { book.ship?.paused?.unresolved?.isEmpty() == true && book.settling.isEmpty() }
            shot("changes-settled", 700)
            leave()
        }
        part("request") {
            changesOf("atlas") { it.ship?.pr != null }
            shot("changes-request", 900)
            tap("changes-switch")
            wait("branches-list")
            shot("changes-branches", 700)
            node("branch-search").performTextReplacement("limits/two")
            wait("branch-new")
            write("branch-search")
            shot("changes-branch-new", 500)
            leave()
        }
        part("hook") {
            changesOf("format")
            settle(10)
            tap("next-step")
            wait("commit-field")
            node("commit-field").performTextReplacement("Draw only the rows that changed")
            tap("commit-send")
            wait("changes-refused")
            shot("changes-refused", 500)
            tap("changes-output")
            wait("hook-output")
            shot("changes-hook", 700)
            leave()
        }
        part("programs") {
            changesOf("guarded")
            shot("changes-programs", 900)
            leave()
        }
        part("nothing") {
            changesOf("ingest") { it.ship != null }
            shot("changes-nothing", 900)
            leave()
        }
        part("bare") {
            changesOf("notes") { it.ship != null }
            shot("changes-bare", 900)
            leave()
        }
        part("away") {
            val book = changesOf("Draw only the rows that changed")
            settle(10)
            tap("next-step")
            wait("commit-field")
            node("commit-field").performTextReplacement("Draw only the rows that changed")
            hide()
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            settle(40)
            shot("changes-away", 900)
            main { host.start() }
            waitFor("back", 30_000) { host.interactive && book.ready }
            main { book.stopWriting() }
            leave()
        }
    }

    /** The pull request's form, of a branch that is on GitHub and has none yet: run with `sample gh=pr`. */
    @Test fun request() {
        begin()
        remoteFiles { it.upload(byteArrayOf(1), "no-pr", it.list().path) }
        part("form") {
            val book = changesOf("atlas") { it.ship?.step == "open" }
            settle(10)
            tap("next-step")
            waitFor("its form", 30_000) { book.proposing && book.step == null }
            wait("pull-title")
            shot("changes-form", 900)
            hide()
            scroll("pull-draft")
            shot("changes-form-end", 500)
            leave()
        }
    }
}
