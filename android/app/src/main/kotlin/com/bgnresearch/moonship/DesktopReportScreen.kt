package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChromiumAction
import com.bgnresearch.moonship.bridge.ChromiumNode
import com.bgnresearch.moonship.bridge.ChromiumReport
import com.bgnresearch.moonship.bridge.NodeField
import com.bgnresearch.moonship.bridge.NodeState

internal val ChromiumReport.label get() = when (this) {
    ChromiumReport.Text -> R.string.desktop_text
    ChromiumReport.Picked -> R.string.desktop_picked
    ChromiumReport.Console -> R.string.desktop_console
    ChromiumReport.Network -> R.string.desktop_network
    ChromiumReport.Feedback -> R.string.desktop_feedback
}

internal val ChromiumReport.icon get() = when (this) {
    ChromiumReport.Text -> G.FileText
    ChromiumReport.Picked -> G.MousePointerClick
    ChromiumReport.Console -> G.SquareTerminal
    ChromiumReport.Network -> G.Network
    ChromiumReport.Feedback -> G.MessagesSquare
}

private val ChromiumNode.status get() = when {
    disabled == NodeState.On -> R.string.desktop_off
    readonly == NodeState.On -> R.string.desktop_readonly
    checked == NodeState.Mixed || pressed == NodeState.Mixed -> R.string.desktop_partial
    checked == NodeState.On -> R.string.desktop_on
    pressed == NodeState.On -> R.string.desktop_pressed
    checked == NodeState.Off || pressed == NodeState.Off -> R.string.disabled
    selected == NodeState.On -> R.string.checked
    expanded == NodeState.On -> R.string.desktop_expanded
    expanded == NodeState.Off -> R.string.desktop_collapsed
    else -> null
}

@Composable
internal fun DesktopReportScreen(fleet: Fleet, page: DesktopPage, report: DesktopReport) {
    val context = LocalContext.current
    val site = page.selected?.site.orEmpty().ifEmpty { page.host.profile.name }
    val nodes = remember(report, report.query) {
        val query = report.query.trim()
        if (query.isEmpty()) report.nodes else report.nodes.filter {
            it.name.contains(query, true) || it.role.contains(query, true)
        }
    }
    Column(Modifier.fillMaxSize()) {
        Top(t(report.kind?.label ?: R.string.desktop_elements), site, {
            Tool(G.ArrowLeft, t(R.string.back), Modifier.testTag("desktop-report-back")) {
                page.detail = null
            }
        }) {
            if (report.body.isNotBlank()) Tool(G.Copy, t(R.string.copy)) {
                context.copy(report.body)
                fleet.notice = R.string.copied
            }
        }
        if (report.kind == null) Field(report.query, t(R.string.desktop_filter), Modifier.fillMaxWidth()
            .padding(horizontal = 14.dp, vertical = 7.dp).testTag("desktop-filter"), G.Search) {
            report.query = it.take(256)
        }
        if (nodes.isNotEmpty()) LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(15.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(nodes) { node ->
                val status = node.status?.let { t(it) }
                val enabled = (node.actionable || node.field != null) && page.enabled
                Group {
                    Detail(node.name.ifBlank { node.role }.take(320), Modifier.testTag("desktop-node-${node.id}"),
                        listOfNotNull(node.role, node.id, status).joinToString(" · "),
                        icon = when {
                            node.field != null -> G.Pencil
                            node.actionable -> G.MousePointerClick
                            else -> G.Circle
                        }, enabled = enabled, hint = enabled, onClick = if (enabled) ({ report.select(node) }) else null)
                }
            }
        } else if (report.body.isNotEmpty()) {
            val lines = remember(report) { report.body.lineSequence().flatMap { line ->
                if (line.length > 4096) line.chunked(4096).asSequence() else sequenceOf(line)
            }.toList() }
            SelectionContainer {
                LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp)) {
                    items(lines.size) { i -> Text(lines[i].ifEmpty { " " }, fontSize = 14.sp, lineHeight = 20.sp,
                        fontFamily = FontFamily.Monospace) }
                }
            }
        } else CopyText(t(R.string.desktop_empty), Modifier.padding(20.dp))
    }
    report.editing?.let { node ->
        val dismiss = { report.select(null) }
        if (node.actionable) Sheet(t(R.string.desktop_interact), dismiss) {
            Detail(node.name.ifBlank { node.role }, subtitle = "$site · ${node.role} · ${node.id}",
                icon = G.MousePointerClick)
            node.status?.let { CopyText(t(it)) }
            Action(t(R.string.desktop_click), Modifier.testTag("desktop-click"), G.MousePointerClick,
                enabled = page.enabled) { page.perform(ChromiumAction.Click(node), fleet) }
            Action(t(R.string.desktop_hover), Modifier.testTag("desktop-hover"), G.MousePointer2,
                enabled = page.enabled, secondary = true) { page.perform(ChromiumAction.Click(node, hover = true), fleet) }
        } else if (node.field != null) {
            EditDesktopField(node, site, report, dismiss) { page.perform(it, fleet) }
        }
    }
}

@Composable
private fun EditDesktopField(
    node: ChromiumNode, site: String, report: DesktopReport, dismiss: () -> Unit, send: (ChromiumAction.Edit) -> Unit,
) {
    val option = node.field == NodeField.Option
    val value = report.text
    val action = when {
        option -> R.string.desktop_choose
        value.isEmpty() -> R.string.desktop_clear
        else -> R.string.desktop_replace
    }
    val valid = node.accepts(value)
    if (report.reviewing) {
        Sheet(t(action), { report.reviewing = false }) {
            Detail(node.name, subtitle = "$site · ${node.id}", icon = G.Monitor)
            if (value.isNotEmpty()) SelectionContainer { Text(value, fontFamily = FontFamily.Monospace) }
            CopyText(t(R.string.desktop_text_hint), color = ink.warning)
            Action(t(action), Modifier.testTag("desktop-edit-confirm"), G.Check,
                enabled = valid && report.text == value) { send(ChromiumAction.Edit(node, value)) }
        }
    } else Sheet(t(R.string.desktop_edited), dismiss) {
        Detail(node.name, subtitle = "$site · ${node.id}", icon = G.TextCursorInput)
        Field(value, t(if (option) R.string.desktop_option else R.string.desktop_value),
            Modifier.testTag("desktop-field"), invalid = value.isNotEmpty() && !valid, focus = true) {
            if (it.length <= 4096) report.text = it
        }
        if (option) CopyText(t(R.string.desktop_option_hint))
        if (value.isNotEmpty() && !valid) ErrorNote(t(R.string.desktop_text_limit))
        CopyText(t(R.string.desktop_text_hint), color = ink.warning)
        Action(t(R.string.continue_action), Modifier.testTag("desktop-edit-review"), G.Check, enabled = valid) {
            report.reviewing = true
        }
    }
}
