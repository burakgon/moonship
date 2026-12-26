package com.bgnresearch.moonship

import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.kit.NameAlert

@Composable
internal fun WorkspaceDialogs(state: WorkspaceState) {
    val host = state.host
    // A fold and a turn make the window anew, and this state with it: a name that was being typed is there again as it was left.
    var renaming by rememberSaveable { mutableStateOf<Int?>(null) }
    val left = remember { renaming }
    LaunchedEffect(Unit) { if (state.rename == null) left?.let(host.sessions::get)?.let { state.rename = Target(it) } }
    val named = state.rename?.id
    SideEffect { renaming = named }
    state.rename?.let { RenameTab(it) { state.rename = null } }
    state.closing?.let { intent -> TerminalClosePrompt(state.fleet, intent) { state.closing = null } }
    FormQuestions(state)
    TerminalQuestions(state)
    state.attaching?.let { attach ->
        AttachmentPicker(remember(attach) { DraftDestination.terminal(attach.target) }, { state.attaching = null }, {
            state.attaching = null
            state.fleet.openUpdates(attach.target.host)
        }, start = if (attach.photo) AttachStart.Photo else AttachStart.File)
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
