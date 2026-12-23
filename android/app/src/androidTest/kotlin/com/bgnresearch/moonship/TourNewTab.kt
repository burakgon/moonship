package com.bgnresearch.moonship

import android.view.WindowInsets
import android.view.inspector.WindowInspector
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assume.assumeTrue
import org.junit.Test

/** A new tab as it looks: the menu at "+" before and after it knows how each plan stands, the sheet that asks first with each of its
 * choices open, a plan with four windows and one that is used up, a refusal, a tab on its way, and a session with no tab. Run [tour] with
 * the sample work and two profiles of Claude Code, `sample profiles=yes`; its last part closes every tab, so it has a lab of its own. Run
 * [conversations], the sheet of those of before, with `sample talks=yes claude=chat`. */
internal class TourNewTab : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private fun computer() = ui.runOnUiThread { fleet.saved.first() }

    /** Presses each of [tags] once it is there, one after another. */
    private fun go(vararg tags: String) {
        for (tag in tags) {
            wait(tag)
            scroll(tag)
            tap(tag)
        }
        ui.waitForIdle()
    }

    private fun plus(name: String) {
        press("workspace-new-tab")
        wait("launch-shell")
        shot(name, 400)
        back()
        Thread.sleep(300)
    }

    private fun asked(): NewTab {
        press("workspace-new-tab")
        go("new-tab-with-options")
        wait("new-tab-agent")
        return ui.runOnUiThread { fleet.panel as NewTab }
    }

    /** Opens the choices of the line [tag], takes their picture and puts them away. */
    private fun choices(tag: String, name: String) {
        go(tag)
        shot(name, 400)
        back()
        Thread.sleep(300)
    }

    /** Brings the keyboard up in the sheet, which has a window of its own: under a test it does not come by itself there. */
    private fun keyboard() {
        main { WindowInspector.getGlobalWindowViews().lastOrNull { it.hasWindowFocus() }?.windowInsetsController?.show(WindowInsets.Type.ime()) }
        Thread.sleep(1_000)
    }

    @Test fun tour() {
        assumeTrue(options.getString("profiles") == "yes")
        begin()
        val here = computer()
        waitFor("its profiles", 20_000) { here.agentProfiles?.size == 4 }
        part("plus") {
            open("notes")
            // At first nothing is known of the plans.
            plus("plus-first")
            waitFor("what each plan has left", 40_000) { here.plans.keys.containsAll(listOf("claude", "claude@work", "codex", "pi")) }
            plus("plus")
            chat("Skip idle frames")
            plus("plus-chat")
        }
        part("options") {
            open("notes")
            asked()
            waitFor("its models", 30_000) { here.modelLists["claude"]?.isNotEmpty() == true }
            shot("options", 600)
            choices("new-tab-agent", "options-agents")
            choices("new-tab-model", "options-models")
            choices("new-tab-open-as", "options-forms")
            for ((id, name) in listOf("claude@work" to "signed-out", "codex" to "used-up", "pi" to "own-key")) {
                go("new-tab-agent", "new-tab-agent-$id")
                shot("options-$name", 700)
            }
        }
        part("work") {
            open("notes")
            freshShell()
            tellPlan(here, five = 100)
            plus("plus-used-up")
            asked()
            go("new-tab-agent", "new-tab-agent-claude@work")
            waitFor("its models", 30_000) { here.modelLists["claude"]?.any { it.title == "Haiku 5.5" } == true }
            val haiku = ui.runOnUiThread { here.modelLists.getValue("claude").first { it.title == "Haiku 5.5" }.id }
            go("new-tab-model", "new-tab-model-$haiku")
            choices("new-tab-effort", "options-efforts")
            shot("options-work", 400)
            scroll("new-tab-plan")
            shot("options-work-plan", 300)
            go("new-tab-close")
            waitFor("the sheet away") { fleet.panel == null }
            tellPlan(here, five = 10)
            asked()
            go("new-tab-agent", "new-tab-agent-claude@work")
            shot("options-windows", 600)
        }
        part("refused") {
            open("notes")
            val sheet = asked()
            main { sheet.begin(fleet, asChat = false) { from -> here.openWords(listOf("agent:claude@gone"), from) } }
            wait("new-tab-refusal")
            shot("options-refused", 400)
        }
        part("way") {
            open("notes")
            val sheet = asked()
            val gate = CompletableDeferred<Unit>()
            main { sheet.begin(fleet, asChat = false) { from -> gate.await(); here.openWords(listOf("sh"), from) } }
            shot("options-on-its-way", 500)
            gate.complete(Unit)
            waitFor("its tab", 20_000) { fleet.panel == null }
            shot("options-opened", 600)
        }
        part("none") {
            main { fleet.show(here) }
            main { for (id in here.sessions.keys.toList()) here.perform(Request.close(id, emptyList())) }
            waitFor("no tab", 60_000) { here.sessions.isEmpty() }
            shot("plus-none", 900)
            go("no-tab-action")
            wait("launch-shell")
            shot("plus-none-menu", 400)
            back()
            go("no-tab-action", "launch-shell")
            waitFor("a tab", 20_000) { here.selectedSession?.view?.inputEnabled == true }
            shot("plus-none-opened", 500)
        }
    }

    @Test fun conversations() {
        assumeTrue(options.getString("talks") == "yes")
        begin()
        val here = computer()
        waitFor("the computer tells of conversations", 20_000) { here.conversations.able }
        /** The row of the conversation called [title], in sight. */
        fun row(title: String): String {
            val row = ui.runOnUiThread { "resume-row-" + here.conversations.rows.orEmpty().first { it.title == title }.id }
            node("resume-rows").performScrollToNode(hasTestTag(row))
            ui.waitForIdle()
            return row
        }
        fun sheet() {
            press("workspace-new-tab")
            go("launch-resume")
            waitFor("what the computer told", 40_000) { fleet.panel is ResumeSheet && here.conversations.rows != null && !here.conversations.reading }
            wait("resume-rows")
        }
        part("sheet") {
            open("Flaky test")
            sheet()
            shot("talks", 700)
            hold(row("Flaky bridge test on Linux"))
            wait("resume-in-terminal")
            shot("talks-long", 400)
            back()
            Thread.sleep(300)
            tap(row("Profile the startup"))
            wait("resume-understood")
            shot("talks-elsewhere", 400)
            tap("resume-understood")
            tap("resume-query")
            keyboard()
            shot("talks-keyboard")
            node("resume-query").performTextInput("atlas")
            shot("talks-found", 500)
            node("resume-query").performTextReplacement("a conversation nobody had")
            shot("talks-nothing", 500)
        }
        part("list") {
            // From a place where no project is in front: one list, with no headings.
            main { fleet.resume(here) }
            waitFor("what the computer told", 40_000) { here.conversations.rows != null && !here.conversations.reading }
            shot("talks-from-list", 700)
        }
        part("away") {
            main { fleet.app.update(Profile("studio", Endpoint("192.0.2.1", "guest"), automatic = false), adding = true) }
            waitFor("a second computer") { fleet.saved.size == 2 }
            main { fleet.open(ResumeSheet(fleet.saved.last(), null)) }
            wait("resume-offline")
            shot("talks-away", 500)
        }
        part("opens") {
            open("Flaky test")
            sheet()
            tap(row("Flaky bridge test on Linux"))
            shot("talks-opening", 0)
            waitFor("it is in front", 40_000) { fleet.panel == null && here.selected?.let(here::chat) != null }
            shot("talks-opened", 900)
        }
    }
}
