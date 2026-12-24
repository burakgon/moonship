package com.bgnresearch.moonship.kit

import android.view.ViewTreeObserver
import android.view.WindowManager.LayoutParams.SOFT_INPUT_MASK_STATE
import android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AlertDialogDefaults
import androidx.compose.material3.BasicAlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogWindowProvider
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t

/** The field of [focus] is written in at once: for a dialog or a sheet that opens with it, called in its content. Its window says that it
 * comes with the keyboard. For a window that says nothing of one the system puts the keyboard away as it comes to the front, and that order
 * can reach the app after the field asked for the keyboard: then there is a caret and nothing to type with. */
@Composable
internal fun WrittenAtOnce(focus: FocusRequester) {
    val view = LocalView.current
    val window = (view.parent as? DialogWindowProvider)?.window
    if (window != null) DisposableEffect(view, window) {
        // The system asks just as the window comes to the front. Said before, it is lost: a sheet sets this itself each time it is composed.
        val front = ViewTreeObserver.OnWindowFocusChangeListener { there ->
            if (there) window.setSoftInputMode(window.attributes.softInputMode and SOFT_INPUT_MASK_STATE.inv() or SOFT_INPUT_STATE_VISIBLE)
        }
        view.viewTreeObserver.addOnWindowFocusChangeListener(front)
        onDispose { view.viewTreeObserver.removeOnWindowFocusChangeListener(front) }
    }
    LaunchedEffect(focus) { focus.requestFocus() }
}

/** Asks for a name in one field. Its words are chosen, so typing replaces them; the keyboard's Done gives the answer. Left empty it
 * means the name the thing has by itself, which stands as the [hint]. A name that was not changed is not saved again.
 *
 * The field begins with [value], the name the thing has, or with [start] where something else was written for it before.
 * [problem] says why a name cannot be taken, or null; "" where nobody needs to be told. Whoever raises this holds it, not the row it is about: the row can go while
 * the name is typed. On a phone on its side the keyboard leaves no room for a dialog: there it is a sheet, with the title and Save
 * in one line over the field. */
@Composable
internal fun NameAlert(title: String, value: String, hint: String, save: (String) -> Unit, dismiss: () -> Unit, tag: String = "name", message: String? = null,
    confirm: String = t(R.string.save), start: String = value, problem: @Composable (String) -> String? = { null }) {
    val field = rememberTextFieldState(start, TextRange(0, start.length))
    val focus = remember { FocusRequester() }
    val name = field.text.toString().trim()
    val wrong = problem(name)
    fun give() {
        if (wrong != null) return
        dismiss()
        if (name != value.trim()) save(name)
    }
    val written: @Composable () -> Unit = {
        WrittenAtOnce(focus)
        Column(verticalArrangement = Arrangement.spacedBy(Measure.gap)) {
            BasicTextField(field, Modifier.fillMaxWidth().focusRequester(focus).semantics {
                contentDescription = title
                if (!wrong.isNullOrEmpty()) error(wrong)
            }.tagged("$tag-field"), textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue), lineLimits = TextFieldLineLimits.SingleLine,
                keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Done), onKeyboardAction = { give() },
                decorator = { words ->
                    Box(Modifier.fillMaxWidth().heightIn(min = Measure.target).background(Plane.field, RoundedCornerShape(Measure.corner))
                        .padding(horizontal = Measure.inset, vertical = 10.dp), contentAlignment = Alignment.CenterStart) {
                        if (field.text.isEmpty()) Text(hint, color = ink.muted, style = Type.body, overflow = TextOverflow.Ellipsis, maxLines = 1)
                        words()
                    }
                })
            if (!wrong.isNullOrEmpty()) NameText(wrong, Modifier.tells(wrong), ink.danger, Type.second)
        }
    }
    val about: @Composable () -> Unit = { if (message != null) NameText(message, color = ink.muted) }
    val high = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.height.toDp() }
    if (high < 480.dp) MakeSheet(title, confirm, ::give, dismiss, tag, ready = wrong == null) {
        Column(Modifier.padding(horizontal = Measure.margin), verticalArrangement = Arrangement.spacedBy(Measure.gap)) {
            written()
            about()
        }
    } else AlertDialog(dismiss, title = { NameText(title, style = Type.title) }, text = {
        Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(Measure.gap)) {
            about()
            written()
        }
    }, confirmButton = { DialogAnswer(confirm, "$tag-save", enabled = wrong == null, onClick = ::give) },
        dismissButton = { DialogAnswer(t(R.string.cancel), "$tag-cancel", onClick = dismiss) }, modifier = Modifier.tagged(tag))
}

/** One way to answer a question that destroys something. */
internal class Answer(val words: String, val tag: String = "", val danger: Boolean = true, val enabled: Boolean = true, val run: () -> Unit)

/** Asks before something is lost: the thing by its name in the [title] ("Delete “Skip idle frames”?"), what goes with it in the [lines],
 * and the answers, red where they destroy. A single one stands beside Cancel; more of them stand under each other, Cancel last, and
 * scroll with the lines where the window is too low for all.
 *
 * It comes where a finger just was, so an answer counts only once it has stood in its place for a moment ([Settled]), and again once lines
 * that came in later have moved it. Cancel, Back and a press beside the question lose nothing and count at once. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AskBeside(title: String, answers: List<Answer>, dismiss: () -> Unit, tag: String = "ask", lines: List<String> = emptyList()) {
    val settled = remember(title, answers.map { it.words }) { Settled() }
    fun give(answer: Answer) {
        if (!settled.now) return
        dismiss()
        answer.run()
    }
    val said: @Composable () -> Unit = {
        // By how high they are, and not by where an answer is: that one goes along where the whole question is scrolled.
        Column(Modifier.onSizeChanged { settled.stands(Offset(0f, it.height.toFloat())) }, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (line in lines) NameText(line, color = ink.muted)
        }
    }
    val only = answers.singleOrNull()
    if (only != null) AlertDialog(dismiss, title = { NameText(title, style = Type.title) },
        text = if (lines.isEmpty()) null else ({ Box(Modifier.verticalScroll(rememberScrollState())) { said() } }),
        confirmButton = { DialogAnswer(only.words, only.tag, if (only.danger) ink.danger else Brand.word, only.enabled) { give(only) } },
        dismissButton = { DialogAnswer(t(R.string.cancel), "$tag-cancel", onClick = dismiss) }, modifier = Modifier.tagged(tag))
    else BasicAlertDialog(dismiss, Modifier.tagged(tag)) {
        Surface(shape = AlertDialogDefaults.shape, color = AlertDialogDefaults.containerColor) {
            Column(Modifier.padding(start = 24.dp, top = 24.dp, end = 24.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(Measure.margin)) {
                NameText(title, Modifier.semantics { heading() }, style = Type.title)
                BodyAndFoot(Modifier.weight(1f, fill = false), gap = if (lines.isEmpty()) 0.dp else 20.dp, fade = 16.dp, foot = {
                    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Measure.gap), horizontalAlignment = Alignment.CenterHorizontally) {
                        for (answer in answers) PlainAnswer(answer.words, tag = answer.tag, danger = answer.danger, enabled = answer.enabled) { give(answer) }
                        DialogAnswer(t(R.string.cancel), "$tag-cancel", onClick = dismiss)
                    }
                }, body = said)
            }
        }
    }
}

/** An answer in a dialog's own row. */
@Composable
internal fun DialogAnswer(words: String, tag: String = "", tint: Color = Brand.word, enabled: Boolean = true, onClick: () -> Unit) =
    TextButton(onClick, Modifier.heightIn(min = Measure.target).tagged(tag), enabled) {
        Text(words, color = if (enabled) tint else ink.muted.copy(alpha = .7f), style = Type.heading, textAlign = TextAlign.Center)
    }
