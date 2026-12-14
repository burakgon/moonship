package com.bgnresearch.moonship

import android.icu.text.MeasureFormat
import android.icu.util.Measure
import android.icu.util.MeasureUnit
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.UsageReport
import java.text.NumberFormat

@Composable
internal fun UsageView(report: UsageReport, program: AgentProgram) {
    val locale = LocalConfiguration.current.locales[0]
    val count = remember(locale) { NumberFormat.getIntegerInstance(locale) }
    val percent = remember(locale) { NumberFormat.getPercentInstance(locale).apply { maximumFractionDigits = 1 } }
    val period = remember(locale) { MeasureFormat.getInstance(locale, MeasureFormat.FormatWidth.SHORT) }
    val samples = report.samples
    if (samples.isEmpty() && report.windows.isEmpty()) {
        CopyText(t(R.string.usage_empty, program.label))
        return
    }
    if (report.windows.isNotEmpty()) {
        Section(t(R.string.usage_quota))
        Group {
            for ((index, window) in report.windows.withIndex()) {
                if (index != 0) Rule(18.dp)
                val duration = when {
                    window.minutes % 1440 == 0 -> Measure(window.minutes / 1440, MeasureUnit.DAY)
                    window.minutes % 60 == 0 -> Measure(window.minutes / 60, MeasureUnit.HOUR)
                    else -> Measure(window.minutes, MeasureUnit.MINUTE)
                }
                val color = if (window.percent >= 90.0) ink.warning else ink.tint
                Column(Modifier.fillMaxWidth().padding(18.dp, 15.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(t(R.string.usage_window, period.format(duration)), Modifier.weight(1f), fontWeight = FontWeight.Medium)
                        Text(percent.format(window.percent / 100), color = color, fontWeight = FontWeight.SemiBold)
                    }
                    LinearProgressIndicator(progress = { window.percent.toFloat() / 100f },
                        modifier = Modifier.fillMaxWidth(), color = color)
                    val reset = window.reset
                    CopyText(if (reset != null) t(R.string.usage_reset, atTime(reset))
                        else t(R.string.usage_read, atTime(window.time)))
                }
            }
        }
    }
    if (samples.isNotEmpty()) {
        Section(t(R.string.usage_title))
        var selected by remember(report) { mutableIntStateOf(-1) }
        val sample = samples.getOrNull(selected)
        val maximum = samples.maxOf { it.total }
        val summary = if (sample == null) samples else listOf(sample)
        Group {
            Column(Modifier.fillMaxWidth().padding(18.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                val caption = when {
                    sample != null -> atTime(sample.time)
                    samples.size == 1 -> t(R.string.usage_one)
                    else -> t(R.string.usage_total, samples.size)
                }
                CopyText(caption)
                Text(count.format(summary.sumOf { it.total }), fontSize = 32.sp, fontWeight = FontWeight.SemiBold,
                    lineHeight = 39.sp, color = ink.tint)
                val scroll = rememberScrollState()
                LaunchedEffect(report) { scroll.scrollTo(scroll.maxValue) }
                Row(Modifier.fillMaxWidth().horizontalScroll(scroll).padding(vertical = 8.dp),
                    verticalAlignment = Alignment.Bottom) {
                    for ((index, item) in samples.withIndex()) {
                        val active = sample === item
                        val title = t(R.string.usage_sample, index + 1, atTime(item.time), count.format(item.total))
                        val brush = if (active || sample == null) Brush.verticalGradient(listOf(ink.end, ink.tint))
                            else Brush.verticalGradient(listOf(ink.tint.copy(0.27f), ink.tint.copy(0.19f)))
                        Box(
                            Modifier.size(48.dp, 116.dp).clip(RoundedCornerShape(10.dp)).testTag("usage-sample-$index")
                                .semantics { contentDescription = title }
                                .selectable(active, role = Role.RadioButton) { selected = if (active) -1 else index }
                                .padding(horizontal = 6.dp), contentAlignment = Alignment.BottomCenter,
                        ) {
                            Box(Modifier.fillMaxWidth().height((112f * item.total / maximum).coerceAtLeast(5f).dp)
                                .clip(RoundedCornerShape(8.dp)).background(brush))
                        }
                    }
                }
                if (selected >= 0) TextButton({ selected = -1 }, Modifier.testTag("usage-total")) {
                    Text(t(R.string.usage_all))
                } else CopyText(t(R.string.usage_select))
            }
            for ((label, amount) in listOf(
                R.string.usage_input to summary.sumOf { it.input }, R.string.usage_cached to summary.sumOf { it.cached },
                R.string.usage_output to summary.sumOf { it.output },
            )) {
                Rule(18.dp)
                Row(Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 13.dp)) {
                    Text(t(label), Modifier.weight(1f), color = ink.muted)
                    Text(count.format(amount), fontWeight = FontWeight.Medium)
                }
            }
        }
    }
    CopyText(t(R.string.usage_source))
    CopyText(t(R.string.library_privacy))
}
