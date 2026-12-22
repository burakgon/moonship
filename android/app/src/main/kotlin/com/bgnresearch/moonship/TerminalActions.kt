package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.*
import androidx.compose.runtime.*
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
