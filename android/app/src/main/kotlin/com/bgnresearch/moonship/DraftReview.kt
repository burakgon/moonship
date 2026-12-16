package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

@Composable
internal fun DraftReview(writer: DraftWriter?, empty: Boolean, accepts: (DraftBody) -> Boolean) {
    if (writer == null) return
    val center = writer.center
    val token = center.generation ?: return
    val owner = writer.owner() ?: return
    val apply by rememberUpdatedState(accepts)
    LaunchedEffect(writer, token, owner, empty) {
        if (!empty) return@LaunchedEffect
        try {
            val latest = center.archive.recover(token, owner).maxByOrNull { it.date } ?: return@LaunchedEffect
            writer.claim(token, latest) { body -> apply(body) }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            // An unreadable draft cannot replace current text.
        }
    }
}
