package com.bgnresearch.moonship

import android.view.accessibility.AccessibilityManager
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import kotlinx.coroutines.CancellationException

/** Capture on the user's tap. Another helper can appear before the
 * confirmation window gets its first frame, even on a healthy link. */
internal class CloseIntent(val target: Target) {
    val helpers = target.host.sidebar.helpers(target.id)
    val originals = helpers.map { target.host.sessions[it] }
    val name = visibleText(target.session.tabTitle)
}

private fun Session.unwrittenFiles(untitled: String): Set<String> = buildSet {
    for (tab in documents) if (tab.dirty || tab.saving) add(tab.path)
    for (editor in projectDrafts) if (editor.dirty || editor.requiresCheck) add(editor.path)
    fileDraft?.let { if (it.changed || it.uncertain) add(it.name.ifBlank { untitled }) }
}

@Composable
internal fun TerminalClosePrompt(fleet: Fleet, intent: CloseIntent, cancel: () -> Unit) {
    val context = LocalContext.current
    val target = intent.target
    val host = target.host
    val helpers = intent.helpers
    val originals = intent.originals
    var include by remember(intent) { mutableStateOf(false) }
    var foreground by remember(intent) { mutableStateOf<Reply.Foreground?>(null) }
    LaunchedEffect(intent) {
        if (!target.valid || !host.profile.isBridge) return@LaunchedEffect
        try {
            val status = host.request(Request.foreground(target.id)) as? Reply.Foreground
            if (target.valid) foreground = status
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            // Keep the conservative warning when a process name is unavailable.
        }
    }
    val label = t(R.string.list_label, "#${target.id} " + intent.name, host.profile.name)
    val untitled = t(R.string.file_new)
    val sessions = if (include) listOf(target.session) + originals.filterNotNull() else listOf(target.session)
    val drafts = sessions.flatMap { session ->
        session.unwrittenFiles(untitled).map { name -> "#${session.id} · " + visibleText(name) }
    }
    fun confirm() {
        val accessible = context.getSystemService(AccessibilityManager::class.java)?.isEnabled == true
        cancel()
        if (!target.valid || fleet.lookup(host.id) !== host || fleet.locked || helpers != host.sidebar.helpers(target.id) ||
            helpers.indices.any { originals[it] == null || originals[it] !== host.sessions[helpers[it]] }
        ) fleet.notice = R.string.target_changed
        else {
            val owner = fleet.panel
            fleet.cancelPendingClose()
            val scheduled = host.scheduleClose(target.id, helpers, accessible, includeHelpers = include) {
                fleet.panel === owner && !fleet.locked && fleet.lookup(host.id) === host &&
                    owner == null && fleet.selected === host &&
                    fleet.notice == null && host.notice == null
            }
            if (!scheduled) fleet.notice = R.string.target_changed
        }
    }
    AlertDialog(
        onDismissRequest = cancel,
        title = { Text(t(R.string.terminal_close)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(t(R.string.terminal_close_question, label), fontWeight = FontWeight.SemiBold)
                foreground?.program?.filterNot(Char::isISOControl)?.take(160)?.takeIf(String::isNotBlank)?.let {
                    CopyText(t(R.string.close_program, it), Modifier.testTag("close-program"))
                }
                if (foreground?.running != false && !target.session.ended) {
                    CopyText(t(R.string.close_busy), color = ink.warning)
                }
                if (drafts.isNotEmpty()) {
                    CopyText(t(R.string.close_unsaved_files, drafts.joinToString("\n")),
                        Modifier.testTag("close-unsaved-files"), color = ink.warning)
                }
                Text(if (include) pluralStringResource(R.plurals.terminal_close_helpers, helpers.size, helpers.size)
                    else t(R.string.terminal_close_warn))
                if (helpers.isNotEmpty()) {
                    Toggle(t(R.string.close_helpers, helpers.size), include, Modifier.testTag("close-helpers"),
                        subtitle = if (!include) t(R.string.close_keep_helpers) else null) { include = it }
                    if (include) originals.filterNotNull().forEach { helper ->
                        CopyText(visibleText(helper.tabTitle), Modifier.testTag("close-helper-${helper.id}"))
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = ::confirm, modifier = Modifier.testTag("confirm-action")) {
                Text(t(if (include) R.string.close_group else R.string.close),
                    color = ink.danger, fontWeight = FontWeight.SemiBold)
            }
        },
        dismissButton = { TextButton(onClick = cancel) { Text(t(R.string.cancel)) } },
        containerColor = ink.layer,
    )
}
