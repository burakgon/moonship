package com.bgnresearch.moonship

import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.platform.LocalContext
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.kit.NameAlert

@Composable
internal fun WorkspaceDialogs(state: WorkspaceState) {
    val host = state.host
    val context = LocalContext.current
    // A fold and a turn make the window anew, and this state with it: a name that was being typed is there again as it was left.
    var renaming by rememberSaveable { mutableStateOf<Int?>(null) }
    val left = remember { renaming }
    LaunchedEffect(Unit) { if (state.rename == null) left?.let(host.sessions::get)?.let { state.rename = Target(it) } }
    val named = state.rename?.id
    SideEffect { renaming = named }
    state.rename?.let { RenameTab(it) { state.rename = null } }
    state.closing?.let { intent -> TerminalClosePrompt(state.fleet, intent) { state.closing = null } }
    state.asChat?.let { intent ->
        val facts = intent.target.session.facts
        val name = AgentProgram.told(facts.app, facts.program)?.label ?: t(R.string.chat_agent)
        FormQuestion("chat", t(R.string.chat_form_stops, name), intent.problem, intent.stopping, { state.asChat = null },
            goesOn = host.chat(intent.target.id) == null) { state.continueAsChat(intent) }
    }
    state.link?.let { link -> WebReview(link) { state.link = null } }
    state.paste?.let { paste ->
        val cancel = { if (state.paste === paste) state.paste = null }
        fun approve() {
            if (state.paste !== paste) return
            cancel()
            if (!paste.current || !paste.session.paste(paste.text)) host.notice = R.string.target_changed
        }
        var review by remember(paste) { mutableStateOf(paste.needsReview) }
        if (review) PasteConfirmation(paste, cancel, ::approve)
        else Sheet(t(R.string.terminal_paste), cancel) {
            SelectionContainer {
                PasteContents(paste) { CopyText(t(R.string.terminal_paste_hint, visibleText(paste.session.facts.label))) }
            }
            if (!paste.current) ErrorNote(t(R.string.target_changed))
            Action(t(if (paste.multiline) R.string.paste_text else R.string.compose_insert),
                icon = G.ClipboardPaste, enabled = paste.current) {
                if (paste.needsReview) review = true else approve()
            }
        }
    }
    state.composing?.let { target -> Composer(target) { state.composing = null } }
    state.attaching?.let { attach ->
        AttachmentPicker(remember(attach) { DraftDestination.terminal(attach.target) }, { state.attaching = null },
            start = if (attach.photo) AttachStart.Photo else AttachStart.File)
    }
    val terminal = host.selectedSession
    if (state.composing == null && state.paste == null) terminal?.clipboard?.let { text ->
        Confirm(t(R.string.terminal_clipboard), text.take(1_024), t(R.string.copy),
            { terminal.clipboard = null }) { context.copy(text); terminal.clipboard = null }
    }
}

/** A tab's new name, asked for from its own menu: on its tab, or on its row in the list. Left empty the tab takes its program's again,
 * which the field shows meanwhile. */
@Composable
internal fun RenameTab(target: Target, done: () -> Unit) {
    NameAlert(t(R.string.session_rename_title), target.session.facts.name, visibleText(target.session.ownTitle), {
        // A tab's own menu renames it without choosing it first.
        if (target.valid) target.host.perform(Request.rename(target.id, it))
    }, done, "terminal-name", confirm = t(R.string.session_rename_now)) { name ->
        when {
            !target.valid -> t(if (target.host.interactive) R.string.target_changed else R.string.project_offline)
            name.any(Char::isISOControl) || name.codePointCount(0, name.length) > 256 || name.toByteArray().decodeToString() != name -> t(R.string.terminal_name_limit)
            else -> null
        }
    }
}
