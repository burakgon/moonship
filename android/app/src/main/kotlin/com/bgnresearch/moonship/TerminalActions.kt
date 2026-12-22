package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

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
internal fun PasteConfirmation(paste: PasteTarget, cancel: () -> Unit, approve: () -> Unit) {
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
internal fun PasteContents(paste: PasteTarget, heading: @Composable () -> Unit) {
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
