package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

@Composable
internal fun DraftSettings(center: DraftCenter) {
    var action by remember { mutableStateOf<Int?>(null) }
    Group {
        Toggle(t(R.string.draft_recovery), center.enabled, subtitle = t(R.string.draft_setting_hint), icon = G.LockKeyhole,
            enabled = !center.busy) { action = if (it) R.string.draft_enable else R.string.draft_disable }
        if (center.enabled) {
            Rule()
            Detail(t(R.string.draft_clear), Modifier.testTag("draft-clear"), icon = G.Trash, danger = true,
                enabled = !center.busy) { action = R.string.draft_clear_title }
        }
    }
    if (center.problem) ErrorNote(t(R.string.storage_error))
    if (center.enabled) CopyText(t(R.string.draft_privacy), Modifier.padding(horizontal = 5.dp))
    action?.let { label ->
        val enable = label == R.string.draft_enable
        val button = when (label) {
            R.string.draft_enable -> R.string.allow
            R.string.draft_disable -> R.string.draft_turn_off
            else -> R.string.draft_clear
        }
        val message = if (enable) t(R.string.draft_explain) + "\n\n" + t(R.string.draft_privacy) else t(R.string.draft_clear_hint)
        Confirm(t(label), message, t(button), { action = null }, danger = !enable) {
            action = null
            center.configure(label != R.string.draft_disable)
        }
    }
}

@Composable
internal fun DraftReview(writer: DraftWriter?, empty: Boolean, accepts: (DraftBody) -> Boolean) {
    if (writer == null) return
    val center = writer.center
    val token = center.generation ?: return
    val owner = writer.owner() ?: return
    val apply by rememberUpdatedState(accepts)
    LaunchedEffect(writer, token, owner, empty) {
        if (!empty) return@LaunchedEffect
        try {
            val latest = center.archive.recover(token, owner).maxByOrNull { it.date } ?: return@LaunchedEffect
            writer.claim(token, latest) { body -> apply(body) }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            // An unreadable draft cannot replace current text.
        }
    }
}
