package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

@Composable
internal fun DraggableOverlay(top: Boolean = false, content: @Composable (Modifier, (Offset) -> Unit) -> Unit) {
    var position by remember { mutableStateOf<Offset?>(null) }
    var controls by remember { mutableStateOf(IntSize.Zero) }
    BoxWithConstraints(Modifier.fillMaxSize().padding(10.dp)) {
        val right = maxOf(0, constraints.maxWidth - controls.width).toFloat()
        val bottom = maxOf(0, constraints.maxHeight - controls.height).toFloat()
        val start = Offset(right, if (top) 0f else bottom)
        val origin = position ?: start
        val current = Offset(origin.x.coerceIn(0f, right), origin.y.coerceIn(0f, bottom))
        val drag = remember(right, bottom, top) {
            { delta: Offset ->
                val value = (position ?: start) + delta
                position = Offset(value.x.coerceIn(0f, right), value.y.coerceIn(0f, bottom))
            }
        }
        content(Modifier.offset { IntOffset(current.x.roundToInt(), current.y.roundToInt()) }
            .onSizeChanged { controls = it }, drag)
    }
}
