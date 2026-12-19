package com.bgnresearch.moonship

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.core.net.toUri
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Side
import com.bgnresearch.moonship.bridge.Turn
import java.net.URI
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun Sheet(title: String, dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(
        onDismissRequest = dismiss, sheetState = rememberBottomSheetState(
            SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded),
        ),
        containerColor = ink.sheet, contentColor = ink.text, modifier = Modifier.sheetEdge(),
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 26.dp),
            verticalArrangement = Arrangement.spacedBy(13.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, Modifier.weight(1f), fontWeight = FontWeight.SemiBold, fontSize = 20.sp,
                    maxLines = 2, overflow = TextOverflow.Ellipsis)
                Tool(G.X, t(R.string.close), onClick = dismiss)
            }
            content()
        }
    }
}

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
    state.clear?.let { target ->
        Confirm(t(R.string.terminal_clear), t(R.string.terminal_clear_warn, target.session.facts.label), t(R.string.clear),
            { state.clear = null }, danger = true) {
            state.clear = null
            if (target.valid) {
                fun clear() {
                    target.session.view?.scrollToBottom()
                    target.session.screen?.clearHistory()
                    target.session.screen?.clearPrompts()
                }
                if (target.session.raw) clear()
                else host.perform(Request.clear(target.id)) { if (target.valid) clear() }
            } else host.notice = R.string.target_changed
        }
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

internal fun webLink(text: String): Boolean {
    if (text.length !in 1..8192 || text.any { it.isISOControl() || it == '\\' }) return false
    return try {
        val parsed = URI(text)
        parsed.scheme?.lowercase() in listOf("http", "https") &&
            parsed.host != null && parsed.userInfo == null && (parsed.port == -1 || parsed.port in 1..65535)
    } catch (_: Exception) { false }
}

@Composable
internal fun WebReview(link: WebInvitation, close: () -> Unit) {
    val context = LocalContext.current
    val fleet = LocalFleet.current
    val scope = rememberCoroutineScope()
    val host = link.host
    val site = link.site
    val url = site?.url ?: link.text
    Sheet(t(R.string.terminal_link), close) {
        CopyText(t(R.string.terminal_link_review))
        SelectionContainer { Text(url, fontFamily = FontFamily.Monospace, color = ink.tint) }
        if (site != null && (site.local || site.tls)) Action(t(R.string.web_in_app),
            Modifier.testTag("web-in-app"), G.Globe, enabled = !site.local || link.valid,
        ) {
            close()
            if (host in fleet.saved && (!site.local || link.valid)) {
                val page = BrowserPage(host)
                fleet.open(page)
                page.visit(site.url)
            }
        }
        if (webLink(url) && site?.local == false) Action(t(R.string.terminal_link_here), icon = G.ExternalLink, secondary = true) {
            val intent = Intent(Intent.ACTION_VIEW, url.toUri()).addCategory(Intent.CATEGORY_BROWSABLE)
            try {
                context.startActivity(intent)
                close()
            } catch (_: ActivityNotFoundException) {
                host.notice = R.string.terminal_link_unavailable
            }
        }
        if (site != null) {
            val result = link.result
            if (result == WebInvitation.Result.Ready && link.available) {
                Action(t(R.string.web_on_computer, link.name),
                    Modifier.testTag("web-on-computer"), G.Laptop, secondary = true,
                ) {
                    if (host in fleet.saved && !fleet.locked) scope.launch { link.open() }
                }
            } else {
                val message = when (result) {
                    WebInvitation.Result.Opening -> t(R.string.web_opening_on, link.name)
                    WebInvitation.Result.Opened -> t(R.string.web_opened_on, link.name)
                    WebInvitation.Result.Denied -> t(R.string.web_denied_on, link.name)
                    WebInvitation.Result.Unconfirmed -> t(R.string.web_unconfirmed_on, link.name)
                    else -> t(R.string.web_source_changed)
                }
                CopyText(message, Modifier.testTag("web-result-${result.name}"))
            }
        }
        Action(t(R.string.copy), icon = G.Copy, secondary = true) { context.copy(url); close() }
    }
}

@Composable
internal fun Composer(target: Target, cancel: () -> Unit) {
    val session = target.session
    val host = target.host
    val ready = target.selected && session.acceptsInput && session.draft.isNotEmpty()
    var review by remember(target) { mutableStateOf<PasteTarget?>(null) }
    var attach by remember(target) { mutableStateOf(false) }
    val title = t(R.string.compose_target, session.facts.label, host.profile.name)
    fun insert(paste: PasteTarget) {
        review = null
        if (paste.current && session.draft == paste.text && session.paste(paste.text, paste.enter)) {
            session.draft = ""
            cancel()
        } else host.notice = R.string.target_changed
    }
    DisposableEffect(session) { onDispose { session.recovery.flush() } }
    Sheet(t(R.string.compose), cancel) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            CopyText(title, Modifier.weight(1f))
            Tool(G.Paperclip, t(R.string.agent_attach), Modifier.testTag("compose-add"), enabled = target.selected) { attach = true }
            DraftReview(session.recovery, session.draft.isEmpty() && target.selected) {
                if (target.selected && session.draft.isEmpty()) {
                    session.draft = it.text
                    true
                } else false
            }
        }
        Field(
            session.draft, t(R.string.compose_message), Modifier.testTag("draft"), single = false,
            minLines = 5, maxLines = 12, focus = true,
        ) { if (it.length <= 1_048_576) session.draft = it }
        References(session.references, session.draft, target.selected) { session.draft = it }
        if (attach) AttachmentPicker(remember(target) { DraftDestination.command(target) }, { attach = false })
        if (!target.selected) ErrorNote(t(R.string.target_changed))
        val multiline = remember(session.draft) { session.draft.hasLineBreak() }
        Action(t(if (multiline) R.string.paste_text else R.string.compose_insert), Modifier.testTag("compose-insert"),
            icon = G.ClipboardPaste, enabled = ready) {
            val paste = PasteTarget(target, session.draft)
            if (paste.needsReview) review = paste else insert(paste)
        }
        Action(t(R.string.compose_send), icon = G.Send, enabled = ready, secondary = true) {
            review = PasteTarget(target, session.draft, enter = true)
        }
        review?.let { paste ->
            val dismiss = { review = null }
            if (paste.multiline) PasteConfirmation(paste, dismiss) { if (review === paste) insert(paste) }
            else Confirm(t(R.string.compose_confirm, session.facts.label), t(R.string.compose_enter_hint),
                t(R.string.compose_send), dismiss) { if (review === paste) insert(paste) }
        }
    }
}

@Composable
private fun PasteConfirmation(paste: PasteTarget, cancel: () -> Unit, approve: () -> Unit) {
    if (!paste.current) {
        LaunchedEffect(paste) {
            cancel()
            paste.target.host.notice = R.string.target_changed
        }
        return
    }
    val dismiss = remember(paste) { FocusRequester() }
    val target = "${visibleText(paste.target.host.profile.name)} · #${paste.target.id} · ${visibleText(paste.session.facts.label)}"
    val window = LocalWindowInfo.current.containerDpSize
    var wraps by remember(target, window, LocalDensity.current.fontScale) { mutableStateOf(false) }
    val pinTarget = window.height >= 640.dp && !largeText && !wraps
    AlertDialog(
        onDismissRequest = cancel, containerColor = ink.layer,
        title = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(t(if (paste.enter) R.string.paste_send_confirm else R.string.paste_confirm))
                if (pinTarget) Text(target, style = MaterialTheme.typography.bodyMedium, color = ink.muted,
                    maxLines = 1, onTextLayout = { if (it.hasVisualOverflow) wraps = true })
            }
        },
        text = {
            PasteContents(paste) {
                if (!pinTarget) Text(target)
                Text(t(if (paste.enter) R.string.paste_send_warning else R.string.paste_warning), color = ink.warning)
            }
        },
        dismissButton = {
            TextButton(onClick = cancel, modifier = Modifier.focusRequester(dismiss)) {
                Text(t(R.string.cancel))
            }
            LaunchedEffect(dismiss) { dismiss.requestFocus() }
        },
        confirmButton = {
            TextButton(onClick = approve, modifier = Modifier.testTag("confirm-action")) {
                Text(t(if (paste.enter) R.string.paste_send_anyway else R.string.paste_anyway),
                    color = ink.danger, fontWeight = FontWeight.SemiBold)
            }
        },
    )
}

@Composable
private fun PasteContents(paste: PasteTarget, heading: @Composable () -> Unit) {
    val preview = remember(paste) { PastePreview(paste.text) }
    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 480.dp).testTag("paste-blocks")) {
        item {
            Column(Modifier.padding(bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                heading()
                if (preview.escaped) CopyText(t(R.string.paste_hidden))
                if (preview.size > 1) {
                    val bytes = remember(paste) { paste.text.encodeToByteArray().size }
                    CopyText(t(R.string.paste_length, bytes))
                }
                HorizontalDivider(color = ink.hairline)
            }
        }
        items(preview.size) { index ->
            Text(remember(preview, index) { preview[index] },
                if (index == 0) Modifier.testTag("paste-preview") else Modifier,
                fontSize = 14.sp, fontFamily = FontFamily.Monospace,
                style = LocalTextStyle.current.copy(textDirection = TextDirection.Ltr))
        }
        if (preview.size > 1) item("tail") { CopyText(t(R.string.paste_end), Modifier.padding(top = 12.dp)) }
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
