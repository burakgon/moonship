package com.bgnresearch.moonship

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.junit.Test

/** A project with several repositories as the phone shows it: Changes and what it asks, the files, the pull requests, the list, new work in it and what goes with one.
 * Run with `several=yes`. */
internal class TourRepositories : SceneTour() {
    /** Changes of the workspace [name], a page or the column beside it, once all its repositories were looked at. */
    private fun changesOf(name: String): Repositories {
        open(name)
        waitFor("its repositories", 20_000) { host.ships.looksOf(host.projects.active!!).isNotEmpty() }
        press("workspace-changes")
        val several = ui.runOnUiThread { checkNotNull(host.ships.repositories(host.projects.active!!.id)) }
        waitFor("Changes", 20_000) { several.shown }
        wait("changes-list")
        settle(14)
        return several
    }
    private fun leave() {
        hide()
        main { fleet.reset() }
        ui.waitForIdle()
    }
    /** The page of new work in the project [name], once the computer told where it can start. */
    private fun workIn(name: String): StartDraft {
        val project = ui.runOnUiThread<WorkspaceInfo> { host.projects.listing.primaries().first { it.project == name } }
        main { fleet.openProject(host, project) }
        waitFor("where it can start", 30_000) { (fleet.panel as? NewWork)?.branches?.let { it.root == project.root && it.naming != null } == true }
        wait("new-workspace-task")
        return ui.runOnUiThread { fleet.newWork!!.draft }
    }
    /** A yes to the folders that the agent of [room] asks about: the first press on a card that is longer than the window shows its end. */
    private fun trust(room: ChatRoom) {
        waitFor("the question", 60_000) { room.asking != null }
        settle(14)
        val allow = "allow-main-" + ui.runOnUiThread { checkNotNull(room.asking).id }
        tap(allow)
        settle(14)
        if (ui.runOnUiThread<Boolean> { room.asking != null } && exists(allow)) tap(allow)
        waitFor("a yes", 30_000) { room.asking == null }
    }
    private fun choose(name: String) {
        see("changes-repository-$name", "changes-list")
        tap("changes-repository-$name")
        settle(14)
    }

    @Test fun tour() {
        begin(workspaces = 5)
        part("changes") {
            val several = changesOf("Keep the login")
            shot("repos-changes", 900)
            tap("changes-more")
            shot("repos-menu", 500)
            back()
            settle(14)
            choose("server")
            shot("repos-second", 700)
            tap("next-step")
            wait("commit-field")
            node("commit-field").performTextReplacement("Give back a hundred rows")
            shot("repos-message", 700)
            hide()
            shot("repos-message-low", 500)
            tap("commit-cancel")
            gone("commit-field")
            settle(14)
            tap("changes-more")
            tap("commit-together")
            waitFor("the field for both", 20_000) { several.field != null && several.ready }
            wait("commit-field")
            shot("repos-both", 700)
            hide()
            shot("repos-both-low", 500)
            main { several.stopWriting() }
            settle(14)
            see("change-web:src/app/session.ts", "changes-list")
            tap("change-web:src/app/session.ts")
            waitFor("its diff", 20_000) { (fleet.panel as? ReviewPage)?.detail != null }
            shot("repos-diff", 900)
            leave()
        }
        part("notes") {
            changesOf("Keep the login")
            for ((path, line, says) in listOf(Triple("web:src/app/session.ts", "lasts", "Say in the settings how long it lasts."), Triple("server:src/db.py", "limit", "A hundred is not enough for the report."))) {
                see("change-$path", "changes-list")
                tap("change-$path")
                waitFor("its diff", 20_000) { (fleet.panel as? ReviewPage)?.detail != null }
                tap("diff-line-${ui.runOnUiThread { checkNotNull((fleet.panel as ReviewPage).detail).patch.lines.first { line in it.text && it.after != null }.index }}")
                wait("add-note")
                tap("add-note")
                wait("review-message")
                node("review-message").performTextReplacement(says)
                if (path.startsWith("server")) shot("repos-note", 700)
                // In the largest text it lies behind the keyboard until the page goes on.
                scroll("review-save")
                tap("review-save")
                gone("review-message")
                back()
                wait("changes-list")
                settle(14)
            }
            tap("changes-more")
            tap("review-notes")
            wait("notes-in-server")
            shot("repos-notes", 700)
            leave()
        }
        part("folder") {
            changesOf("acme")
            shot("repos-folder", 900)
            see("changes-more-repositories", "changes-list")
            shot("repos-folder-end", 500)
            tap("changes-more-repositories")
            settle(10)
            shot("repos-folder-all", 500)
            leave()
        }
        part("gone") {
            changesOf("app")
            shot("repos-gone", 900)
            leave()
        }
        part("requests") {
            changesOf("Sign in once")
            waitFor("what GitHub says", 30_000) { host.ships.repositories(host.projects.active!!.id)?.looks?.values?.count { it.pull != null } == 2 }
            shot("repos-requests", 1_200)
            tap("changes-pr")
            waitFor("its page", 30_000) { (fleet.panel as? PullPage)?.pull != null }
            shot("repos-request", 1_200)
            tap("pull-beside-server #8")
            waitFor("the page of the one it goes with", 30_000) { (fleet.panel as? PullPage)?.pull?.optInt("number") == 8 }
            shot("repos-request-second", 1_200)
            leave()
        }
        part("column") {
            changesOf("Sign in once")
            // Only a wide window has it.
            if (!exists("side-panel")) return@part
            tap("panel-pull")
            shot("repos-column-request", 1_500)
            open("Keep the login")
            tap("panel-files")
            // The one chosen in Changes is open.
            for (name in listOf("web", "server")) {
                wait("context-repository-$name")
                val state = node("context-repository-$name").fetchSemanticsNode().config[SemanticsProperties.StateDescription]
                if (state == context.getString(R.string.desktop_collapsed)) tap("context-repository-$name")
            }
            shot("repos-column-files", 1_200)
            leave()
        }
        part("files") {
            open("Keep the login")
            main { fleet.open(FileBrowser(host, session)) }
            wait("file-repository-server")
            shot("repos-files", 1_200)
            tap("file-repository-server")
            shot("repos-files-second", 1_200)
            leave()
        }
        part("find") {
            open("Keep the login")
            main { fleet.open(ProjectFilesPage(session)) }
            wait("project-query")
            node("project-query").performTextReplacement("log")
            shot("repos-find", 1_500)
            leave()
        }
        part("menu") {
            open("Sign in once")
            tap("workspace-tools")
            settle(14)
            shot("repos-session-menu", 700)
            back()
        }
        part("pulls") {
            main { fleet.openRow(PullsPage(fleet)) }
            waitFor("the requests of both", 40_000) { exists("pulls-row-web #12") && exists("pulls-row-server #8") }
            shot("repos-pulls", 900)
            leave()
        }
        part("bell") {
            main { fleet.home() }
            tap(HomeTab.Inbox.tag)
            waitFor("what was told of both", 20_000) { exists("inbox-row-pull-https://github.com/acme/server/pull/8") && exists("inbox-row-pull-https://github.com/acme/web/pull/12") }
            shot("repos-bell", 900)
            tap(HomeTab.Agents.tag)
            leave()
        }
        part("list") {
            main { fleet.home() }
            shot("repos-list", 1_200)
            see("workspace-" + workspace("Sign in once"), "workspace-list")
            hold("workspace-" + workspace("Sign in once"))
            settle(14)
            shot("repos-list-menu", 700)
            back()
        }
    }

    /** A step for all of them: done in both, and stopped where the hook of the second one refuses. */
    @Test fun together() {
        begin(workspaces = 5)
        fun commits(several: Repositories, words: String) {
            tap("changes-more")
            tap("commit-together")
            waitFor("the field for both", 20_000) { several.field != null && several.ready }
            wait("commit-field")
            node("commit-field").performTextReplacement(words)
            waitFor("the button's moment is over") { several.takesPress }
            tap("commit-send")
            waitFor("it is over", 40_000) { several.round == null && several.said != null }
            settle(14)
        }
        part("done") {
            commits(changesOf("Keep the login"), "Remember who signed in")
            shot("repos-done", 900)
            tap("changes-more")
            shot("repos-done-menu", 500)
            back()
            leave()
        }
        part("refused") {
            val several = changesOf("store")
            commits(several, "Count what is on the shelf")
            shot("repos-refused", 900)
            back()
            settle(14)
            // It stands where it was written, for those that are left.
            waitFor("the message is there to be mended") { several.field != null && several.message.text == "Count what is on the shelf" }
            shot("repos-refused-after", 700)
            leave()
        }
    }

    /** A folder without Git that holds one repository: its pages are those of a project of one. */
    @Test fun alone() {
        begin(workspaces = 5)
        open("sketch")
        waitFor("what is changed there", 20_000) { host.ships.looksOf(host.projects.active!!).isNotEmpty() }
        part("changes") {
            press("workspace-changes")
            wait("changes-list")
            settle(14)
            shot("repos-alone", 900)
            see("change-src/draw.ts", "changes-list")
            tap("change-src/draw.ts")
            waitFor("its diff", 20_000) { (fleet.panel as? ReviewPage)?.detail != null }
            shot("repos-alone-diff", 900)
            leave()
        }
        part("files") {
            open("sketch")
            main { fleet.open(ProjectFilesPage(session)) }
            wait("project-query")
            node("project-query").performTextReplacement("draw")
            shot("repos-alone-find", 1_500)
            leave()
            main { fleet.open(FileBrowser(host, session)) }
            shot("repos-alone-files", 1_200)
            leave()
        }
        part("column") {
            open("sketch")
            if (!exists("changes-list")) press("workspace-changes")
            wait("changes-list")
            // Only a wide window has it.
            if (!exists("side-panel")) return@part leave()
            tap("panel-files")
            wait("context-repository-pages")
            shot("repos-alone-column", 1_200)
        }
        part("work") {
            val project = ui.runOnUiThread<WorkspaceInfo> { host.projects.listing.primaries().first { it.project == "sketch" } }
            main { fleet.openProject(host, project) }
            waitFor("where it can start", 30_000) { (fleet.panel as? NewWork)?.branches?.let { it.root == project.root && it.naming != null } == true }
            wait("new-workspace-task")
            shot("repos-alone-work", 700)
        }
    }

    /** New work with a branch in several, one more that joins, and what goes with a piece of work. */
    @Test fun work() {
        begin(workspaces = 5)
        fun press(tag: String) {
            wait(tag)
            scroll(tag)
            tap(tag)
            settle(4)
        }
        fun menuOf(name: String) {
            main { fleet.home() }
            see("workspace-" + workspace(name), "workspace-list")
            hold("workspace-" + workspace(name))
            wait("row-delete")
            settle(14)
        }
        part("page") {
            val draft = workIn("web")
            shot("repos-work", 700)
            press("new-workspace-branch")
            shot("repos-work-branch", 500)
            press("new-workspace-branch")
            wait("start-repositories")
            shot("repos-work-ticks", 600)
            press("start-from-server")
            wait("branch-next")
            shot("repos-work-branches", 600)
            press("branch-next")
            wait("start-repositories")
            shot("repos-work-ticks-next", 600)
            back()
            gone("start-repositories")
            node("new-workspace-task").performTextReplacement("Turn the pages")
            hide()
            shot("repos-work-named", 600)
            write("new-workspace-task")
            shot("repos-work-keyboard", 500)
            node("new-workspace-task").performTextInput(" @re")
            wait("suggest-../server/README.md")
            shot("repos-work-names", 500)
            hide()
            main { fleet.back(); fleet.app.starts.end(draft) }
        }
        for ((name, shown) in listOf("acme" to "folder", "app" to "lacks")) part(shown) {
            val draft = workIn(name)
            shot("repos-work-$shown", 700)
            press("new-workspace-branch")
            shot("repos-work-$shown-branch", 500)
            press("new-workspace-branch")
            wait("start-repositories")
            shot("repos-work-$shown-ticks", 600)
            back()
            main { fleet.app.starts.end(draft) }
        }
        part("from here") {
            menuOf("Show the plan")
            shot("repos-work-menu", 500)
            tap("row-from-here")
            waitFor("where it can start", 30_000) { (fleet.panel as? NewWork)?.branches?.naming != null }
            shot("repos-work-here", 700)
            press("new-workspace-branch")
            wait("start-repositories")
            shot("repos-work-here-ticks", 600)
            back()
        }
        part("join") {
            menuOf("Show the plan")
            tap("row-add-repository")
            wait("row-add-docs")
            settle(14)
            shot("repos-join-menu", 500)
            tap("row-add-docs")
            wait("list-foot")
            waitFor("that it was added", 60_000) {
                ui.onAllNodesWithText(context.getString(R.string.repository_was_added, "docs"), substring = true).fetchSemanticsNodes().isNotEmpty()
            }
            shot("repos-joined", 500)
        }
        part("deletion") {
            menuOf("Keep the login")
            tap("row-delete")
            waitFor("what goes with it", 30_000) { (fleet.panel as? DeleteWorkspace)?.preview != null }
            wait("delete-question")
            shot("repos-delete", 700)
            tap("delete-confirm")
            waitFor("it gone", 60_000) { host.projects.listing.workspaces.none { it.name == "Keep the login" } }
            wait("list-foot")
            shot("repos-deleted", 700)
        }
    }

    /** What an agent did in two of them, and its question for trust. Run with `several=yes claude=chat` and the stand-ins that know of several. */
    @Test fun chats() {
        begin(workspaces = 7)
        part("trust") {
            val room = chat("Trust both")
            waitFor("the question", 60_000) { room.asking != null }
            settle(14)
            shot("repos-trust", 900)
        }
        part("turn") {
            val room = chat("Ask for the password")
            trust(room)
            wait("chat-field")
            node("chat-field").performTextReplacement("writes notes.txt asks, src/app/password.tsx form, ../server/notes.txt asks, ../server/src/password.py check")
            hide()
            tap("chat-send")
            waitFor("its files", 60_000) { room.items.any { it.kind == "turn" && it.parts.count { part -> (part.files ?: 0) > 0 } > 1 } }
            settle(30)
            shot("repos-turn", 1_500)
            tap(tag("files-"))
            waitFor("the files of the turn", 20_000) { fleet.panel is TurnPage }
            shot("repos-turn-files", 1_200)
            leave()
            // Back to before the message: the files of both, or of neither.
            open("Ask for the password")
            settle(14)
            tap(tag("said-"))
            tap("said-edit")
            wait("rewind-files")
            settle(14)
            shot("repos-back", 700)
            tap("rewind-files")
            gone("rewind-files")
            waitFor("the message is gone", 40_000) { room.items.none { it.kind == "user" } }
            hide()
            settle(14)
            shot("repos-back-gone", 1_200)
            // What went is brought again in both.
            ui.onAllNodesWithText(context.getString(R.string.kit_undo))[0].performClick()
            waitFor("the message is there again", 40_000) { room.items.any { it.kind == "user" } }
            settle(14)
            shot("repos-back-undone", 1_200)
        }
    }

    /** New work in two with a setup each: what its chat and the list say while the first runs, and once the second failed. As [chats]. */
    @Test fun setups() {
        begin(workspaces = 7)
        part("setup") {
            val draft = workIn("store")
            node("new-workspace-task").performTextInput("Count the shelves twice a day")
            main { draft.choose("claude"); draft.choose(folder = false) }
            hide()
            tap("start-workspace")
            waitFor("its chat", 60_000) { fleet.panel == null && host.selected?.let(host::chat)?.asking != null }
            val id = ui.runOnUiThread { checkNotNull(host.selected) }
            trust(ui.runOnUiThread<ChatRoom> { checkNotNull(host.chat(id)) })
            waitFor("the first runs", 30_000) { host.chat(id)?.items?.any { it.id == "setup" } == true }
            shot("repos-setup", 700)
            main { fleet.home() }
            settle(14)
            shot("repos-setup-list", 500)
            waitFor("the second failed", 60_000) { host.facts[id]?.message?.contains("failed") == true }
            main { fleet.show(host, id) }
            wait("chat-field")
            settle(14)
            shot("repos-setup-failed", 900)
            main { fleet.home() }
            settle(14)
            // A row says a failure once it is sure that no plan stopped it.
            shot("repos-setup-failed-list", 3_500)
        }
    }
}
