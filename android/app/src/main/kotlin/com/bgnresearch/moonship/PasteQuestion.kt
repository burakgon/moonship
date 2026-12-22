package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.tagged

/** Where a text goes that is pasted at a Terminal. */
internal enum class PasteWay {
    /** Into the program's line. */
    Line,
    /** Into the command's field: several lines could each run as they come, and there they are read first. So does all that comes while that
     * field is open, and what holds characters that do not show, for the line over it tells of them. */
    Field,
    /** It is asked about: that is more than anyone reads through in a field. */
    Question;

    companion object {
        /** [writing] while the command's field is open. */
        fun of(text: String, writing: Boolean): PasteWay = when {
            !writing && !text.hasSeveralLines() && !HiddenCharacters.any(text) -> Line
            text.length > 16 * 1024 -> Question
            else -> Field
        }
    }
}

/** A text that is asked about before it goes into the program, pinned to where it was pasted. With another tab in front, another connection
 * or another screen it is no longer [current], and goes nowhere. */
internal class PasteTarget(val target: Target, val text: String) {
    val session get() = target.session
    private val epoch = session.inputEpoch
    val current get() = target.selected && session.inputEpoch == epoch && session.acceptsInput &&
        session.screen?.isClosed == false && session.view?.screen === session.screen && session.view?.awaitingScreen == false
    /** Each of its lines can run as it comes: the program takes them for typing. */
    val runs get() = text.hasSeveralLines() && session.screen?.takeUnless { it.isClosed }?.bracketedPaste != true
}

/** What is asked over the Terminal in front. */
@Composable
internal fun TerminalQuestions(state: WorkspaceState) {
    state.link?.let { WebReview(it) { state.link = null } }
    val paste = state.paste ?: return
    val cancel = { if (state.paste === paste) state.paste = null }
    PasteQuestion(paste, cancel) {
        if (state.paste !== paste) return@PasteQuestion
        cancel()
        if (!paste.current || !paste.session.paste(paste.text)) state.host.notice = R.string.target_changed
    }
}

/** Whether a long text goes into the program: the whole of it to look through, where it goes, and that its lines would run, if they would. */
@Composable
private fun PasteQuestion(paste: PasteTarget, cancel: () -> Unit, approve: () -> Unit) {
    if (!paste.current) {
        LaunchedEffect(paste) {
            cancel()
            paste.target.host.notice = R.string.target_changed
        }
        return
    }
    var runs by remember(paste) { mutableStateOf(paste.runs) }
    // A press that was meant for what stood there before says yes to nothing.
    val settled = remember(paste, runs) { Settled().apply { stands(Offset.Zero) } }
    val first = remember(paste) { FocusRequester() }
    val place = "${visibleText(paste.target.host.profile.name)} · ${visibleText(paste.session.tabTitle)}"
    // It stays in sight while the text is read, where there is room for both.
    val pinned = LocalWindowInfo.current.containerDpSize.height >= 640.dp && !largeText
    AlertDialog(cancel, title = {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            NameText(t(if (runs) R.string.paste_confirm else R.string.paste_question), style = Type.title)
            if (pinned) NameText(place, color = ink.muted)
        }
    }, text = {
        PasteContents(paste) {
            if (!pinned) NameText(place, color = ink.muted)
            if (runs) NameText(t(R.string.paste_warning), color = ink.warning)
        }
    }, confirmButton = {
        DialogAnswer(t(if (runs) R.string.paste_anyway else R.string.paste), "confirm-action", if (runs) ink.danger else Brand.word) {
            // The program can have changed how it takes them since: then that is said first.
            if (paste.runs && !runs) runs = true else if (settled.now) approve()
        }
    }, dismissButton = {
        // A Return that was meant for the program answers with this one.
        Box(Modifier.focusRequester(first)) { DialogAnswer(t(R.string.cancel), "paste-cancel", onClick = cancel) }
        LaunchedEffect(first) { first.requestFocus() }
    }, modifier = Modifier.tagged("paste-question"))
}

/** The text as it is, in pieces of which each fits one layout, however long it is. What does not show stands in it by its number. */
@Composable
private fun PasteContents(paste: PasteTarget, heading: @Composable () -> Unit) {
    val preview = remember(paste) { PastePreview(paste.text) }
    val bytes = remember(paste) { paste.text.encodeToByteArray().size }
    LazyColumn(Modifier.fillMaxWidth().tagged("paste-blocks")) {
        item("heading") {
            Column(Modifier.padding(bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                heading()
                if (preview.escaped) NameText(t(R.string.paste_hidden), color = ink.muted)
                NameText(t(R.string.paste_length, bytes), color = ink.muted)
            }
        }
        items(preview.size) { index ->
            val top = if (index == 0) Measure.corner else 0.dp
            val end = if (index == preview.size - 1) Measure.corner else 0.dp
            Text(remember(preview, index) { preview[index] }, Modifier.fillMaxWidth().background(Plane.field, RoundedCornerShape(top, top, end, end))
                .padding(start = Measure.inset, top = top, end = Measure.inset, bottom = end).tagged(if (index == 0) "paste-preview" else ""),
                color = ink.text, style = Type.code.copy(textDirection = TextDirection.Ltr))
        }
        item("tail") { NameText(t(R.string.paste_end), Modifier.padding(top = 12.dp), ink.muted) }
    }
}
