package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.tagged

@Composable
internal fun ReviewScreen(fleet: Fleet, page: ReviewPage) = Review(fleet, page, listOf(page), page, { page.back(fleet) }) { part, file -> part.preview(file) }

/** What one turn changed in several repositories. */
@Composable
internal fun TurnScreen(fleet: Fleet, page: TurnPage) = Review(fleet, page.shown, page.parts, page, { page.back(fleet) }, page::preview)

/** [page] is the one of [all] whose file is in sight: each is about one repository, and all of them lie in [panel]. */
@Composable
private fun Review(fleet: Fleet, page: ReviewPage, all: List<ReviewPage>, panel: Panel, back: () -> Unit, open: (ReviewPage, Change) -> Unit) {
    val host = page.host
    BackHandler(page.inside, back)
    // What was read over another connection can be acted on no more: it is read again.
    LaunchedEffect(panel, host.connectionId, host.interactive) { if (host.interactive) for (one in all) if (!one.anchor.valid || one.repo == null) one.refresh() }
    val viewed = page.detail
    val edit = page.comment
    when {
        edit != null -> ReviewEditor(page, edit)
        page.bare || page.notesVisible -> ReviewNotes(fleet, page, back)
        page.focus != null -> if (viewed != null) PatchScreen(fleet, page, viewed, expanded = false, back) else {
            val path = visibleText(page.focus)
            Column(Modifier.fillMaxSize()) {
                val subtitle = listOfNotNull(page.within, path.substringBeforeLast('/', "").ifEmpty { null }).joinToString(" · ").ifEmpty { null }
                PageHead(path.substringAfterLast('/'), subtitle = subtitle, back = back)
                ReviewPlace(fleet, page, Modifier.weight(1f))
            }
        }
        else -> TwoPanes(
            showDetail = viewed != null,
            master = { ChangeList(fleet, page, all, back, open) },
            detail = { expanded ->
                if (viewed != null) PatchScreen(fleet, page, viewed, expanded, back)
                else Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Glyph(G.Diff, size = 42.dp, tint = ink.quiet)
                        Spacer(Modifier.height(14.dp))
                        CopyText(t(R.string.review_select))
                    }
                }
            },
        )
    }
}

/** What stands where a file's changes are not there yet, could not be read, or are not there any more. */
@Composable
private fun ReviewPlace(fleet: Fleet, page: ReviewPage, modifier: Modifier = Modifier, again: () -> Unit = page::refresh) {
    val host = page.host
    val connect = connecting(fleet)
    PlaceState(PlaceState.of(host.interactive, host.connecting, able = true, read = page.repo != null, failed = page.problem != null, empty = true),
        visibleText(host.profile.name), modifier, "review-place", { connect(host) }, again, failed = page.status?.let { t(it) }.orEmpty(),
        empty = PlaceWords(t(page.same), icon = G.FileText))
}

/** A file that is staged in part has two diffs: what is not staged of it, and what is. */
@Composable
internal fun Halves(page: ReviewPage) {
    val halves = page.halves
    if (halves.size < 2) return
    Row(Modifier.fillMaxWidth().padding(horizontal = Measure.margin).padding(bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
        for (half in halves) {
            val shown = page.detail?.file?.staged == half.staged
            Box(Modifier.heightIn(min = Measure.target).clip(CircleShape).selectable(shown, page.ready, Role.Tab) { page.preview(half) }
                .tagged(if (half.staged) "diff-staged" else "diff-unstaged"), contentAlignment = Alignment.Center) {
                NameText(t(if (half.staged) R.string.review_staged else R.string.review_working), Modifier.background(if (shown) Plane.field else Plane.ground, CircleShape)
                    .padding(horizontal = Measure.inset, vertical = 7.dp), if (shown) ink.text else ink.muted, ChangesRow.name)
            }
        }
    }
}

@Composable
internal fun NotesTool(page: ReviewPage) {
    if (page.notes.isEmpty() && !page.canRestore) return
    Box {
        Tool(G.MessagesSquare, t(R.string.review_notes) + " · " + page.notes.size,
            Modifier.testTag("review-notes"), enabled = !page.busy) {
            page.problem = null
            page.notesVisible = true
        }
        if (page.notes.isNotEmpty()) Badge(
            Modifier.align(Alignment.TopEnd).padding(top = 6.dp, end = 2.dp),
            containerColor = ink.tint, contentColor = ink.onTint,
        ) { Text(page.notes.size.toString()) }
    }
}

/** The files of a commit of the branch, or of one turn of a chat: of several repositories those of each under its name. */
@Composable
private fun ChangeList(fleet: Fleet, page: ReviewPage, all: List<ReviewPage>, back: () -> Unit, open: (ReviewPage, Change) -> Unit) {
    val several = all.size > 1
    Column(Modifier.fillMaxSize()) {
        Top(visibleText(page.name), listOfNotNull(page.within.takeIf { !several }, page.about).joinToString(" · ").ifEmpty { null },
            { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            NotesTool(page)
        }
        if (if (several) all.none { it.repo != null } else page.repo?.changes.isNullOrEmpty())
            return@Column ReviewPlace(fleet, all.firstOrNull { it.problem != null } ?: page, Modifier.weight(1f)) { all.forEach(ReviewPage::refresh) }
        if (all.any { it.busy }) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (!several) ErrorNote(page.status?.let { t(it) }) { page.refresh() }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(vertical = 10.dp)) {
            for (part in all) {
                val of = part.repository?.takeIf { several }
                val files = part.repo?.changes.orEmpty()
                if (of != null) item("in ${of.id}") {
                    Section(visibleText(of.name), Modifier.padding(horizontal = 11.dp).testTag("change-in-${of.name}"))
                    ErrorNote(part.status?.let { t(it) }) { part.refresh() }
                    if (part.repo != null && files.isEmpty()) CopyText(t(part.same), Modifier.padding(horizontal = 17.dp, vertical = 8.dp))
                }
                items(files, key = { listOfNotNull(of?.id, it.key).joinToString(":") }) { change ->
                    ChangeRow(part, change, part === page && page.detail?.file == change, of?.name) { open(part, change) }
                    Rule(17.dp)
                }
            }
        }
    }
}

/** [within]: the repository it is of, where there are several here. */
@Composable
private fun ChangeRow(page: ReviewPage, file: Change, selected: Boolean, within: String?, open: () -> Unit) {
    val notes = page.matches(file).size
    val tone = when (file.status) {
        'D', 'U' -> ink.danger
        'A', '?' -> ink.good
        else -> ink.tint
    }
    Detail(
        visibleText(file.filename), modifier = Modifier
            .background(if (selected) ink.tint.copy(alpha = 0.09f) else ink.base)
            .testTag("change-${file.staged}-" + listOfNotNull(within, file.path).joinToString(":")),
        subtitle = if (file.from != null) visibleText("${file.from} → ${file.path}")
            else visibleText(file.path).takeIf { it != file.filename },
        enabled = page.ready,
        end = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                if (notes > 0) {
                    Glyph(G.MessagesSquare, size = 15.dp)
                    Text(notes.toString(), fontSize = 12.sp, color = ink.muted)
                }
                Box(Modifier.size(29.dp).background(tone.copy(alpha = 0.1f), RoundedCornerShape(9.dp)),
                    contentAlignment = Alignment.Center) {
                    Text(file.status.toString(), color = tone, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace)
                }
                Glyph(G.ChevronRight, size = 16.dp, tint = ink.quiet)
            }
        },
        onClick = open,
    )
}

@Composable
private fun ReviewEditor(page: ReviewPage, note: ReviewComment) {
    var discard by remember(note.id) { mutableStateOf(false) }
    var expanded by remember(note.id) { mutableStateOf(false) }
    val close = { page.comment = null; page.problem = null }
    fun cancel() {
        if (page.editing != note.text) discard = true else close()
    }
    BackHandler { cancel() }
    Page(t(if (note.text.isEmpty()) R.string.review_add_note else R.string.review_edit_note), ::cancel,
        listOfNotNull(page.within(note), page.host.profile.name).joinToString(" · ")) {
        Group {
            Detail(note.title, icon = G.GitPullRequest, end = { Glyph(if (expanded) G.ChevronUp else G.ChevronDown) }) {
                expanded = !expanded
            }
            if (expanded) SelectionContainer {
                Text(note.quote.substringAfter("\n\n"), Modifier.padding(15.dp), fontFamily = FontFamily.Monospace,
                    fontSize = 13.sp, lineHeight = 18.sp)
            }
        }
        Field(page.editing, t(R.string.review_comment), Modifier.testTag("review-message"),
            single = false, minLines = 4, maxLines = 12, focus = true) {
            if (it.length <= REVIEW_LIMIT) page.editing = it else page.problem = R.string.review_notes_full
        }
        ErrorNote(page.problem?.let { t(it) })
        Action(t(R.string.save), Modifier.testTag("review-save"), G.Check, page.editing.isNotBlank(), onClick = page::saveNote)
    }
    if (discard) Confirm(t(R.string.review_discard), t(R.string.review_discard_hint), t(R.string.compose_discard),
        { discard = false }, danger = true) { discard = false; close() }
}

@Composable
private fun ReviewNotes(fleet: Fleet, page: ReviewPage, back: () -> Unit) {
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.review_notes), page.host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            Tool(G.Undo2, t(R.string.undo), Modifier.testTag("notes-undo"), enabled = page.canRestore) { page.undo() }
        }
        ErrorNote(page.status?.let { t(it) })
        LazyColumn(Modifier.fillMaxWidth().weight(1f), contentPadding = PaddingValues(14.dp),
            verticalArrangement = Arrangement.spacedBy(11.dp)) {
            item { CopyText(t(R.string.review_note_hint)) }
            if (page.notes.isEmpty()) item { CopyText(t(R.string.review_removed)) }
            val workspace = page.workspace
            for ((one, notes) in page.notes.by(workspace)) {
                if (one != null && workspace?.hasSeveral == true) item("in ${one.id}") { Section(visibleText(one.name), Modifier.testTag("notes-in-${one.name}")) }
                items(notes, key = { it.id }) { note ->
                    Group {
                        Detail(note.title, subtitle = note.text, icon = G.MessageSquarePlus,
                            end = {
                                Tool(G.Trash, t(R.string.review_remove), Modifier.testTag("remove-note"), color = ink.danger) {
                                    page.remove(note)
                                }
                            }) { page.edit(note) }
                    }
                }
            }
        }
        if (page.notes.isNotEmpty()) Action(pluralStringResource(R.plurals.review_send, page.notes.size, page.notes.size), Modifier.padding(14.dp).testTag("review-send"),
            G.Bot, enabled = page.ready) { page.hand(fleet) }
    }
}
