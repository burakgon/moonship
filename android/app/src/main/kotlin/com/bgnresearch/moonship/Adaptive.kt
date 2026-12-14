package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.window.layout.FoldingFeature

/** Compact windows navigate in place. On two displays, keep each pane on
 * its own side of the physical hinge even after insets or the IME move us. */
@Composable
internal fun TwoPanes(
    showDetail: Boolean,
    master: @Composable (expanded: Boolean) -> Unit,
    detail: @Composable (expanded: Boolean) -> Unit,
) {
    val fold = LocalFold.current
    val density = LocalDensity.current
    var origin by remember { mutableStateOf(Offset.Zero) }
    BoxWithConstraints(Modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInWindow() }) {
        val vertical = fold?.orientation == FoldingFeature.Orientation.VERTICAL
        val horizontal = fold?.orientation == FoldingFeature.Orientation.HORIZONTAL
        val gap = with(density) {
            when {
                vertical -> fold.bounds.width().toDp()
                horizontal -> fold.bounds.height().toDp()
                else -> 0.dp
            }
        }.coerceAtLeast(1.dp)
        val start = with(density) {
            when {
                vertical -> (fold.bounds.left - origin.x).toDp()
                horizontal -> (fold.bounds.top - origin.y).toDp()
                else -> (maxWidth * 0.4f).coerceAtMost(480.dp)
            }
        }
        when {
            horizontal && start >= 224.dp && maxHeight - gap - start >= 200.dp -> Column {
                Box(Modifier.fillMaxWidth().height(start)) { master(true) }
                HorizontalDivider(thickness = gap, color = ink.hairline)
                Box(Modifier.weight(1f)) { detail(true) }
            }
            (vertical || maxWidth >= if (largeText) 930.dp else 800.dp) &&
                start >= 300.dp && maxWidth - gap - start >= 320.dp -> Row {
                Box(Modifier.width(start).fillMaxHeight()) { master(true) }
                VerticalDivider(thickness = gap, color = ink.hairline)
                Box(Modifier.weight(1f)) { detail(true) }
            }
            showDetail -> detail(false)
            else -> master(false)
        }
    }
}
