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
    val scope = rememberCoroutineScope()
    val apply by rememberUpdatedState(accepts)
    var notes by remember(token, owner, empty) { mutableStateOf<List<SavedDraft>>(emptyList()) }
    var selected by remember(token, owner, empty) { mutableStateOf<SavedDraft?>(null) }
    var showing by remember(token, owner, empty) { mutableStateOf(false) }
    var removing by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember(token, owner, empty) { mutableStateOf<Int?>(null) }
    val issue = writer.problem ?: error
    LaunchedEffect(writer, token, owner, empty) {
        if (empty) try {
            notes = center.archive.recover(token, owner)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) { error = R.string.draft_read_error }
    }
    if (notes.isEmpty() && issue == null) return
    Tool(if (issue == null) G.ClockArrowDown else G.TriangleExclamationPoint, t(R.string.draft_review),
        Modifier.testTag("review-drafts"), color = if (issue == null) ink.tint else ink.warning) { showing = true }
    if (!showing) return
    val item = selected
    fun close() {
        if (busy) return
        if (selected != null) selected = null else showing = false
    }
    Sheet(t(if (item == null) R.string.draft_review else R.string.draft_preview), ::close) {
        if (issue != null) ErrorNote(t(issue))
        if (item == null && notes.isNotEmpty()) Group {
            for ((index, value) in notes.withIndex()) {
                if (index > 0) Rule()
                val date = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(value.date))
                Detail(date, Modifier.testTag("draft-review-$index"), value.body.text.summaryLine().take(140),
                    icon = G.FileText) { selected = value }
            }
        }
        if (item == null) return@Sheet
        if (item.body.attempt != null) CopyText(t(R.string.draft_prior), color = ink.warning)
        CopyText(t(if (owner.kind == DraftKind.Command) R.string.draft_keep_hint else R.string.draft_agent_hint))
        Group {
            SelectionContainer {
                Text(item.body.text, Modifier.fillMaxWidth().heightIn(max = 320.dp).verticalScroll(rememberScrollState())
                    .padding(15.dp), fontFamily = FontFamily.Monospace)
            }
        }
        Action(t(R.string.draft_open), Modifier.testTag("draft-accept"), icon = G.SquarePen, enabled = empty && !busy, busy = busy) {
            if (busy) return@Action
            busy = true
            scope.launch {
                try {
                    if (writer.claim(token, item) { apply(it) }) showing = false
                    else error = R.string.draft_changed
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) { error = R.string.draft_read_error }
                finally { busy = false }
            }
        }
        Action(t(R.string.remove), Modifier.testTag("draft-remove"), icon = G.Trash, enabled = !busy, danger = true) { removing = true }
        if (removing) Confirm(t(R.string.draft_delete_title), t(R.string.draft_delete_body), t(R.string.remove),
            { removing = false }, danger = true) {
            removing = false
            busy = true
            scope.launch {
                try {
                    center.archive.remove(token, item)
                    notes = notes - item
                    selected = null
                    if (notes.isEmpty()) showing = false
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) { error = R.string.draft_failed }
                finally { busy = false }
            }
        }
    }
}
