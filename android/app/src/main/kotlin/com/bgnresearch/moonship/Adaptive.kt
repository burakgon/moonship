package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.*
import androidx.compose.ui.AbsoluteAlignment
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
    allowSideBySide: Boolean = true,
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
        val stacked = horizontal && start >= 224.dp && maxHeight - gap - start >= 200.dp
        val roomy = maxWidth >= if (largeText) 930.dp else 800.dp
        val side = (vertical || !horizontal && allowSideBySide && roomy) &&
            start >= 300.dp && maxWidth - gap - start >= 320.dp
        val dual = stacked || side
        // A keyboard may cover the lower display completely. Keep a single
        // pane on the larger visible side of a separating hinge in that case.
        val leading = Modifier.align(AbsoluteAlignment.TopLeft)
        val trailing = Modifier.align(AbsoluteAlignment.BottomRight)
        val first = when {
            stacked -> leading.fillMaxWidth().height(start)
            side -> leading.fillMaxHeight().width(start)
            horizontal && start in 0.dp..maxHeight -> {
                val bottom = (maxHeight - start - gap).coerceAtLeast(0.dp)
                if (start >= bottom) leading.fillMaxWidth().height(start) else trailing.fillMaxWidth().height(bottom)
            }
            vertical && start in 0.dp..maxWidth -> {
                val right = (maxWidth - start - gap).coerceAtLeast(0.dp)
                if (start >= right) leading.fillMaxHeight().width(start) else trailing.fillMaxHeight().width(right)
            }
            else -> Modifier.fillMaxSize()
        }
        val second = when {
            stacked -> trailing.fillMaxWidth().height(maxHeight - gap - start)
            side -> trailing.fillMaxHeight().width(maxWidth - gap - start)
            else -> first
        }
        // Keep each subtree at the same composition location. Moving a focused
        // editor between separate Row/Column branches dismisses its IME.
        if (dual || !showDetail) Box(first) { master(dual) }
        if (stacked) HorizontalDivider(leading.absoluteOffset(y = start), thickness = gap, color = ink.hairline)
        if (side) VerticalDivider(leading.absoluteOffset(x = start), thickness = gap, color = ink.hairline)
        if (dual || showDetail) Box(second) { detail(dual) }
    }
}
