package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** Photo or File from the key bar's "+": the uploaded file's path is typed into the terminal. */
internal class Attaching(val target: Target, val photo: Boolean)

internal class WorkspaceState(val fleet: Fleet, val host: Computer) {
    var rename by mutableStateOf<Target?>(null)
    var closing by mutableStateOf<CloseIntent?>(null)
    var asChat by mutableStateOf<ChatIntent?>(null)
    var paste by mutableStateOf<PasteTarget?>(null)
    var link by mutableStateOf<PressedLink?>(null)
    var attaching by mutableStateOf<Attaching?>(null)

    /** Nothing of the app's own stands over the work: a hand on it means the work. */
    val undisturbed get() = fleet.inFront(host) && rename == null && closing == null && attaching == null && paste == null && link == null

    /** The tab whose chat or Terminal a person has in sight, with nothing over it, as long as its computer has it for unseen. */
    val unseen get() = host.selectedSession?.takeIf { undisturbed && host.interactive && it.document == null && it.id in host.sidebar.unseen }?.id

    /** The keys speak to the program: no field is open in their place. */
    val keyBarAvailable get() = undisturbed && host.selectedSession?.field == null

    /** Closes the tab of [session]. */
    fun close(session: Session) = CloseIntent.of(session) { closing = it }

    /** Another tab, by the keyboard. From [inField], a field in the keys' place, only with a key that writes nothing there. */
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

    /** Find in the chat that is shown, by the keys that open it in a Terminal; they put it away again. */
    fun chatShortcut(event: KeyEvent): Boolean {
        if (event.keyCode != KeyEvent.KEYCODE_F || !event.isMetaPressed && !(event.isCtrlPressed && event.isShiftPressed)) return false
        val room = host.selectedSession?.let(host::chatShown)?.takeIf { it.finding != null || it.hello?.find == true } ?: return false
        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) if (room.finding == null) room.find() else room.endFind()
        return true
    }

    fun shortcut(event: KeyEvent): Boolean {
        if (event.action != KeyEvent.ACTION_DOWN || event.repeatCount != 0) return false
        val terminal = host.selectedSession ?: return false
        // A keyboard on the screen gives the keys of one beside it to the Terminal itself.
        if (tabShortcut(event) || fleet.steps(event)) return true
        val command = event.isMetaPressed || event.isCtrlPressed && event.isShiftPressed
        val code = event.keyCode
        if (!command) return false
        when (code) {
            KeyEvent.KEYCODE_F -> terminal.openFind()
            KeyEvent.KEYCODE_L -> fleet.open(BrowserPage(host).apply { address(true) })
            KeyEvent.KEYCODE_O -> if (event.isShiftPressed && !terminal.raw && terminal.facts.folder.startsWith('/') &&
                (host.interactive || host.shelf.drafts.isNotEmpty())
            ) fleet.open(ProjectFilesPage(terminal)) else return false
            KeyEvent.KEYCODE_P -> fleet.find()
            KeyEvent.KEYCODE_N -> fleet.newWork()
            KeyEvent.KEYCODE_T -> if (host.interactive) stateNewTab()
            KeyEvent.KEYCODE_W -> close(terminal)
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

    /** Takes what a person pasted at [session], from Add or in the Terminal itself, the way that is right for it ([PasteWay]). Nothing of it is
     * lost where the program takes nothing now: then it waits in the command's field. */
    fun paste(session: Session, value: String?) {
        // One that sleeps takes nothing. In a field it can be written meanwhile.
        if (session.asleep && !session.composing) return session.stir()
        if (value.isNullOrEmpty()) {
            host.notice = R.string.clipboard_empty
            return
        }
        if (value.length > PASTE_LIMIT) {
            host.notice = R.string.failure_overflow
            return
        }
        when (PasteWay.of(value, session.composing)) {
            PasteWay.Line -> session.put(value)
            PasteWay.Question -> if (session.acceptsInput) paste = PasteTarget(Target(session), value) else write(session, value)
            PasteWay.Field -> write(session, value)
        }
    }

    private fun write(session: Session, value: String) {
        if (session.draft.length + value.length >= PASTE_LIMIT) host.notice = R.string.failure_overflow else session.compose(value)
    }
}

internal fun WorkspaceState.openChanges() {
    val current = host.selectedSession ?: return
    if (current.raw || !fleet.beside("changes")) fleet.open(ChangesPage(current))
}
