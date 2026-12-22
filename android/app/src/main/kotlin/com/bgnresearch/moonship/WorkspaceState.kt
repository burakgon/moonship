package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** Keep the exact reviewed text pinned to this input session, even after a round trip to another tab. */
internal class PasteTarget(val target: Target, val text: String, val enter: Boolean = false) {
    val session get() = target.session
    private val epoch = session.inputEpoch
    val current get() = target.selected && session.inputEpoch == epoch && session.acceptsInput &&
        session.screen?.isClosed == false && session.view?.screen === session.screen && session.view?.awaitingScreen == false
    val multiline = '\n' in text || '\r' in text
    val needsReview get() = enter || multiline && session.screen?.bracketedPaste != true
}

/** Photo or File from the key bar's "+": the uploaded file's path is typed into the terminal. */
internal class Attaching(val target: Target, val photo: Boolean)

internal class WorkspaceState(val fleet: Fleet, val host: Computer) {
    var rename by mutableStateOf<Target?>(null)
    var closing by mutableStateOf<CloseIntent?>(null)
    var asChat by mutableStateOf<ChatIntent?>(null)
    var paste by mutableStateOf<PasteTarget?>(null)
    var link by mutableStateOf<WebInvitation?>(null)
    var finding by mutableStateOf<Target?>(null)
    var attaching by mutableStateOf<Attaching?>(null)

    /** Nothing of the app's own stands over the work: a hand on it means the work. */
    val undisturbed get() = fleet.inFront(host) && rename == null && closing == null && attaching == null && paste == null && link == null

    /** The keys speak to the program: no field is open in their place. */
    val keyBarAvailable get() = undisturbed && finding == null && host.selectedSession?.field == null

    /** Another tab, by the keyboard. From [inField], where a command is written, only with a key that writes nothing there. */
    fun tabShortcut(event: KeyEvent, inField: Boolean = false): Boolean {
        if (!undisturbed || event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0) return false
        val code = event.keyCode
        if (event.isCtrlPressed && code == KeyEvent.KEYCODE_TAB) {
            relative(if (event.isShiftPressed) -1 else 1)
            return true
        }
        if (inField) return false
        if ((event.isAltPressed || event.isMetaPressed) && !event.isCtrlPressed && code in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9) {
            return selectTab(code - KeyEvent.KEYCODE_1)
        }
        return false
    }

    fun shortcut(event: KeyEvent): Boolean {
        if (event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0) return false
        val terminal = host.selectedSession ?: return false
        if (tabShortcut(event)) return true
        val command = event.isMetaPressed || event.isCtrlPressed && event.isShiftPressed
        val code = event.keyCode
        if (!command) return false
        when (code) {
            KeyEvent.KEYCODE_F -> finding = Target(terminal)
            KeyEvent.KEYCODE_L -> fleet.open(BrowserPage(host).apply { address(true) })
            KeyEvent.KEYCODE_O -> if (event.isShiftPressed && !terminal.raw && terminal.facts.folder.startsWith('/') &&
                (host.interactive || terminal.projectDrafts.isNotEmpty())
            ) fleet.open(ProjectFilesPage(terminal)) else return false
            KeyEvent.KEYCODE_P -> fleet.find()
            KeyEvent.KEYCODE_N -> fleet.newWorkspace(host, host.projects.active)
            KeyEvent.KEYCODE_T -> if (host.interactive) stateNewTab()
            KeyEvent.KEYCODE_W -> closing = CloseIntent(Target(terminal))
            KeyEvent.KEYCODE_J -> fleet.nextWaiting()
            KeyEvent.KEYCODE_EQUALS, KeyEvent.KEYCODE_PLUS -> fleet.settings.size(fleet.settings.fontSize + 1)
            KeyEvent.KEYCODE_MINUS -> fleet.settings.size(fleet.settings.fontSize - 1)
            KeyEvent.KEYCODE_0 -> fleet.settings.size(13f)
            KeyEvent.KEYCODE_ENTER -> host.full()
            else -> return false
        }
        return true
    }

    fun stateNewTab() {
        if (host.profile.isBridge) host.projects.newTerminal(fleet) else host.openShell()
    }

    private fun selectTab(index: Int): Boolean {
        val tabs = host.projects.tabs
        val id = tabs.getOrNull(index)
        if (id != null) host.select(id)
        else (host.projects.documents.getOrNull(index - tabs.size) ?: return false).select()
        return true
    }

    fun relative(offset: Int) {
        val tabs = host.projects.tabs
        val documents = host.projects.documents
        val size = tabs.size + documents.size
        if (size < 2) return
        val current = host.selectedSession?.document?.let { tabs.size + documents.indexOf(it) } ?: tabs.indexOf(host.selected)
        selectTab((current + offset + size) % size)
    }

    fun paste(session: Session, value: String?) {
        if (value.isNullOrEmpty()) {
            host.notice = R.string.clipboard_empty
            return
        }
        if (value.length > 1_048_576) {
            host.notice = R.string.failure_overflow
            return
        }
        if (value.any(Char::isISOControl) || value.length > 512) paste = PasteTarget(Target(session), value)
        else if (!session.paste(value)) session.reportMissed()
    }
}

internal fun WorkspaceState.openChanges() {
    val current = host.selectedSession ?: return
    if (current.raw || !fleet.beside("changes")) fleet.open(ReviewPage(current))
}
