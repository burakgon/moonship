package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue

/** Whether [waiting] has held for four seconds: then a page says it is still reading from GitHub. */
@Composable
internal fun slow(waiting: Boolean): Boolean {
    var long by remember { mutableStateOf(false) }
    LaunchedEffect(waiting) {
        long = false
        if (waiting) {
            kotlinx.coroutines.delay(4_000)
            long = true
        }
    }
    return waiting && long
}
