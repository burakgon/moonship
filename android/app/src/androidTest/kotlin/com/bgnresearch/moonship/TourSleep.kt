package com.bgnresearch.moonship

import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import androidx.compose.ui.test.performScrollTo
import com.bgnresearch.moonship.bridge.Lost
import com.bgnresearch.moonship.bridge.Sleep
import org.junit.Test

/** Agents asleep wherever they are seen: their rows and menus in the list, the question and what is said after it, their Terminal and their chat. On each size
 * of window. */
internal class TourSleep : SleepWork() {
    private var shell = 0

    /** Has the shell do [what], wherever the app is. */
    private fun shell(what: () -> String) {
        main { fleet.show(host, shell) }
        waitFor("the shell") { host.selected == shell && session.acceptsInput }
        main { session.write("${what()}\r".toByteArray()) }
        Thread.sleep(500)
        list()
    }

    /** What was said in passing is over. */
    private fun over() {
        ui.mainClock.advanceTimeBy(7_000)
        ui.waitForIdle()
    }

    /** Types [words] once there is a keyboard for them, whether they are taken or not. */
    private fun type(words: String) {
        var keyboard: InputConnection? = null
        waitFor("a keyboard for ${words.trim()}") { session.view?.onCreateInputConnection(EditorInfo()).also { keyboard = it } != null }
        main { keyboard?.commitText(words, 1) }
    }

    @Test fun tour() {
        begin()
        val (retry, row) = claude("Retry uploads", "Pushed 3 commits")
        val (atlas, other) = claude("atlas", "Added limits to 4 routes")
        openTerminal()
        shell = ask { session.id }
        // The next that begin take their time: long enough to be looked at while they wake.
        shell { "at=\$(command -v claude); mv \$at \$at-now; printf '#!/bin/sh\\nsleep 5\\nexec %s \"\$@\"\\n' \"\$at-now\" > \$at; chmod +x \$at" }
        val (_, works) = atWork()
        part("rows") {
            see(works)
            hold(works)
            wait("agent-sleep")
            node("agent-sleep").performScrollTo()
            shot("sleep-menu-off", 400)
            back()
            gone("agent-sleep")
            choose(row, "agent-sleep") { shot("sleep-menu", 400) }
            sleeps(retry, Sleep.Asleep)
            wait("list-undo")
            see(row)
            // Its answer was not read yet: the tick stays until then.
            shot("sleep-said", 300)
            open(retry, row)
            wait("terminal-line")
            Thread.sleep(900)
            back()
            wait("workspace-list")
            see(row)
            shot("sleep-row", 900)
            choose(row, "agent-wake") { shot("sleep-menu-wake", 400) }
            sleeps(retry, Sleep.Waking)
            see(row)
            shot("sleep-row-waking", 700)
            sleeps(retry, Sleep.Can)
        }
        part("question") {
            main { ListFoot.losing = Losing(fleet.spot, host, atlas, "Rate limits", listOf(Lost(Lost.Kind.Typed), Lost(Lost.Kind.Runs, listOf("npm", "cargo"), 2),
                Lost(Lost.Kind.Loop), Lost(Lost.Kind.Words, listOf("--add-dir", "../shared"))), ofList = true) }
            wait("sleep-put")
            shot("sleep-question", 700)
            tap("sleep-put")
            sleeps(atlas, Sleep.Asleep)
        }
        part("terminal") {
            open(atlas, other)
            wait("terminal-line")
            over()
            shot("sleep-terminal", 500)
            type("x")
            shot("sleep-terminal-pressed", 60)
            tap("workspace-tools")
            wait("agent-wake")
            node("agent-wake").performScrollTo()
            shot("sleep-terminal-menu", 1_200)
            back()
            gone("agent-wake")
            waitFor("its keys again") { session.view?.inputEnabled == true }
            type("\n")
            sleeps(atlas, Sleep.Waking)
            shot("sleep-terminal-waking", 700)
            sleeps(atlas, Sleep.Can)
        }
        part("computer") {
            // The one in front stays awake: that is the shell.
            shell { ":" }
            tap("list-computer")
            wait("computer-sleep")
            shot("sleep-computer-menu", 400)
            tap("computer-sleep")
            wait("list-undo")
            see(other)
            shot("sleep-computer-said", 900)
            tap("list-undo")
        }
        part("not woken") {
            sleeps(atlas, Sleep.Can)
            choose(other, "agent-sleep")
            sleeps(atlas, Sleep.Asleep)
            // Its folder goes while it sleeps.
            val folder = ask { host.facts.getValue(atlas).folder }
            shell { "mv '$folder' '$folder-away'" }
            main { host.sleeping.wake(listOf(atlas), ofList = true) }
            sleeps(atlas, Sleep.NotWoken)
            see(other)
            over()
            shot("sleep-row-failed", 500)
            open(atlas, other)
            wait("terminal-line")
            shot("sleep-terminal-failed", 900)
            shell { "mv '$folder-away' '$folder'" }
        }
        part("chat") {
            val (id, _) = claude("notes", "Fixed it.")
            main { fleet.show(host, id); host.showTalk(host.sessions.getValue(id), asChat = true) }
            waitFor("its chat") { host.talk(id)?.let { it.ready && it.items.isNotEmpty() } == true }
            shot("sleep-chat-awake", 700)
            main { host.sleeping.put(fleet, listOf(id), alone = true, ofList = false) }
            sleeps(id, Sleep.Asleep)
            waitFor("the note") { host.talk(id)?.items?.any { it.id == "asleep" } == true }
            shot("sleep-chat-said", 700)
            over()
            shot("sleep-chat", 500)
            tap("chat-options")
            wait("access-why")
            shot("sleep-chat-options", 500)
            back()
            write("chat-field")
            shot("sleep-chat-keyboard", 700)
            hide()
            main { host.talk(id)?.let { it.write("And say why"); it.send(true) } }
            waitFor("it wakes") { host.talk(id)?.items?.any { it.id == "asleep" && it.json.optString("of") == "waking" } == true }
            shot("sleep-chat-waking", 700)
            waitFor("it is awake", 20_000) { host.talk(id)?.items?.none { it.id == "asleep" } == true }
            shot("sleep-chat-answered", 1_500)
        }
    }
}
