package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Hint
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.keepsFocus
import com.bgnresearch.moonship.kit.yields
import kotlinx.coroutines.launch

/** "Resume a Conversation": those of the project in front under its name, then the others, found by any words. A press goes on with one,
 * never twice. The sheet is as high as the window whatever it holds, so that nothing in it moves while it reads and while words are
 * typed. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ResumeSheetScreen(fleet: Fleet, sheet: ResumeSheet) {
    val state = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))
    val scope = rememberCoroutineScope()
    var going by remember { mutableStateOf(false) }
    fun leave() { if (fleet.panel === sheet) fleet.back() }
    // A second press while it goes is not a second way back, and a sheet that was caught on its way down stays.
    fun go() {
        if (going) return
        going = true
        scope.launch { state.hide() }.invokeOnCompletion {
            going = false
            if (!state.isVisible) leave()
        }
    }
    ModalBottomSheet(::leave, Modifier.statusBarsPadding().sheetEdge().testTag("resume-sheet"), state, sheetMaxWidth = Measure.page, containerColor = ink.sheet,
        contentColor = ink.text, dragHandle = null, contentWindowInsets = { WindowInsets(0, 0, 0, 0) }) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))) {
            Row(Modifier.yields().fillMaxWidth().heightIn(min = if (shortWindow()) Measure.target else Measure.head).padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically) {
                HeadControl(G.X, t(R.string.close), tag = "resume-close") { go() }
                Column(Modifier.weight(1f).padding(horizontal = 4.dp).semantics(mergeDescendants = true) { heading() }) {
                    NameText(t(R.string.talks_title), style = Type.title, maxLines = 2)
                    // Which computer, where there is more than one.
                    if (fleet.saved.size > 1) NameText(visibleText(sheet.host.profile.name), color = ink.muted, style = Type.second, maxLines = 1)
                }
            }
            ResumeField(sheet.query)
            Box(Modifier.weight(1f).fillMaxWidth()) { Talks(fleet, sheet) }
        }
        // Where no answer came nobody can say that it was not resumed.
        sheet.note?.let { why ->
            AlertDialog(sheet::understood, { DialogAnswer(t(R.string.ok), "resume-understood", onClick = sheet::understood) }, Modifier.testTag("resume-refused"),
                title = if (why is ResumeNote.Said) ({ NameText(t(R.string.talks_refused), style = Type.title) }) else null,
                text = { NameText(why.words(), Modifier.verticalScroll(rememberScrollState()), color = if (why is ResumeNote.Said) ink.muted else ink.text) })
        }
    }
}

/** The conversations that what is typed finds, or why there is none to see. */
@Composable
private fun Talks(fleet: Fleet, sheet: ResumeSheet) {
    val host = sheet.host
    val book = host.conversations
    val listing = host.projects.listing
    val rows = book.rows
    val typed = sheet.query.text.toString().trim()
    val belongs = remember(listing, sheet.front) { Belongs.of(listing, sheet.front) }
    val shelf = remember(rows, belongs, typed) { rows?.let { shelf(it, belongs, typed) } }
    // Asked again whenever the computer can be and has told nothing on this connection: after it was away too.
    LaunchedEffect(book) { snapshotFlow { book.untold }.collect { if (it) book.read() } }
    // What it told on this connection stands also while that is looked at anew, as after the app was out of sight.
    val place = PlaceState.of(host.interactive || rows != null, host.connecting, listing.conversations.takeIf { host.projects.read }, read = rows != null,
        failed = book.unread != null, empty = shelf?.empty != false)
    if (place == PlaceState.Full && shelf != null) {
        Rows(fleet, sheet, shelf, belongs, typed)
        return
    }
    val connect = connecting(fleet)
    PlaceState(place, visibleText(host.profile.name), tag = when (place) {
        PlaceState.Reading -> "resume-reading"
        PlaceState.Dialing, PlaceState.Offline -> "resume-offline"
        PlaceState.Failed -> "resume-unread"
        else -> "resume-none"
    }, connect = { connect(host) }, retry = { book.read() }, failed = book.unread?.words().orEmpty(),
        empty = if (typed.isEmpty()) PlaceWords(t(R.string.resume_none), icon = G.RotateCcwClock) else PlaceWords(t(R.string.home_no_results, typed), icon = G.Search))
}

@Composable
private fun Rows(fleet: Fleet, sheet: ResumeSheet, shelf: Shelf, belongs: Belongs, typed: String) {
    val list = sheet.list
    val keyboard = LocalSoftwareKeyboardController.current
    // Who scrolls looks at the rows.
    LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) keyboard?.hide() } }
    // Other words begin at the first they find; and at its top the list stays there, whatever comes in before the row that was the first.
    val found = typed to (shelf.here.firstOrNull() ?: shelf.other.firstOrNull())?.id
    SideEffect {
        val before = sheet.found
        if (before != found && (before?.first != typed || !list.canScrollBackward)) list.requestScrollToItem(0)
        sheet.found = found
    }
    val page = ListPage(fleet, beside = false, minutes(), remember { OpenRow() }, searching = true, at = { "" }, connect = {})
    val other = t(R.string.resume_other)
    LazyColumn(Modifier.fillMaxSize().fades(16.dp, vertical = true, { if (list.canScrollBackward) 0f else 1f }, { if (list.canScrollForward) 0f else 1f })
        .testTag("resume-rows"), list, contentPadding = PaddingValues(bottom = Measure.margin)) {
        fun LazyListScope.talks(rows: List<Conversation>) = items(rows, key = { it.agent + "/" + it.id }) { talk ->
            TalkLine(page, sheet.host, talk, belongs.project(talk.folder)) { sheet.refused(fleet, it) }
        }
        val front = belongs.front
        if (front != null && shelf.here.isNotEmpty()) item("front") { SectionTitle(visibleText(front), tag = "resume-front") }
        talks(shelf.here)
        if (front != null && shelf.other.isNotEmpty()) item("other") { SectionTitle(other, tag = "resume-other") }
        talks(shelf.other)
    }
}

/** The list's search, over the rows. The keyboard comes once it is touched. */
@Composable
private fun ResumeField(query: TextFieldState) {
    val name = t(R.string.resume_search)
    val focus = remember { FocusRequester() }
    val manager = LocalFocusManager.current
    Row(Modifier.padding(start = Measure.margin, end = Measure.margin, bottom = 8.dp).fillMaxWidth().heightIn(min = Measure.target).background(Plane.field, CircleShape),
        verticalAlignment = Alignment.CenterVertically) {
        BasicTextField(query, Modifier.weight(1f).keepsFocus(query, asks = false, focus).onPreviewKeyEvent { key ->
            if (key.key != Key.Escape) return@onPreviewKeyEvent false
            if (key.type == KeyEventType.KeyDown) if (query.text.isEmpty()) manager.clearFocus() else query.clearText()
            true
        }.semantics { contentDescription = name }.testTag("resume-query"), inputTransformation = InputTransformation { if (length > 400) revertAllChanges() },
            textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue), lineLimits = TextFieldLineLimits.SingleLine,
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Search), onKeyboardAction = { manager.clearFocus() },
            decorator = { words ->
                // Its words begin where those of the rows do.
                Row(Modifier.heightIn(min = Measure.target).padding(start = Measure.inset, end = 8.dp), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                    Glyph(G.Search, tint = ink.muted, size = 18.dp)
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                        if (query.text.isEmpty()) Hint(name)
                        words()
                    }
                }
            })
        if (query.text.isNotEmpty()) HeadControl(G.X, t(R.string.clear), tag = "resume-clear") { query.clearText() }
    }
}

@Composable
internal fun ResumeNote.words() = when (this) {
    is ResumeNote.Said -> said(words)
    is ResumeNote.Own -> t(words)
}
