package com.bgnresearch.moonship

import android.text.format.Formatter
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToLong

@Composable
internal fun PickSurface(page: BrowserPage, source: WebInspection) {
    val tab = source.tab
    LaunchedEffect(source.valid) { if (!source.valid) page.picking = null }
    val target = t(R.string.inspect_center)
    Box(Modifier.widthIn(max = if (tab.viewport == 0) androidx.compose.ui.unit.Dp.Infinity else tab.viewport.dp)
        .fillMaxSize().border(3.dp, ink.tint).testTag("inspect-area")
        .semantics { onClick(target) { page.read(source, .5f, .5f); true } }
        .pointerInput(source) {
            detectTapGestures { point ->
                if (size.width > 0 && size.height > 0) page.read(source,
                    (point.x / size.width).coerceIn(0f, 1f), (point.y / size.height).coerceIn(0f, 1f))
            }
        })
}

@Composable
internal fun WebInspectorSheet(fleet: Fleet, page: BrowserPage, source: WebInspection) {
    val context = LocalContext.current
    val tab = source.tab
    val site = source.page
    val element = source.element
    val destination = source.forAgent
    val close = { page.inspection = null }
    Sheet(t(if (source.pick) R.string.inspect_pick else R.string.inspect_page), close) {
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (!source.valid) ErrorNote(t(R.string.target_changed))
        else if (source.error != null) ErrorNote(source.error?.let { t(it) }) {
            close()
            page.inspect(source.pick)
        }
        if (!source.tab.inspector.isolated) CopyText(t(R.string.inspect_legacy), color = ink.warning)
        if (source.valid && !source.pick) {
            val active = BrowserDebugging.owner === tab
            Group {
                Toggle(t(R.string.inspect_debug), active, subtitle = t(R.string.inspect_debug_note), icon = G.Cable,
                    enabled = active || BrowserDebugging.allowed(tab)) {
                    if (it) source.debug = true else BrowserDebugging.disable(tab)
                }
            }
        }
        if (site != null) {
            Section(t(R.string.inspect_metrics))
            Group {
                InspectionMetric(t(R.string.inspect_first), site.firstByte.duration())
                InspectionMetric(t(R.string.inspect_interactive), site.interactive.duration())
                InspectionMetric(t(R.string.inspect_complete), site.complete.duration())
                InspectionMetric(t(R.string.inspect_resources), site.total.toString())
            }
            Section(t(R.string.inspect_document))
            Group {
                InspectionMetric(t(R.string.inspect_viewport), "${site.width} × ${site.height} px")
                InspectionMetric(t(R.string.inspect_size), "${site.contentWidth} × ${site.contentHeight} px")
                InspectionMetric(t(R.string.inspect_elements), site.elements.toString())
                InspectionMetric(t(R.string.inspect_headings), site.headings.toString())
                InspectionMetric(t(R.string.inspect_missing), site.missing.toString())
                if (site.width < site.contentWidth) Detail(t(R.string.inspect_overflow),
                    icon = G.ArrowRight, tone = ink.warning)
            }
        }
        if (element != null) {
            Section("<${element.tag}>")
            SelectionContainer {
                Text(element.selector, fontFamily = FontFamily.Monospace, fontSize = 14.sp,
                    lineHeight = 19.sp, modifier = Modifier.testTag("inspect-selector"))
            }
            Action(t(R.string.inspect_copy), icon = G.Copy, secondary = true) {
                context.copy(element.selector)
                fleet.notice = R.string.copied
            }
            Group {
                InspectionMetric(t(R.string.inspect_size), element.size)
                InspectionMetric(t(R.string.inspect_font), element.font)
                InspectionMetric(t(R.string.inspect_foreground), element.foreground)
                InspectionMetric(t(R.string.inspect_background), element.background)
            }
        }
        source.summary?.let { text ->
            SelectionContainer { CopyText(source.location) }
            Action(t(R.string.inspect_report_copy), icon = G.Copy, secondary = true) {
                context.copy(text)
                fleet.notice = R.string.copied
            }
            if (destination != null) {
                Section(destination.label)
                Field(source.notes, t(R.string.inspect_note), Modifier.testTag("inspect-notes"), single = false,
                    minLines = 2, maxLines = 5) { source.notes = it.take(4_096) }
                CopyText(t(R.string.inspect_hint))
                Action(t(R.string.inspect_transfer), Modifier.testTag("inspect-transfer"), G.Bot,
                    enabled = !page.busy && destination.valid && source.valid) { source.transfer(fleet) }
            }
        }
        if (site != null && site.resources.isNotEmpty()) {
            Section(t(R.string.inspect_network))
            Group {
                for ((i, resource) in site.resources.withIndex()) {
                    if (i != 0) Rule()
                    Row(Modifier.fillMaxWidth().padding(15.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(resource.kind + if (resource.status == 0) "" else " · ${resource.status}",
                                color = if (resource.status >= 400) ink.warning else ink.text)
                            Text(resource.domain.ifBlank { t(R.string.inspect_here) }, maxLines = 1,
                                overflow = TextOverflow.Ellipsis, color = ink.muted, fontSize = 13.sp)
                        }
                        Column(horizontalAlignment = Alignment.End) {
                            Text(resource.duration.duration())
                            if (resource.bytes > 0) CopyText(Formatter.formatShortFileSize(context, resource.bytes))
                        }
                    }
                }
            }
            CopyText(t(R.string.inspect_resource_limit))
        }
    }
    if (source.debug) Confirm(t(R.string.inspect_debug), t(R.string.inspect_debug_warning), t(R.string.allow),
        { source.debug = false }) {
        source.debug = false
        if (source.valid && page.inspection === source) BrowserDebugging.enable(tab)
    }
}

@Composable
private fun InspectionMetric(title: String, value: String) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 15.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        CopyText(title, Modifier.weight(1f))
        SelectionContainer(modifier = Modifier.weight(1f)) {
            Text(value, fontSize = 14.sp, lineHeight = 18.sp)
        }
    }
}

private fun Double.duration() = if (this > 0) "${roundToLong()} ms" else "—"
