package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.bgnresearch.moonship.bridge.ControlKey
import com.bgnresearch.moonship.bridge.ControlKind
import com.bgnresearch.moonship.bridge.ControlPacket

@Composable
internal fun LiveButtons(playback: LivePlayback, tools: LiveTools, pad: Boolean) {
    val input = playback.input
    if (input == null) {
        Column(Modifier.widthIn(max = 450.dp).fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            playback.notice?.let { issue ->
                val label = when (issue) {
                    InputNotice.Stopped -> R.string.live_control_stopped
                    InputNotice.Window -> R.string.live_control_window
                    InputNotice.Unconfirmed -> R.string.live_control_lost
                }
                Row(Modifier.testTag("live-notice").clip(RoundedCornerShape(16.dp)).background(ink.raised)
                    .padding(start = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    if (issue == InputNotice.Stopped) Glyph(G.Eye) else Glyph(G.TriangleExclamationPoint, tint = ink.warning)
                    Text(t(label), Modifier.weight(1f).padding(vertical = 10.dp).semantics { liveRegion = LiveRegionMode.Polite },
                        style = MaterialTheme.typography.bodySmall)
                    Tool(G.X, t(R.string.close), Modifier.testTag("live-notice-close")) { playback.notice = null }
                }
            }
            if (playback.mayControl) {
                Action(t(R.string.live_take), Modifier.testTag("live-control"), icon = G.MousePointerClick,
                    busy = playback.requesting, enabled = !playback.requesting) { playback.takeControl() }
            } else Row(Modifier.testTag("live-view-only").padding(9.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Glyph(G.Eye, tint = ink.muted)
                Text(t(R.string.live_view_only), color = ink.muted)
            }
        }
        return
    }
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 5.dp),
        contentAlignment = Alignment.Center) {
        val wide = maxWidth >= 410.dp && !largeText
        Row(Modifier.clip(RoundedCornerShape(24.dp)).background(ink.layer).padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            if (wide) {
                Text(t(R.string.live_control), Modifier.padding(horizontal = 12.dp), color = ink.good,
                    style = MaterialTheme.typography.labelLarge)
            }
            Row(Modifier.weight(1f, fill = false).horizontalScroll(rememberScrollState())) {
                Tool(if (pad) G.Pointer else G.Touchpad, t(if (pad) R.string.live_touch else R.string.live_enable_pad),
                    Modifier.testTag("live-toggle-pad"), active = pad) {
                    tools.pointer.cancel()
                    tools.typing = false
                    tools.drag = false
                    tools.pad = !pad
                }
                Tool(G.Hand, t(if (tools.drag) R.string.live_scroll else R.string.live_drag),
                    Modifier.testTag("live-drag"), active = tools.drag) {
                    tools.drag = !tools.drag
                    if (tools.drag) tools.pad = false
                }
                Tool(if (tools.typing) G.KeyboardOff else G.Keyboard,
                    t(if (tools.typing) R.string.live_hide_keyboard else R.string.live_type),
                    Modifier.testTag("live-keyboard"), active = tools.typing) { tools.typing = !tools.typing }
                Tool(G.Command, t(R.string.live_keys), Modifier.testTag("live-keys")) { tools.keys = true }
            }
            Tool(G.CircleStop, t(R.string.live_release), Modifier.testTag("live-release"),
                color = ink.danger) { playback.stopControl() }
        }
    }
}

@Composable
internal fun LiveKeyboard(input: LiveControl, tools: LiveTools) {
    fun submit() {
        val packet = ControlPacket(ControlKind.Type, text = tools.draft)
        if (packet.valid && input.send(packet)) tools.draft = ""
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Field(tools.draft, t(R.string.live_input), Modifier.weight(1f).testTag("live-text"),
            focus = true, submit = ::submit, invalid = tools.draft.length > 512) {
            if (it.length <= 4096 && '\u0000' !in it) tools.draft = it
        }
        Tool(G.Send, t(R.string.live_send), Modifier.testTag("live-send"),
            enabled = ControlPacket(ControlKind.Type, text = tools.draft).valid, onClick = ::submit)
    }
}

@Composable
private fun ControlKey.title() = when (this) {
    ControlKey.Enter -> "Return"
    ControlKey.Escape -> "Esc"
    ControlKey.Delete -> "Delete"
    ControlKey.Tab -> "Tab"
    ControlKey.Up -> t(R.string.live_up)
    ControlKey.Down -> t(R.string.live_down)
    ControlKey.Left -> t(R.string.live_left)
    ControlKey.Right -> t(R.string.live_right)
    ControlKey.Space -> t(R.string.live_space)
    ControlKey.Copy -> t(R.string.copy)
    ControlKey.Paste -> t(R.string.live_paste)
    ControlKey.Undo -> t(R.string.undo)
    ControlKey.SelectAll -> t(R.string.live_select_all)
}

@Composable
internal fun LiveKeys(input: LiveControl, close: () -> Unit) {
    Sheet(t(R.string.live_keys), close) {
        val groups = listOf(
            listOf(ControlKey.Enter, ControlKey.Escape, ControlKey.Tab, ControlKey.Delete, ControlKey.Space),
            listOf(ControlKey.SelectAll, ControlKey.Copy, ControlKey.Paste, ControlKey.Undo),
            listOf(ControlKey.Left, ControlKey.Up, ControlKey.Down, ControlKey.Right),
        )
        for (group in groups) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (key in group) OutlinedButton(
                    onClick = { input.send(ControlPacket(ControlKind.Key, key = key)) },
                    modifier = Modifier.testTag("live-key-${key.name}").heightIn(min = 48.dp),
                ) {
                    val icon = when (key) {
                        ControlKey.Left -> G.ArrowLeft
                        ControlKey.Up -> G.ArrowUp
                        ControlKey.Down -> G.ArrowDown
                        ControlKey.Right -> G.ArrowRight
                        else -> null
                    }
                    val label = key.title()
                    if (icon != null) Glyph(icon, Modifier.semantics { contentDescription = label }) else Text(label)
                }
            }
        }
        Action(t(R.string.done), Modifier.testTag("live-keys-done"), onClick = close)
    }
}

@Composable
internal fun LivePad(playback: LivePlayback, input: LiveControl, tools: LiveTools) {
    val pointer = tools.pointer
    val header = playback.header ?: return
    fun move(dx: Float, dy: Float): Boolean {
        pointer.cancel()
        pointer.place(pointer.point + Offset(dx, dy))
        return input.send(pointer.point.packet(ControlKind.Move))
    }
    fun click(kind: ControlKind) = input.send(pointer.point.packet(kind))
    val title = t(R.string.live_pad)
    val hint = t(R.string.live_pad_note)
    val steps = listOf(
        CustomAccessibilityAction(t(R.string.live_move_up)) { move(0f, -.035f) },
        CustomAccessibilityAction(t(R.string.live_move_down)) { move(0f, .035f) },
        CustomAccessibilityAction(t(R.string.live_move_left)) { move(-.035f, 0f) },
        CustomAccessibilityAction(t(R.string.live_move_right)) { move(.035f, 0f) },
    )
    BoxWithConstraints(Modifier.fillMaxSize().padding(horizontal = 12.dp, vertical = 5.dp)) {
        val tall = maxHeight >= 205.dp && !largeText
        val buttons = maxHeight >= 88.dp
        Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            if (tall) Row(Modifier.fillMaxWidth().height(40.dp), verticalAlignment = Alignment.CenterVertically) {
                Glyph(G.Touchpad)
                Text(title, Modifier.weight(1f).padding(start = 8.dp), style = MaterialTheme.typography.titleSmall)
                Center(pointer, input)
            }
            val shape = RoundedCornerShape(21.dp)
            Box(Modifier.fillMaxWidth().weight(1f).clip(shape)
                .background(Brush.verticalGradient(listOf(ink.raised, ink.layer))).border(1.dp, ink.hairline, shape),
                contentAlignment = Alignment.Center) {
                if (tall) Text(hint, Modifier.padding(horizontal = 18.dp).clearAndSetSemantics {},
                    style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center, color = ink.muted)
                else Glyph(G.Touchpad, tint = ink.quiet)
                AndroidView(factory = { LiveTouch(it, true) },
                    modifier = Modifier.fillMaxSize().testTag("live-pad").semantics {
                        contentDescription = "$title. $hint"
                        customActions = steps
                        onClick { click(ControlKind.Click) }
                        onLongClick { click(ControlKind.AlternateClick) }
                    }, onRelease = { it.reset() }) {
                    it.bind(pointer, header, input, false, null)
                }
            }
            if (buttons) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                fun press(kind: ControlKind) {
                    if (pointer.anchor == null) {
                        pointer.cancel()
                        click(kind)
                    }
                }
                PadButton(R.string.live_click, G.MousePointerClick, Modifier.weight(1f).testTag("live-pad-click")) {
                    press(ControlKind.Click)
                }
                if (!tall) Center(pointer, input)
                PadButton(R.string.live_alternate, G.Mouse, Modifier.weight(1f).testTag("live-pad-right")) {
                    press(ControlKind.AlternateClick)
                }
            }
        }
    }
}

@Composable
private fun Center(pointer: ScreenPointer, input: LiveControl) {
    Tool(G.Crosshair, t(R.string.live_pointer_center), Modifier.testTag("live-center")) {
        pointer.reset()
        input.send(pointer.point.packet(ControlKind.Move))
    }
}

@Composable
private fun PadButton(title: Int, icon: G, modifier: Modifier, press: () -> Unit) {
    val label = t(title)
    BoxWithConstraints(modifier.height(48.dp).clip(RoundedCornerShape(16.dp)).background(ink.raised)
        .clickable(role = Role.Button, onClick = press), contentAlignment = Alignment.Center) {
        if (maxWidth >= 112.dp && !largeText) Text(label, style = MaterialTheme.typography.labelLarge)
        else Glyph(icon, Modifier.semantics { contentDescription = label })
    }
}
