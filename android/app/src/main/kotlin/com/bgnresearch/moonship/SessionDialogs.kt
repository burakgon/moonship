package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Request

@Composable
internal fun WorkspaceDialogs(state: WorkspaceState) {
    val host = state.host
    val context = LocalContext.current
    state.rename?.let { RenameTab(it) { state.rename = null } }
    state.actions?.let { ws -> ActionsSheet(state.fleet, host, ws) { state.actions = null } }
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

/** A tab's new name, asked for from its own menu: on its tab, or on its row in the list. */
@Composable
internal fun RenameTab(target: Target, done: () -> Unit) {
    val host = target.host
    var text by remember(target) { mutableStateOf(target.session.facts.name) }
    val name = text.trim()
    val valid = name.none(Char::isISOControl) && name.codePointCount(0, name.length) <= 256 &&
        name.toByteArray().decodeToString() == name
    AlertDialog(
        onDismissRequest = done, title = { Text(t(R.string.rename)) },
        text = {
            Column {
                Field(text, t(R.string.terminal_name), Modifier.testTag("terminal-name"), focus = true,
                    invalid = !valid) { text = it }
                if (!valid) ErrorNote(t(R.string.terminal_name_limit))
            }
        },
        confirmButton = {
            TextButton(onClick = {
                // A tab's own menu renames it without choosing it first.
                if (target.valid && valid) host.perform(Request.rename(target.id, name))
                done()
            }, modifier = Modifier.testTag("terminal-name-save"), enabled = target.valid && valid) {
                Text(t(R.string.save))
            }
        },
        dismissButton = { TextButton(onClick = done) { Text(t(R.string.cancel)) } },
    )
}
