package com.bgnresearch.moonship

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.performScrollToKey
import androidx.compose.ui.test.performTouchInput
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.terminal.TerminalKey
import org.junit.Test

/** The foot of a Terminal in each of its states, on the size of window it is run on: the keys, the arrows, Add, the way through the
 * history, what is said over them, Full Screen, and panes side by side. Run with the sample work, `sample twob`. */
internal class TourTerminal : Tour() {
    private fun wait(tag: String) = ui.waitUntil(12_000) { exists(tag) }
    private val owner get() = ui.runOnUiThread { session }

    /** A shell of its own with something to read in it. */
    private fun work(lines: String = "seq -f 'line %g of the list' 1 300") {
        openTerminal()
        main { host.perform(Request.rename(session.id, "Build")) }
        submit("PS1='orbit % '; clear; $lines")
        Thread.sleep(900)
    }

    private fun keyboard() {
        // After a menu the window has the keys again only some moments later, and until then the keyboard is not raised.
        ui.waitUntil(8_000) { ui.runOnUiThread { ui.activity.hasWindowFocus() } }
        if (ime() == 0) tap("terminal-keyboard")
        ui.waitUntil(8_000) { ime() > 0 }
        Thread.sleep(700)
    }

    @Test fun tour() {
        begin()
        part("keys") {
            work()
            shot("row-keys", 600)
            keyboard()
            shot("row-keys-keyboard", 300)
            tap("strip-mod-${TerminalKey.CTRL}")
            shot("row-ctrl")
            tap("strip-mod-${TerminalKey.CTRL}")
            tap("strip-mod-${TerminalKey.CTRL}")
            tap("strip-mod-${TerminalKey.CTRL}")
            shot("row-ctrl-locked")
            tap("strip-mod-${TerminalKey.CTRL}")
            node("strip-all").performScrollToKey("key-14")
            shot("row-scrolled")
            node("strip-key-14").performTouchInput { down(center) }
            shot("row-pressed")
            node("strip-key-14").performTouchInput { up() }
            hide()
        }
        part("arrows") {
            work()
            tap("arrow-pad")
            wait("arrow-key-7")
            shot("row-arrows", 300)
            keyboard()
            shot("row-arrows-keyboard")
            tap("arrow-pad")
            wait("strip-all")
            node("arrow-pad").performTouchInput { down(center); moveBy(Offset(0f, -36 * density)) }
            shot("row-held")
            node("arrow-pad").performTouchInput { up() }
        }
        part("add") {
            work()
            menu("terminal-attach", "row-add")
            keyboard()
            menu("terminal-attach", "row-add-keyboard")
        }
        part("history") {
            work()
            main { owner.view?.scrollRows(-120) }
            wait("history-position")
            shot("row-history", 500)
            node("history-position").performTouchInput { down(Offset(width * .4f, height / 2f)); moveBy(Offset(width * .1f, 0f)) }
            shot("row-history-dragged", 400)
            node("history-position").performTouchInput { up() }
            Thread.sleep(600)
            keyboardBesideHistory()
            shot("row-history-keyboard", 300)
        }
        part("lines") {
            work()
            main { owner.reportMissed() }
            shot("row-unsent", 700)
            main { owner.acknowledge(); owner.reportUncertain() }
            shot("row-uncertain", 700)
            main { owner.acknowledge() }
            keyboard()
            main { owner.reportMissed() }
            shot("row-unsent-keyboard", 700)
            main { owner.acknowledge() }
            hide()
            close(owner)
            shot("row-closing", 700)
            main { host.cancelClose() }
            main { host.disconnect() }
            shot("row-offline", 900)
            tap("terminal-line-action")
            shot("row-connecting", 0)
            waitFor("the connection", 30_000) { host.interactive && session.view?.inputEnabled == true }
        }
        part("ended") {
            openTerminal()
            submit("clear; exit 3")
            waitFor("its end") { session.over }
            // It is said once it has been so for a moment.
            settle(12)
            shot("row-ended", 700)
        }
        part("full") {
            work()
            main { host.full() }
            shot("row-full", 700)
            // The keys are away with the keyboard: a touch on the Terminal brings both.
            write("terminal-${owner.id}")
            shot("row-full-keyboard", 300)
            hide()
            main { owner.view?.scrollRows(-90) }
            wait("history-position")
            shot("row-full-history", 500)
            back()
            submit("printf '\\033[?1000h\\033[?1006h'; clear; cat > /dev/null")
            wait("terminal-keyboard")
            shot("row-full-mouse", 500)
            main { owner.write(byteArrayOf(3)) }
        }
        part("forms") {
            work()
            // Its agent has told of a conversation that goes on in it.
            val told = Computer::class.java.getDeclaredMethod("accept", Sidebar::class.java).apply { isAccessible = true }
            main { told.invoke(host, host.sidebar.copy(talks = host.sidebar.talks + (owner.id to "5e55a1d0-0000-4000-8000-000000000001"))) }
            shot("row-form", 900)
            if (exists("terminal-keyboard")) {
                keyboard()
                shot("row-form-keyboard", 300)
            }
        }
        part("panes") {
            work()
            val first = owner
            main { host.perform(Request.beside(first.id, Side.Right)) }
            waitFor("the other pane") { host.selected != first.id && session.ready && session.view?.inputEnabled == true }
            main { host.perform(Request.rename(session.id, "Tests")) }
            submit("PS1='orbit % '; clear; seq -f 'step %g' 1 40")
            shot("row-panes", 1_200)
            keyboard()
            shot("row-panes-keyboard", 300)
            hide()
            // On a phone each is a tab of its own, and a finger goes from one to the other.
            if (ui.runOnUiThread { host.group?.ids?.size } == 1) {
                val view = node("terminal-${owner.id}")
                view.performTouchInput { down(Offset(width * .2f, height * .4f)); repeat(9) { moveBy(Offset(width * .06f, 0f), 24) } }
                shot("row-swipe", 900)
                view.performTouchInput { cancel() }
            }
        }
    }

    /** The keyboard comes up over the history as over the live screen, by a press on the Terminal's own key before it was scrolled. */
    private fun keyboardBesideHistory() {
        main { owner.view?.scrollToBottom() }
        wait("terminal-keyboard")
        keyboard()
        main { owner.view?.scrollRows(-120) }
        wait("history-position")
    }
}
