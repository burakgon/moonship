package com.bgnresearch.moonship.kit

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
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

/** A sheet as high as the window whatever it holds, for a list that is searched or lines that are chosen from: nothing in it moves while it reads and while words
 * are typed. [about] stands under its [title], and at the [end] of its head what else can be done with it. What it holds can put it away as its ✕ does; that does
 * what [cross] says first, where putting it away otherwise is not the same. One that shows what lies behind a row of its own has the way [back] in the ✕'s place. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun WholeSheet(title: String, leave: () -> Unit, tag: String, about: String? = null, cross: () -> Unit = {}, back: (() -> Unit)? = null, end: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.(go: () -> Unit) -> Unit) {
    val state = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))
    val scope = rememberCoroutineScope()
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
    ModalBottomSheet(leave, Modifier.statusBarsPadding().sheetEdge().testTag("$tag-sheet"), state, sheetMaxWidth = Measure.page, containerColor = ink.sheet,
        contentColor = ink.text, dragHandle = null, contentWindowInsets = { WindowInsets(0, 0, 0, 0) }, properties = ModalBottomSheetProperties(shouldDismissOnBackPress = back == null)) {
        BackHandler(back != null) { back?.invoke() }
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))) {
            Row(Modifier.yields().fillMaxWidth().heightIn(min = if (shortWindow()) Measure.target else Measure.head).padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically) {
                if (back == null) HeadControl(G.X, t(R.string.close), tag = "$tag-close") { cross(); go() } else HeadControl(G.ChevronLeft, t(R.string.back), tag = "$tag-back", onClick = back)
                Column(Modifier.weight(1f).padding(horizontal = 4.dp).semantics(mergeDescendants = true) { heading() }) {
                    NameText(title, style = Type.title, maxLines = 2)
                    if (about != null) NameText(about, color = ink.muted, style = Type.second, maxLines = 1)
                }
                end?.invoke()
            }
            content(::go)
        }
    }
}
