package com.bgnresearch.moonship

import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import org.junit.Assume.assumeTrue
import org.junit.Test

/** The page of new work as it looks: with what is open in its project and without, over the keyboard, each of its choices open, with files and many words, sent, refused,
 * away, and where a plan is used up. Run with the sample work and two profiles of Claude Code, `sample profiles=yes`; [conversations] with `sample talks=yes claude=chat`. */
internal class TourNewWork : Tour() {
    private val here by lazy { ui.runOnUiThread<Computer> { fleet.saved.first() } }
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun go(vararg tags: String) {
        for (tag in tags) {
            wait(tag)
            scroll(tag)
            tap(tag)
        }
        ui.waitForIdle()
    }

    private fun projects() = ui.runOnUiThread { here.projects.listing.primaries() }
    private fun page(project: WorkspaceInfo): StartDraft {
        main { fleet.openProject(here, project) }
        if (project.git) waitFor("its branches", 30_000) { (fleet.panel as? NewWork)?.branches?.naming != null }
        wait("new-workspace-task")
        return ui.runOnUiThread { fleet.newWork!!.draft }
    }

    @Test fun tour() {
        assumeTrue(options.getString("profiles") == "yes")
        begin()
        waitFor("its projects", 20_000) { here.projects.known && here.agentProfiles != null }
        val project = projects().first { it.git && it.folder == it.root }
        part("page") {
            val draft = page(project)
            waitFor("each plan read", 40_000) { here.plans.keys.containsAll(listOf("claude", "claude@work", "codex")) }
            shot("work", 700)
            node("new-workspace-task").performTextInput("Measure how long the hidden panes are drawn")
            write("new-workspace-task")
            shot("work-keyboard", 500)
            hide()
            go("new-workspace-branch")
            shot("work-branch", 500)
            go("new-workspace-branch")
            wait("branch-rows")
            shot("work-branches", 600)
            back()
            go("new-workspace-agent")
            shot("work-agents", 500)
            back()
            main { draft.choose("claude@work") }
            shot("work-signed-out", 700)
            main { draft.choose("codex") }
            shot("work-used-up", 700)
            main { draft.choose("") }
            shot("work-terminal", 500)
            node("new-workspace-task").performTextReplacement("")
            shot("work-name", 400)
        }
        part("files") {
            val draft = page(project)
            main {
                draft.choose("claude")
                for (name in listOf("frames.txt", "A long name of a file that nobody would ever read whole.txt")) {
                    val file = File(draft.folder.apply { mkdirs() }, name).apply { writeText("16 ms") }
                    draft.take(name, {}) { ChatFile(name, "text/plain", file.length(), file) }
                }
            }
            node("new-workspace-task").performTextInput("Make the retry test wait for the server instead of sleeping, and say in the log how long it waited. ".repeat(4))
            shot("work-files", 500)
            write("new-workspace-task")
            shot("work-files-keyboard", 500)
            hide()
            main { fleet.back(); fleet.app.starts.end(draft) }
        }
        part("refused") {
            val draft = page(project)
            node("new-workspace-task").performTextInput("Say why the frames drop")
            main { draft.choose("claude"); draft.place = StartPlace.From("a branch nobody has") }
            hide()
            tap("start-workspace")
            wait("new-workspace-problem")
            shot("work-refused", 500)
            main { fleet.giveUp(fleet.starts.single()); draft.choose(folder = false) }
            tap("start-workspace")
            shot("work-sent", 60)
            waitFor("its chat", 60_000) { fleet.panel == null && here.selected?.let(here::chat) != null }
            shot("work-started", 1_500)
        }
        part("row") {
            val row = ui.runOnUiThread { here.projects.listing.workspaces.first { it.root == project.root && it.folder != it.root } }
            main { fleet.openFolder(here, row) }
            wait("new-workspace-work")
            shot("work-row", 700)
        }
        part("away") {
            main { here.disconnect() }
            waitFor("that it is away") { !here.interactive }
            main { fleet.openProject(here, project); fleet.newWork!!.reaches = false }
            wait("new-workspace-task")
            shot("work-away", 700)
            main { fleet.connect(here) }
            waitFor("the computer again", 30_000) { here.interactive }
        }
        part("nowhere") {
            main { fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true) }
            waitFor("a second computer") { fleet.saved.size == 2 }
            main { fleet.newWork(fleet.saved.last()) }
            shot("work-other", 900)
        }
    }

    @Test fun conversations() {
        assumeTrue(options.getString("talks") == "yes")
        begin()
        waitFor("the computer tells of conversations", 20_000) { here.conversations.able }
        part("rows") {
            page(projects().first { it.git && it.folder == it.root })
            waitFor("its conversations", 40_000) { here.conversations.rows != null && !here.conversations.reading }
            shot("work-rows", 900)
            write("new-workspace-task")
            shot("work-rows-keyboard", 500)
        }
    }
}
