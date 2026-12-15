package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.ReviewHistory

@Composable
internal fun ReviewScreen(fleet: Fleet, page: ReviewPage) {
    val back = { page.back(fleet) }
    BackHandler(onBack = back)
    val viewed = page.detail
    val history = page.history
    val edit = page.comment
    when {
        edit != null -> ReviewEditor(page, edit)
        page.notesVisible -> ReviewNotes(page, back)
        history != null -> HistoryScreen(page, history, back)
        else -> TwoPanes(
            showDetail = viewed != null,
            master = { ChangeList(fleet, page) },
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
    LaunchedEffect(page.composing) {
        if (page.composing && fleet.panel === page) {
            page.composing = false
            fleet.open(AgentPage(page.host, page.terminal, forceNew = true))
        }
    }
    if (page.choosingFolder) Sheet(t(R.string.review_change_directory), { page.choosingFolder = false }) {
        var path by remember { mutableStateOf(page.folder()) }
        Field(path, t(R.string.review_folder), mono = true, focus = true) { path = it }
        Action(t(R.string.open), enabled = path.isNotBlank()) { page.folder(path) }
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

@Composable
private fun ChangeList(fleet: Fleet, page: ReviewPage) {
    val repo = page.repo
    val filter = page.query.trim()
    val grouped = remember(repo, filter) {
        repo?.changes.orEmpty().filter {
            filter.isEmpty() || it.path.contains(filter, true) || it.from?.contains(filter, true) == true
        }.groupBy { it.staged }
    }
    var searching by remember { mutableStateOf(page.query.isNotEmpty()) }
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.changes), page.host.profile.name, { Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } }) {
            if (page.detail == null) NotesTool(page)
            Tool(G.Search, t(R.string.review_filter), active = searching) {
                searching = !searching
                if (!searching) page.query = ""
            }
            if (page.terminal.raw) Tool(G.FolderOpen, t(R.string.review_change_directory), enabled = !page.busy) {
                page.choosingFolder = true
            }
            Tool(G.RefreshCw, t(R.string.refresh), enabled = !page.busy) { page.refresh() }
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(page.status?.let { t(it) }) { page.refresh() }
        if (repo != null) {
            Group(Modifier.padding(horizontal = 12.dp, vertical = 7.dp)) {
                Detail(visibleText(repo.branch), subtitle = visibleText(repo.root), icon = G.GitBranch)
                if (!page.terminal.raw) {
                    Rule()
                    FlowRow(Modifier.fillMaxWidth().padding(horizontal = 10.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                        TextButton(onClick = page::showHistory, enabled = page.ready, modifier = Modifier.testTag("review-history")) {
                            Glyph(G.ClockArrowDown, size = 18.dp)
                            Spacer(Modifier.width(7.dp))
                            Text(t(R.string.review_history))
                        }
                        if (repo.readOnly) TextButton(onClick = { page.refresh(null) }, enabled = page.ready,
                            modifier = Modifier.testTag("review-working")) {
                            Text(t(R.string.review_working))
                        }
                        if (page.canCommit) TextButton(onClick = { page.openCommit(fleet) },
                            enabled = page.ready && page.anchor.selected, modifier = Modifier.testTag("review-commit")) {
                            Glyph(G.GitCommitHorizontal, size = 18.dp)
                            Spacer(Modifier.width(7.dp))
                            Text(t(R.string.commit_staged))
                        }
                    }
                }
            }
        } else if (page.source != null) TextButton(onClick = { page.refresh(null) }, enabled = !page.busy) {
            Text(t(R.string.review_working))
        }
        if (page.status == R.string.project_no_repo && !page.terminal.raw) {
            Action(t(R.string.project_choose), Modifier.padding(14.dp), icon = G.Folder, enabled = page.ready) {
                fleet.open(WorkspacePage(page.terminal))
            }
        }
        if (searching) Field(page.query, t(R.string.review_filter), Modifier.padding(horizontal = 12.dp),
            icon = G.Search, focus = true) { page.query = it }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(vertical = 10.dp)) {
            if (repo != null && repo.changes.isEmpty()) {
                item {
                    Column(Modifier.fillMaxWidth().padding(24.dp), verticalArrangement = Arrangement.spacedBy(10.dp),
                        horizontalAlignment = Alignment.CenterHorizontally) {
                        Glyph(G.CircleCheck, tint = ink.good, size = 32.dp)
                        Text(t(R.string.review_clean), fontWeight = FontWeight.Medium)
                        CopyText(t(if (repo.readOnly) R.string.review_clean_revision else R.string.review_clean_tree))
                    }
                }
            } else if (grouped.isEmpty() && repo != null) {
                item { CopyText(t(R.string.no_matches), Modifier.padding(16.dp)) }
            }
            for (staged in listOf(false, true)) {
                val changes = grouped[staged] ?: continue
                item(key = staged.toString()) {
                    val title = when {
                        repo?.readOnly == true -> R.string.changes
                        staged -> R.string.review_staged
                        else -> R.string.review_unstaged
                    }
                    Section(t(title) + " · " + changes.size, Modifier.padding(start = 11.dp, bottom = 6.dp))
                }
                items(changes, key = { it.key }) { change ->
                    ChangeRow(page, change)
                    Rule(17.dp)
                }
            }
        }
    }
}

@Composable
private fun ChangeRow(page: ReviewPage, file: Change) {
    val notes = page.matches(file).size
    val tone = when (file.status) {
        'D', 'U' -> ink.danger
        'A', '?' -> ink.good
        else -> ink.tint
    }
    val selected = page.detail?.file == file
    Detail(
        visibleText(file.filename), modifier = Modifier
            .background(if (selected) ink.tint.copy(alpha = 0.09f) else ink.base)
            .testTag("change-${file.staged}-${file.path}"),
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
    ) { page.preview(file) }
}

@Composable
private fun HistoryScreen(page: ReviewPage, history: ReviewHistory, back: () -> Unit) {
    var branches by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    val source = if (branches) history.branches else history.commits
    val rows = source.filter {
        it.name.contains(query, true) || it.detail.contains(query, true) || it.short.contains(query, true)
    }
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.review_history), page.host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) })
        Row(Modifier.fillMaxWidth().padding(horizontal = 13.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(selected = !branches, onClick = { branches = false }, label = { Text(t(R.string.review_commits)) })
            FilterChip(selected = branches, onClick = { branches = true }, label = { Text(t(R.string.review_compare)) },
                modifier = Modifier.testTag("history-branches"))
        }
        Field(query, t(R.string.review_history_search), Modifier.padding(horizontal = 13.dp, vertical = 4.dp), G.Search) {
            query = it
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(vertical = 9.dp)) {
            if (rows.isEmpty()) item { CopyText(t(R.string.no_matches), Modifier.padding(18.dp)) }
            items(rows, key = { it.key }) { item ->
                val info = when (item.detail) {
                    "Remote branch" -> t(R.string.project_branch_remote)
                    "Local branch" -> t(R.string.project_branch_local)
                    else -> visibleText(item.detail)
                }
                Detail(visibleText(item.name), Modifier.testTag("revision-" + item.short),
                    subtitle = item.short + " · " + info, icon = if (branches) G.GitBranch else G.GitCommitHorizontal,
                    enabled = page.ready, end = {
                        if (page.source?.key == item.key) Glyph(G.Check)
                        else Glyph(G.ChevronRight, size = 17.dp, tint = ink.quiet)
                    }) { page.refresh(item) }
                Rule()
            }
        }
    }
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
        page.host.profile.name) {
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
private fun ReviewNotes(page: ReviewPage, back: () -> Unit) {
    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.review_notes), page.host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }) {
            Tool(G.Undo2, t(R.string.undo), Modifier.testTag("notes-undo"), enabled = page.canRestore) { page.undo() }
        }
        ErrorNote(page.status?.let { t(it) })
        LazyColumn(Modifier.fillMaxWidth().weight(1f), contentPadding = PaddingValues(14.dp),
            verticalArrangement = Arrangement.spacedBy(11.dp)) {
            item { CopyText(t(R.string.review_note_hint)) }
            if (page.notes.isEmpty()) item { CopyText(t(R.string.review_removed)) }
            items(page.notes, key = { it.id }) { note ->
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
        Action(t(R.string.review_transfer), Modifier.padding(14.dp).testTag("review-transfer"), G.SquarePen,
            enabled = page.notes.isNotEmpty() && page.ready && page.anchor.target.selected) { page.compose() }
    }
}
