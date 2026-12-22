package com.bgnresearch.moonship

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.dp

/** A window lower than this gives its height to the work: one line at the top, a thinner key bar, a composer of one
 * row (a folding phone's cover, a phone on its side). The keyboard does not change it. */
@Composable
internal fun shortWindow(): Boolean = LocalConfiguration.current.screenHeightDp < 720

/** The keyboard up in a window that leaves under 300 dp above it (a phone on its side): the conversation and the field have
 * what little room there is, and what stands over the field (the strip, the plan's line, the waiting messages) waits under
 * the keyboard until it goes down. An approval or a question stays. */
@Composable
internal fun crowdedWhileWriting(): Boolean {
    val density = LocalDensity.current
    val ime = WindowInsets.ime.getBottom(density)
    if (ime <= 0) return false
    val height = LocalWindowInfo.current.containerSize.height
    return with(density) { (height - ime).toDp() } < 300.dp
}
