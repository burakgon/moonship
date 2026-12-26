package com.bgnresearch.moonship

import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import com.bgnresearch.moonship.kit.fades
import kotlinx.coroutines.flow.collectLatest

/** "Resume a Conversation": those of the project in front under its name, then the others, found by any words; and under those the ones in which
 * what is typed was said. A press goes on with one, never twice. */
@Composable
internal fun ResumeSheetScreen(fleet: Fleet, sheet: ResumeSheet) {
    // Which computer, where there is more than one.
    WholeSheet(t(R.string.talks_title), { if (fleet.panel === sheet) fleet.back() }, "resume", about = visibleText(sheet.host.profile.name).takeIf { fleet.saved.size > 1 }) {
        SearchField(sheet.query, t(R.string.resume_search), "resume-query", most = 400)
        Box(Modifier.weight(1f).fillMaxWidth()) { Talks(fleet, sheet) }
        sheet.note?.let { NotResumed(it, sheet::understood) }
    }
}

/** Why a conversation was not gone on with. Where no answer came nobody can say that it was not. */
@Composable
internal fun NotResumed(why: ResumeNote, understood: () -> Unit) =
    AlertDialog(understood, { DialogAnswer(t(R.string.ok), "resume-understood", onClick = understood) }, Modifier.testTag("resume-refused"),
        title = if (why is ResumeNote.Said) ({ NameText(t(R.string.talks_refused), style = Type.title) }) else null,
        text = { NameText(why.words(), Modifier.verticalScroll(rememberScrollState()), color = if (why is ResumeNote.Said) ink.muted else ink.text) })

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
    val said = sheet.said.about(typed)
    // Asked again whenever the computer can be and has told nothing on this connection: after it was away too.
    LaunchedEffect(book) { snapshotFlow { book.untold }.collect { if (it) book.read() } }
    // And for what was said, whenever it can be asked for what is typed.
    LaunchedEffect(sheet) {
        snapshotFlow { if (book.able && book.rows != null) SaidSearch.Question(sheet.query.text.toString().trim(), host.connectionId) else null }.collectLatest { question ->
            if (question != null) sheet.said.look(question) { words, from -> ProjectDirectory(host::answerTo).said(words, from) }
        }
    }
    // What it told on this connection stands also while that is looked at anew, as after the app was out of sight.
    val place = PlaceState.of(host.interactive || rows != null, host.connecting, listing.conversations.takeIf { host.projects.read }, read = rows != null,
        failed = book.unread != null, empty = shelf?.empty != false && said.found.isEmpty())
    if (place == PlaceState.Full && shelf != null) {
        Rows(fleet, sheet, shelf, said, belongs, typed)
        return
    }
    if (place == PlaceState.Empty && !rows.isNullOrEmpty() && said.question?.asks == true) return NothingSaid(said, visibleText(host.profile.name)) { fleet.openUpdates(host) }
    val connect = connecting(fleet)
    PlaceState(place, visibleText(host.profile.name), tag = when (place) {
        PlaceState.Reading -> "resume-reading"
        PlaceState.Dialing, PlaceState.Offline -> "resume-offline"
        PlaceState.Failed -> "resume-unread"
        else -> "resume-none"
    }, connect = { connect(host) }, retry = { book.read() }, failed = book.unread?.words().orEmpty(),
        empty = if (typed.isEmpty() || rows.isNullOrEmpty()) PlaceWords(t(R.string.resume_none), icon = G.RotateCcwClock) else PlaceWords(t(R.string.home_no_results, typed), icon = G.Search))
}

@Composable
private fun Rows(fleet: Fleet, sheet: ResumeSheet, shelf: Shelf, said: SaidSearch, belongs: Belongs, typed: String) {
    val list = sheet.list
    val keyboard = LocalSoftwareKeyboardController.current
    // Who scrolls looks at the rows.
    LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) keyboard?.hide() } }
    // Other words begin at the first they find; and at its top the list stays there, whatever comes in before the row that was the first.
    val found = typed to (shelf.here.firstOrNull() ?: shelf.other.firstOrNull() ?: said.found.firstOrNull()?.conversation)?.id
    SideEffect {
        val before = sheet.found
        if (before != found && (before?.first != typed || !list.canScrollBackward)) list.requestScrollToItem(0)
        sheet.found = found
    }
    val page = ListPage(fleet, beside = false, minutes(), remember { OpenRow() }, searching = true, at = { "" }, connect = {})
    val other = t(R.string.resume_other)
    val heard = t(R.string.said_title)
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
        if (said.found.isNotEmpty()) item("said") { SectionTitle(heard, tag = "resume-said") }
        for (one in said.found) itemsIndexed(one.lines, key = { at, _ -> "said/" + one.conversation.agent + "/" + one.conversation.id + "/" + at }) { at, line ->
            SaidLine(page, sheet.host, one.conversation, line, at) { sheet.refused(fleet, it) }
        }
        item("foot") { SaidFoot(said, visibleText(sheet.host.profile.name)) { fleet.openUpdates(sheet.host) } }
    }
}

@Composable
internal fun ResumeNote.words() = when (this) {
    is ResumeNote.Said -> said(words)
    is ResumeNote.Own -> t(words)
}
