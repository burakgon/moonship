package com.bgnresearch.moonship.kit

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.sheetEdge
import com.bgnresearch.moonship.shortWindow
import com.bgnresearch.moonship.t
import kotlinx.coroutines.launch

/** A sheet as high as the window that makes something: a task, an issue, a comment. Its head has the way out, what it makes and the
 * blue check that does it ([done] is what TalkBack calls that); only what is between the head and the [foot] scrolls, and the foot
 * stands on the keyboard. What stands in it brings its own margins, as on a page.
 *
 * Whoever holds the words says with [unsaved] that leaving would lose them. Then a pull or a press beside the sheet does nothing, and
 * the ✕ and Back ask first. Words that are kept as a draft need no question. While it is [busy] the check takes no second press, and
 * the way out stays open. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun MakeSheet(title: String, done: String, onDone: () -> Unit, leave: () -> Unit, tag: String = "make", ready: Boolean = true, busy: Boolean = false,
    unsaved: Boolean = false, question: String = t(R.string.kit_discard_title), foot: (@Composable ColumnScope.() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit) {
    val state = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))
    val scope = rememberCoroutineScope()
    var asking by rememberSaveable { mutableStateOf(false) }
    var going by remember { mutableStateOf(false) }
    // A second press while it goes is not a second way back, and a sheet that was caught on its way down stays.
    fun go() {
        if (going) return
        going = true
        scope.launch { state.hide() }.invokeOnCompletion {
            going = false
            if (!state.isVisible) leave()
        }
    }
    ModalBottomSheet(leave, Modifier.statusBarsPadding().sheetEdge().tagged(tag), state, sheetMaxWidth = Measure.page, sheetGesturesEnabled = !unsaved,
        containerColor = ink.sheet, contentColor = ink.text, dragHandle = null, contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = !unsaved, shouldDismissOnClickOutside = !unsaved)) {
        BackHandler(unsaved) { asking = true }
        val below = WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom)
        Column(Modifier.fillMaxWidth().fillMaxHeight().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
            .then(if (foot == null) Modifier.windowInsetsPadding(below) else Modifier)) {
            Row(Modifier.fillMaxWidth().heightIn(min = if (shortWindow()) Measure.target else Measure.head).padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically) {
                HeadControl(G.X, t(R.string.close), tag = "$tag-close") { if (unsaved) asking = true else go() }
                NameText(title, Modifier.weight(1f).padding(horizontal = 4.dp).semantics { heading() }, style = Type.title, maxLines = 2)
                if (busy) {
                    val under = t(R.string.kit_busy)
                    Box(Modifier.size(Measure.target).tagged("$tag-done").semantics { contentDescription = "$done, $under" }, contentAlignment = Alignment.Center) {
                        TurningRing(size = 22.dp)
                    }
                } else RoundTarget(G.Check, done, if (ready) Brand.blue else Plane.field, if (ready) Brand.onBlue else ink.text, Modifier, "$tag-done", ready,
                    chosen = null, onDone)
            }
            BodyAndFoot(Modifier.weight(1f).fillMaxWidth(), fill = true, foot = foot?.let { {
                Column(Modifier.fillMaxWidth().footGround(ink.sheet).windowInsetsPadding(below).padding(horizontal = Measure.margin, vertical = Measure.gap), content = it)
            } }) { Column(Modifier.fillMaxWidth().padding(bottom = FOOT_FADE), content = content) }
        }
        if (asking) AskBeside(question, listOf(Answer(t(R.string.kit_discard), "$tag-discard") { go() }), { asking = false }, tag = "$tag-ask")
    }
}
