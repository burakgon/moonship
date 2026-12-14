package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import kotlin.math.roundToInt

private val KeyFamily.title get() = when (this) {
    KeyFamily.Essentials -> R.string.bar_essentials
    KeyFamily.Navigation -> R.string.bar_navigation
    KeyFamily.Control -> R.string.bar_control
    KeyFamily.Characters -> R.string.bar_characters
    KeyFamily.Functions -> R.string.bar_functions
    KeyFamily.Tools -> R.string.bar_tools
}

@Composable
internal fun KeyBarSettings(fleet: Fleet) {
    val settings = prefs
    val layout = settings.keyLayout
    var first by rememberSaveable { mutableStateOf(true) }
    var family by rememberSaveable { mutableStateOf(KeyFamily.Essentials) }
    var reorder by rememberSaveable { mutableStateOf(false) }
    var reset by rememberSaveable { mutableStateOf(false) }
    BackHandler(reorder) { reorder = false }
    if (reorder) {
        KeyOrder(first) { reorder = false }
    } else Page(t(R.string.bar_title), fleet::back, t(if (first) R.string.bar_side_left else R.string.bar_side_right), tools = {
        Tool(if (first) G.PanelRight else G.PanelLeft,
            t(if (first) R.string.bar_side_right else R.string.bar_side_left)) { first = !first }
        Tool(G.RotateCcw, t(R.string.bar_reset), Modifier.testTag("bar-reset")) { reset = true }
    }) {
        Group {
            Row(Modifier.fillMaxWidth().padding(5.dp).selectableGroup(), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                for (left in listOf(true, false)) {
                    val active = first == left
                    Box(
                        Modifier.weight(1f).heightIn(min = 48.dp).clip(RoundedCornerShape(13.dp))
                            .background(if (active) ink.tint.copy(alpha = .13f) else ink.layer)
                            .testTag(if (left) "bar-left" else "bar-right")
                            .selectable(active, role = Role.Tab) { first = left }.padding(8.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(t(if (left) R.string.bar_side_left else R.string.bar_side_right),
                            color = if (active) ink.tint else ink.muted, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
            Rule(12.dp)
            key(first) { KeyPreview(layout.visible(first)) }
            Rule(12.dp)
            Detail(t(R.string.bar_order), Modifier.testTag("bar-order"), icon = G.ListOrdered) { reorder = true }
        }
        CopyText(t(R.string.bar_split))
        Section(t(R.string.bar_choose))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (group in KeyFamily.entries) {
                FilterChip(family == group, { family = group }, { Text(t(group.title)) },
                    modifier = Modifier.testTag("bar-group-${group.name}"))
            }
        }
        KeyChoices(first, family)
        CopyText(t(R.string.bar_choose_hint))
        Group {
            Toggle(t(R.string.bar_symbols), layout.symbols, icon = G.Command) { settings.keys(layout.copy(symbols = it)) }
            Rule()
            Toggle(t(R.string.keep_keyboard), settings.keepKeyboard, icon = G.Keyboard) { settings.toggle("keepKeyboard", it) }
            Rule()
            Toggle(t(R.string.bar_manual), layout.manual, subtitle = t(R.string.bar_manual_hint), icon = G.KeyboardOff) {
                settings.keys(layout.copy(manual = it))
            }
            Rule()
            Toggle(t(R.string.haptics), settings.haptics, icon = G.Smartphone) { settings.toggle("haptics", it) }
        }
        CopyText(t(R.string.bar_lock_hint))
        Section(t(R.string.bar_repeat))
        Group {
            KeyTiming("delay", t(R.string.bar_delay), layout.delay, 150..800) { settings.keys(layout.copy(delay = it)) }
            Rule(14.dp)
            KeyTiming("horizontal", t(R.string.bar_horizontal), layout.horizontal, 30..220) { settings.keys(layout.copy(horizontal = it)) }
            Rule(14.dp)
            KeyTiming("vertical", t(R.string.bar_vertical), layout.vertical, 30..220) { settings.keys(layout.copy(vertical = it)) }
        }
        CopyText(t(R.string.bar_repeat_hint))
    }
    if (reset) Confirm(t(R.string.bar_reset), t(R.string.bar_reset_body), t(R.string.reset),
        { reset = false }, danger = true) {
        settings.keys(layout.restore())
        reset = false
    }
}

@Composable
private fun KeyPreview(keys: List<BarKey>) {
    val scroll = rememberScrollState()
    var prior by remember { mutableStateOf(keys) }
    LaunchedEffect(keys) {
        val appended = keys.size == prior.size + 1 && keys.dropLast(1) == prior
        prior = keys
        withFrameNanos { }
        scroll.scrollTo(if (appended) scroll.maxValue else 0)
    }
    Row(Modifier.padding(horizontal = 10.dp, vertical = 12.dp).horizontalScroll(scroll)
        .testTag("bar-preview"), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        for (item in keys) {
            val name = item.title()
            Box(Modifier.size(48.dp, 42.dp).background(ink.raised, RoundedCornerShape(11.dp))
                .semantics { contentDescription = name }.padding(4.dp), contentAlignment = Alignment.Center) {
                KeyLegend(item, ink.text)
            }
        }
    }
}

@Composable
private fun KeyChoices(first: Boolean, family: KeyFamily) {
    val settings = prefs
    val layout = settings.keyLayout
    val items = remember(family) { BarKey.all.filter { it.family == family } }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val cols = (maxWidth / (60.dp * LocalDensity.current.fontScale.coerceIn(1f, 1.7f))).toInt().coerceIn(1, 10)
        Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
            for (row in items.chunked(cols)) {
                Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    for (item in row) {
                        val name = item.title()
                        val here = item.id in layout.side(first)
                        val there = item.id in layout.side(!first)
                        val state = t(if (here) R.string.bar_selected else if (there) R.string.bar_other else R.string.bar_hidden)
                        val enabled = layout.canToggle(item.id)
                        Box(
                            Modifier.weight(1f).heightIn(min = 54.dp).clip(RoundedCornerShape(13.dp))
                                .background(if (here) ink.tint.copy(alpha = .13f) else ink.layer)
                                .testTag("bar-add-${item.id}")
                                .semantics { selected = here; contentDescription = name; stateDescription = state }
                                .clickable(enabled = enabled, role = Role.Button) { settings.keys(layout.toggle(first, item.id)) }
                                .padding(5.dp), contentAlignment = Alignment.Center,
                        ) {
                            Box(Modifier.padding(top = 3.dp, bottom = 2.dp)) {
                                KeyLegend(item, if (here) ink.tint else if (!enabled) ink.quiet else ink.text)
                            }
                            if (here || there) Glyph(
                                if (here) G.Check else if (first) G.ArrowRight else G.ArrowLeft,
                                Modifier.align(Alignment.TopEnd), if (here) ink.tint else ink.muted, 12.dp,
                            )
                        }
                    }
                    repeat(cols - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
private fun KeyTiming(id: String, title: String, value: Int, bounds: IntRange, change: (Int) -> Unit) {
    Column(Modifier.padding(horizontal = 8.dp, vertical = 10.dp)) {
        Row(Modifier.padding(horizontal = 9.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f), fontSize = 15.sp, lineHeight = 20.sp)
            Text(t(R.string.time_ms, value), color = ink.tint, fontWeight = FontWeight.Medium, fontSize = 15.sp)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Tool(G.Minus, "$title −", Modifier.testTag("bar-$id-less"), enabled = value > bounds.first) {
                change((value - 10).coerceIn(bounds))
            }
            RangeControl(value.toFloat(), { next ->
                val adjusted = ((next / 10f).roundToInt() * 10).coerceIn(bounds)
                if (adjusted != value) change(adjusted)
            }, Modifier.weight(1f).semantics { contentDescription = title },
                bounds.first.toFloat()..bounds.last.toFloat())
            Tool(G.Plus, "$title +", Modifier.testTag("bar-$id-more"), enabled = value < bounds.last) {
                change((value + 10).coerceIn(bounds))
            }
        }
    }
}

@Composable
private fun KeyOrder(first: Boolean, close: () -> Unit) {
    val settings = prefs
    val keys = settings.keyLayout.visible(first)
    Page(t(R.string.bar_order), close, t(if (first) R.string.bar_side_left else R.string.bar_side_right)) {
        CopyText(t(R.string.bar_order_hint))
        Group {
            for ((index, item) in keys.withIndex()) key(item.id) {
                val name = item.title()
                var travel by remember { mutableFloatStateOf(0f) }
                var height by remember { mutableIntStateOf(1) }
                fun move(delta: Int) {
                    val layout = settings.keyLayout
                    val before = layout.side(first).indexOf(item.id)
                    val target = (before + delta).coerceIn(0, keys.lastIndex)
                    if (target != before) {
                        settings.keys(layout.move(first, item.id, target))
                        if (travel != 0f) travel -= (target - before) * height.toFloat()
                    }
                }
                Row(
                    Modifier.fillMaxWidth().zIndex(if (travel == 0f) 0f else 1f)
                        .graphicsLayer { translationY = travel }.onSizeChanged { height = it.height.coerceAtLeast(1) }
                        .background(if (travel == 0f) ink.layer else ink.raised).padding(vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.size(48.dp).testTag("bar-drag-${item.id}")
                        .pointerInput(item.id) {
                            detectDragGestures(onDragEnd = { travel = 0f }, onDragCancel = { travel = 0f }) { change, offset ->
                                change.consume()
                                travel += offset.y
                                val delta = (travel / height).roundToInt()
                                if (delta != 0) move(delta)
                                travel = travel.coerceIn(-height * .75f, height * .75f)
                            }
                        }, contentAlignment = Alignment.Center) { Glyph(G.GripVertical, tint = ink.quiet) }
                    Box(Modifier.size(48.dp, 40.dp).background(ink.raised, RoundedCornerShape(10.dp)).padding(4.dp),
                        contentAlignment = Alignment.Center) { KeyLegend(item, ink.text) }
                    Text(name, Modifier.weight(1f).padding(horizontal = 9.dp),
                        maxLines = 2, fontSize = 14.sp, lineHeight = 18.sp, overflow = TextOverflow.Ellipsis)
                    Tool(G.ArrowUp, t(R.string.bar_move_earlier, name),
                        Modifier.testTag("bar-earlier-${item.id}"), enabled = index > 0) { move(-1) }
                    Tool(G.ArrowDown, t(R.string.bar_move_later, name),
                        Modifier.testTag("bar-later-${item.id}"), enabled = index < keys.lastIndex) { move(1) }
                }
            }
        }
    }
}
