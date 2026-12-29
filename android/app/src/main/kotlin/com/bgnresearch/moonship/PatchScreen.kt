package com.bgnresearch.moonship

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.foot
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The file as it is in the working folder, at [line]. */
@Composable
private fun OpenFileTool(fleet: Fleet, page: ReviewPage, view: PatchView, line: Int? = null) {
    if (page.terminal.raw || view.repo.readOnly) return
    val current = ExactFile(page.repository?.folder ?: page.anchor.folder, view.repo.root, view.file.path, line ?: 1)
    val session = page.terminal
    Tool(G.FileCode, t(R.string.doc_open_working), Modifier.testTag("open-project-file"),
        enabled = page.ready && session.active && !session.ended && session.facts.folder.startsWith('/')) {
        if (session.host.sessions[session.id] === session && session.active) fleet.open(ProjectFilesPage(session, current, repository = page.repository?.beyond(session)))
    }
}

private fun Context.lineLabel(line: PatchLine) = getString(
    if (line.kind == PatchKind.Deletion) R.string.review_original_line else R.string.review_line, line.number ?: 0,
)

@Composable
internal fun PatchScreen(fleet: Fleet, page: ReviewPage, view: PatchView, expanded: Boolean, back: () -> Unit) {
    view.picture?.let { picture ->
        return ChangedPictureScreen(page, view, picture, expanded, { NotesTool(page); if (!picture.isGone) OpenFileTool(fleet, page, view) }, back)
    }
    val patch = view.patch
    val file = view.file
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val list = rememberLazyListState()
    val mode = if (view.repo.readOnly) visibleText(view.repo.branch)
        else t(if (file.staged) R.string.review_staged else R.string.review_working)
    val selectedNotes = page.matches(file).filter { it.fingerprint == patch.fingerprint }
    val allowNotes = !page.terminal.raw && page.ready
    var searching by remember(view) { mutableStateOf(false) }
    var query by remember(view) { mutableStateOf("") }
    var matches by remember(view) { mutableStateOf<List<Int>>(emptyList()) }
    var match by remember(view) { mutableIntStateOf(0) }
    var wrap by remember(view) { mutableStateOf(true) }
    var extending by remember(view) { mutableStateOf<Int?>(null) }
    var range by remember(view) { mutableStateOf<IntRange?>(null) }
    var issue by remember(view) { mutableStateOf<Int?>(null) }
    fun jump(index: Int) {
        scope.launch { list.scrollToItem(index) }
    }
    fun nextHit(step: Int) {
        if (matches.isEmpty()) return
        match = Math.floorMod(match + step, matches.size)
        jump(matches[match])
    }
    fun move(forward: Boolean) {
        val first = list.firstVisibleItemIndex
        if (patch.hunks.isEmpty()) return
        val n = if (forward) patch.hunks.firstOrNull { it > first } ?: patch.hunks.first()
            else patch.hunks.lastOrNull { it < first } ?: patch.hunks.last()
        jump(n)
    }
    LaunchedEffect(view, query, searching) {
        matches = emptyList()
        match = 0
        if (searching && query.isNotBlank()) {
            delay(110)
            val hits = withContext(Dispatchers.Default) { patch.matches(query) }
            matches = hits
            hits.firstOrNull()?.let(::jump)
        }
    }
    BackHandler(extending != null || searching) {
        if (extending != null) extending = null else searching = false
        issue = null
    }

    Column(Modifier.fillMaxSize()) {
        val folder = listOfNotNull(page.within, visibleText(file.path.substringBeforeLast('/', "")).ifEmpty { null }).joinToString(" · ")
        val counts = listOfNotNull("+${patch.additions}".takeIf { patch.additions > 0 }, "−${patch.deletions}".takeIf { patch.deletions > 0 })
        Top(visibleText(file.filename), (listOfNotNull(folder.ifEmpty { null }) + counts).joinToString("  "), {
            Tool(if (expanded) G.X else G.ArrowLeft, t(R.string.back), enabled = !page.busy, onClick = back)
        }) {
            NotesTool(page)
            OpenFileTool(fleet, page, view, range?.first?.let { patch.lines.getOrNull(it)?.after })
            Tool(G.TextWrap, t(R.string.review_wrap), active = wrap) { wrap = !wrap }
            Tool(G.Search, t(R.string.review_find), active = searching) { searching = !searching }
        }
        Halves(page)
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote((issue ?: page.status)?.let { t(it) }, if (page.uncertain) ({ page.refresh() }) else null)
        if (searching) {
            Row(Modifier.fillMaxWidth().padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Field(query, t(R.string.review_find), Modifier.weight(1f), focus = true, submit = { nextHit(1) }) {
                    query = it
                }
                if (query.isNotBlank()) Text(if (matches.isEmpty()) "0" else "${match + 1}/${matches.size}",
                    modifier = Modifier.padding(start = 6.dp), color = ink.muted, fontSize = 13.sp)
                Tool(G.ChevronUp, t(R.string.previous), enabled = matches.isNotEmpty()) { nextHit(-1) }
                Tool(G.ChevronDown, t(R.string.next), enabled = matches.isNotEmpty()) { nextHit(1) }
                Tool(G.X, t(R.string.close)) { searching = false }
            }
        }
        if (extending != null) {
            Row(Modifier.fillMaxWidth().background(ink.layer).padding(start = 16.dp),
                verticalAlignment = Alignment.CenterVertically) {
                CopyText(t(R.string.review_range_hint), Modifier.weight(1f))
                Tool(G.X, t(R.string.cancel)) { extending = null; issue = null }
            }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("diff-list"), state = list) {
            items(patch.lines.size, key = { it }) { index ->
                if (index >= patch.header) {
                    val line = patch.lines[index]
                    val note = selectedNotes.any { index in it.range }
                    val picked = range?.contains(index) == true || extending == index || matches.getOrNull(match) == index
                    DiffRow(
                        line, patch.numberWidth, expanded, wrap, picked, note, allowNotes,
                        click = {
                            val first = extending ?: index
                            val selected = patch.selection(first, index)
                            if (selected == null) issue = R.string.review_range_invalid else {
                                issue = null
                                range = selected
                                extending = null
                            }
                        },
                        extend = { extending = index },
                    )
                }
            }
        }
        HorizontalDivider(color = ink.hairline)
        Row(Modifier.foot().fillMaxWidth().padding(start = 14.dp, end = 4.dp).heightIn(min = 52.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(if (allowNotes && extending == null && !searching) t(R.string.review_tip) else "", Modifier.weight(1f),
                color = ink.muted, fontSize = 13.sp, lineHeight = 17.sp, maxLines = 2)
            if (page.older && !view.repo.readOnly) TextButton({ page.confirming = true }, Modifier.testTag("review-apply"),
                enabled = page.ready && !page.uncertain && view.editable && extending == null) {
                Text(t(if (file.staged) R.string.review_unstage else R.string.review_stage))
            }
            Tool(G.ChevronUp, t(R.string.review_previous), color = ink.text, enabled = patch.hunks.isNotEmpty()) { move(false) }
            Tool(G.ChevronDown, t(R.string.review_next), color = ink.text, enabled = patch.hunks.isNotEmpty()) { move(true) }
        }
    }

    if (page.confirming && view.editable) Confirm(
        t(if (file.staged) R.string.review_unstage_title else R.string.review_stage_title),
        t(if (file.staged) R.string.review_unstage_body else R.string.review_stage_body,
            visibleText(file.path), page.host.profile.name),
        t(if (file.staged) R.string.review_unstage else R.string.review_stage), { page.confirming = false },
    ) { page.apply(fleet, view) }

    range?.let { span ->
        val start = patch.lines[span.first]
        val end = patch.lines[span.last]
        val portion = context.lineLabel(start) + if (start == end) "" else " → " + context.lineLabel(end)
        val title = visibleText(file.path) + " · " + mode + " · " + portion
        val existing = selectedNotes.firstOrNull { span.first in it.range }
        val dismiss = { range = null }
        fun action(note: Boolean, hunk: Boolean) {
            val indices = if (hunk) patch.hunk(span.first) else span
            dismiss()
            page.excerpt(fleet, view, title, indices, addNote = note)
        }
        Sheet(portion, dismiss) {
            SelectionContainer {
                Text(start.display, fontFamily = FontFamily.Monospace, fontSize = 13.sp, lineHeight = 18.sp,
                    maxLines = 6, overflow = TextOverflow.Ellipsis, color = ink.muted)
            }
            Group {
                Detail(t(if (start == end) R.string.review_ask_line else R.string.review_ask_lines),
                    Modifier.testTag("review-ask"), icon = G.MessageCircleQuestionMark, enabled = allowNotes) {
                    action(note = false, hunk = false)
                }
                Rule()
                Detail(t(R.string.review_add_note), Modifier.testTag("add-note"), icon = G.MessageSquarePlus, enabled = allowNotes) {
                    action(note = true, hunk = false)
                }
                if (existing != null) {
                    Rule()
                    Detail(t(R.string.review_edit_note), subtitle = existing.text, icon = G.SquarePen, enabled = allowNotes) {
                        dismiss()
                        page.edit(existing)
                    }
                }
                Rule()
                Detail(t(R.string.review_range), Modifier.testTag("extend-lines"), icon = G.TextCursorInput, enabled = allowNotes) {
                    extending = span.first
                    dismiss()
                }
            }
            Group {
                Detail(t(R.string.review_ask_hunk), icon = G.Bot, enabled = allowNotes) { action(note = false, hunk = true) }
                Rule()
                Detail(t(R.string.review_note_hunk), icon = G.GitPullRequest, enabled = allowNotes) { action(note = true, hunk = true) }
            }
        }
    }
}

@Composable
private fun DiffRow(
    line: PatchLine, digits: Int, expanded: Boolean, wrap: Boolean, picked: Boolean, note: Boolean,
    enabled: Boolean, click: () -> Unit, extend: () -> Unit,
) {
    val color = when (line.kind) {
        PatchKind.Addition -> ink.good
        PatchKind.Deletion -> ink.danger
        PatchKind.Note, PatchKind.Header -> ink.muted
        else -> ink.text
    }
    val fill = when {
        picked -> ink.text.copy(alpha = 0.14f)
        note -> ink.warning.copy(alpha = 0.15f)
        line.kind == PatchKind.Addition || line.kind == PatchKind.Deletion -> color.copy(alpha = 0.10f)
        line.kind == PatchKind.Hunk -> color.copy(alpha = 0.07f)
        else -> Color.Transparent
    }
    val action = if (line.number != null && enabled) {
        Modifier.combinedClickable(role = Role.Button, onClick = click, onLongClick = extend,
            onClickLabel = t(R.string.review_add_note), onLongClickLabel = t(R.string.review_range))
    } else Modifier
    if (line.kind == PatchKind.Hunk) {
        val where = line.text.substringAfter("@@", "").substringAfter("@@", "").trim()
        val start = Regex("""\+([0-9]+)""").find(line.text)?.groupValues?.get(1)?.toIntOrNull()
        val label = where.ifEmpty { start?.let { t(R.string.review_line, it) }.orEmpty() }
        Row(Modifier.fillMaxWidth().testTag("diff-line-${line.index}").padding(start = 8.dp, end = 8.dp, top = 10.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(visibleText(label), color = ink.quiet, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                fontFamily = FontFamily.Monospace, modifier = Modifier.weight(1f, false))
            HorizontalDivider(Modifier.weight(1f), color = ink.hairline)
        }
        return
    }
    Row(Modifier.fillMaxWidth().testTag("diff-line-${line.index}").background(fill).then(action)
        .heightIn(min = if (largeText && enabled) 48.dp else 32.dp)
        .padding(horizontal = 7.dp, vertical = if (line.kind == PatchKind.Hunk) 8.dp else 6.dp)) {
        if (line.kind != PatchKind.Header && line.kind != PatchKind.Hunk) {
            val columns = if (expanded) listOf(line.before, line.after) else listOf(line.number)
            columns.forEach { number ->
                Text(number?.toString().orEmpty().padStart(digits), color = ink.quiet, fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp, lineHeight = 19.sp, modifier = Modifier.padding(end = 7.dp))
            }
        }
        val body = remember(line) { line.display }
        val scroll = if (wrap || body.length > 8192) Modifier else Modifier.horizontalScroll(rememberScrollState())
        Column(Modifier.weight(1f).then(scroll)) {
            val pieces = remember(body) { if (body.length > 8192) body.chunked(8192) else listOf(body) }
            for (piece in pieces) Text(piece, fontFamily = FontFamily.Monospace, color = color, fontSize = 13.sp,
                lineHeight = 19.sp, softWrap = wrap || body.length > 8192)
        }
        if (note) Glyph(G.MessagesSquare, tint = ink.warning, size = 16.dp)
    }
}
