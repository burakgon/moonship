package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Conversation

/** "Resume a conversation": those of the project in front, then the others under a heading, found by any words. As tall
 * as the pull request's sheet, so that it keeps its place while it reads and while words are typed. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ResumeSheetScreen(fleet: Fleet, sheet: ResumeSheet) {
    val host = sheet.host
    val book = host.conversations
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = { if (fleet.panel === sheet) fleet.back() }, sheetState = state, containerColor = ink.sheet,
        contentColor = ink.text, modifier = Modifier.sheetEdge().testTag("resume-sheet")) {
        val listing = host.projects.listing
        val typed = sheet.query.text.toString()
        val rows = book.rows
        val belongs = remember(listing, sheet.front) { Belongs.of(listing, sheet.front) }
        val shelf = remember(rows, belongs, typed) { rows?.let { shelf(it, belongs, typed) } }
        val now = remember(rows) { System.currentTimeMillis() }
        // Asked again whenever the computer can be and has told nothing on this connection: after it was offline too.
        LaunchedEffect(book) { snapshotFlow { book.untold }.collect { if (it) book.read() } }
        Column(Modifier.fillMaxWidth().fillMaxHeight(.94f).imePadding()) {
            Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 12.dp)) {
                Text(t(R.string.resume_title), Modifier.semantics { heading() }, fontWeight = FontWeight.SemiBold, fontSize = 19.sp,
                    lineHeight = 24.sp)
                // Which computer, where there is more than one.
                if (fleet.saved.size > 1) Text(visibleText(host.profile.name), fontSize = 13.sp, lineHeight = 17.sp, color = ink.muted,
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            ResumeField(sheet.query)
            // Also while a computer that is back has not yet told what it can.
            val waiting = book.reading || host.interactive && book.rows == null && book.unread == null
            if (waiting) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 10.dp).testTag("resume-reading"))
            val note = sheet.note ?: book.unread
            if (!host.interactive) Box(Modifier.padding(start = 13.dp, end = 13.dp, top = 10.dp).testTag("resume-offline")) {
                ErrorNote(t(R.string.project_offline))
            } else if (note != null) Box(Modifier.padding(start = 13.dp, end = 13.dp, top = 10.dp).testTag("resume-note")) {
                ErrorNote(note.words(), if (note == book.unread) ({ book.read() }) else null)
            }
            LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("resume-rows"),
                contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 6.dp, bottom = 12.dp)) {
                val refused = { said: ResumeNote -> sheet.note = said }
                when {
                    shelf == null -> Unit
                    shelf.here.isEmpty() && shelf.other.isEmpty() -> item("none") {
                        CopyText(t(if (typed.isBlank()) R.string.resume_none else R.string.no_results), Modifier.padding(11.dp))
                    }
                    else -> {
                        items(shelf.here, key = { "${it.agent}/${it.id}" }) { ConversationRow(fleet, host, it, it.program.label, now, refused) }
                        if (shelf.divided) item("other") { Section(t(R.string.resume_other), Modifier.padding(top = 8.dp, bottom = 2.dp)) }
                        items(shelf.other, key = { "${it.agent}/${it.id}" }) {
                            ConversationRow(fleet, host, it, it.program.label + " · " + visibleText(belongs.project(it.folder)), now, refused)
                        }
                    }
                }
            }
        }
    }
}

/** The field of "Open file", on the sheet's own surface. It waits to be touched before the keyboard comes. */
@Composable
private fun ResumeField(query: TextFieldState) {
    val label = t(R.string.resume_search)
    val focus = LocalFocusManager.current
    Row(Modifier.fillMaxWidth().padding(horizontal = 13.dp).clip(RoundedCornerShape(16.dp))
        .background(ink.text.copy(alpha = if (ink.dark) .12f else .07f)).heightIn(min = 52.dp).padding(start = 14.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Glyph(G.Search, tint = ink.muted, size = 19.dp)
        BasicTextField(
            state = query,
            inputTransformation = InputTransformation { if (length > 400) revertAllChanges() },
            modifier = Modifier.weight(1f).testTag("resume-query").semantics { contentDescription = label }
                .padding(horizontal = 10.dp, vertical = 14.dp),
            lineLimits = TextFieldLineLimits.SingleLine,
            textStyle = TextStyle(color = ink.text, fontSize = 16.sp, lineHeight = 21.sp),
            cursorBrush = SolidColor(ink.tint),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false,
                imeAction = ImeAction.Search),
            onKeyboardAction = { focus.clearFocus() },
            decorator = { input ->
                Box {
                    if (query.text.isEmpty()) Text(label, color = ink.quiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    input()
                }
            },
        )
        if (query.text.isNotEmpty()) Tool(G.X, t(R.string.clear), Modifier.testTag("resume-clear")) { query.clearText() }
    }
}

/** One conversation: its title and how long ago, or Open, or Running; under it its agent, and another project's name. A
 * press does what [ConversationBook.press] says; a long press offers a chat or a Terminal, as far as it can. */
@Composable
internal fun ConversationRow(fleet: Fleet, host: Computer, row: Conversation, aside: String, now: Long, refused: (ResumeNote) -> Unit) {
    val book = host.conversations
    val opening = book.opening
    val mine = opening != null && opening.agent == row.agent && opening.id == row.id
    val offers = row.offers
    var menu by remember { mutableStateOf(false) }
    val open = row.terminal != null
    val (end, endSaid) = when {
        open -> t(R.string.resume_open) to t(R.string.resume_open_said)
        row.elsewhere -> t(R.string.resume_running) to t(R.string.resume_running_said)
        else -> ago(now, row.used).let { (unit, count) -> t(unit.words, count) }.let { it to it }
    }
    val asChat = t(R.string.resume_chat)
    val inTerminal = t(R.string.resume_terminal)
    Box {
        Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).clip(RoundedCornerShape(15.dp))
            .combinedClickable(enabled = opening == null, role = Role.Button,
                onLongClick = if (offers.isEmpty()) null else ({ menu = true }),
                onClick = { book.press(fleet, row, refused = refused) })
            .semantics(mergeDescendants = true) {
                if (opening == null) customActions = offers.map { chat ->
                    CustomAccessibilityAction(if (chat) asChat else inTerminal) { book.press(fleet, row, chat, refused); true }
                }
            }
            .testTag("resume-row-${row.id}").padding(horizontal = 11.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.Top) {
                    Text(visibleText(row.title), Modifier.weight(1f), color = if (row.elsewhere) ink.muted else ink.text,
                        fontWeight = FontWeight.SemiBold, fontSize = 15.sp, lineHeight = 20.sp, maxLines = if (largeText) 2 else 1,
                        overflow = TextOverflow.Ellipsis)
                    Spacer(Modifier.width(10.dp))
                    Box(Modifier.heightIn(min = 20.dp), contentAlignment = Alignment.CenterEnd) {
                        if (mine) CircularProgressIndicator(Modifier.size(14.dp).testTag("resume-opening"), strokeWidth = 1.5.dp, color = ink.muted)
                        else Text(end, Modifier.semantics { contentDescription = endSaid }, color = if (open) ink.tint else ink.muted,
                            fontSize = 13.sp, lineHeight = 20.sp, maxLines = 1)
                    }
                }
                Text(aside, color = ink.muted, fontSize = 13.sp, lineHeight = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Menu(menu, { menu = false }) {
            for (chat in offers) Choice(if (chat) G.MessagesSquare else G.SquareTerminal,
                if (chat) R.string.resume_chat else R.string.resume_terminal, if (chat) "resume-as-chat" else "resume-in-terminal") {
                menu = false
                book.press(fleet, row, chat, refused)
            }
        }
    }
}

@Composable
internal fun ResumeNote.words() = when (this) {
    is ResumeNote.Said -> said(words)
    is ResumeNote.Own -> t(words)
}
