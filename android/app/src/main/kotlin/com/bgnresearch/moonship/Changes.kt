package com.bgnresearch.moonship

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.compose.foundation.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.selectAll
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import com.bgnresearch.moonship.bridge.CommitChoice
import com.bgnresearch.moonship.bridge.PullAnswer
import com.bgnresearch.moonship.bridge.PullRequest
import com.bgnresearch.moonship.bridge.Shipping

/** Changes of a workspace, from top to bottom as on the desktop: the branch,
 * the pull request, the one button that names the next step, the changed
 * files, and the commits since the base. */
@Composable
internal fun ChangesList(fleet: Fleet, page: ReviewPage, panel: Boolean = false) {
    val desk = page.desk
    val repo = page.repo
    val ship = desk.status
    val changed = remember(repo) { files(repo?.changes.orEmpty()) }
    // While an agent works, the files follow what the computer says changed.
    LaunchedEffect(ship?.head, ship?.files, ship?.added, ship?.removed, ship?.ahead) { page.reread() }
    Column(Modifier.fillMaxSize().testTag("changes")) {
        if (panel) {
            // The panel has no top bar: with no next step, what else can be done is behind "…" here.
            val others = if (page.next() == null) page.others(null) else emptyList()
            if (others.isNotEmpty()) Row(Modifier.fillMaxWidth().padding(end = 4.dp), horizontalArrangement = Arrangement.End) {
                Box {
                    var open by remember { mutableStateOf(false) }
                    Tool(G.Ellipsis, t(R.string.ship_more), Modifier.testTag("changes-more")) { open = true }
                    StepsMenu(fleet, page, others, open) { open = false }
                }
            }
        }
        if (!panel) Top(t(R.string.changes), page.desk.workspace?.displayName ?: page.host.profile.name,
            { Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } }) {
            NotesTool(page)
            // With no next step, what else can be done waits behind "…".
            val others = if (page.next() == null) page.others(null) else emptyList()
            if (others.isNotEmpty()) Box {
                var open by remember { mutableStateOf(false) }
                Tool(G.Ellipsis, t(R.string.ship_more), Modifier.testTag("changes-more")) { open = true }
                StepsMenu(fleet, page, others, open) { open = false }
            }
        }
        if (page.busy && repo == null) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(page.status?.let { t(it) }) { page.refresh() }
        val nothing = repo != null && changed.isEmpty() && desk.commits?.isEmpty() == true && ship?.pr == null && (ship?.ahead ?: 0) == 0
        @OptIn(ExperimentalMaterial3Api::class)
        PullToRefreshBox(page.busy && repo != null, {
            page.refresh()
            desk.read(force = true)
        }, Modifier.weight(1f).fillMaxWidth()) {
        LazyColumn(Modifier.fillMaxSize().testTag("changes-list"), contentPadding = PaddingValues(start = 10.dp, end = 10.dp, bottom = 24.dp)) {
            item("branch") { BranchLine(page) }
            ship?.pr?.let { pr -> item("pr") { PullLine(pr, page.pullPage(pr.number.toLong())?.let { pull -> { fleet.open(pull) } }) } }
            if (desk.supported && ship != null) item("next") { NextStep(fleet, page) }
            // A computer before shipping: what is staged is committed, as before.
            if (page.canCommit) item("older-commit") {
                Action(t(R.string.commit_staged), Modifier.padding(vertical = 6.dp).testTag("review-commit"), G.GitCommitHorizontal,
                    enabled = page.ready && page.anchor.selected) { page.openCommit(fleet) }
            }
            if (changed.isNotEmpty()) files(fleet, page, changed, panel)
            commits(fleet, page, panel)
            if (nothing) item("none") {
                Box(Modifier.fillMaxWidth().padding(top = 120.dp), contentAlignment = Alignment.Center) {
                    Text(t(R.string.ship_none), color = ink.quiet, fontSize = 15.sp)
                }
            }
        }
        }
    }
    desk.committing?.let { CommitSheet(page, it) }
    desk.pulling?.let { PullSheet(page, it) }
    desk.pushing?.let { preview ->
        AlertDialog(onDismissRequest = { desk.pushing = null },
            title = { Text(t(R.string.ship_push_title, preview.branch)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(t(R.string.ship_push_to, preview.remote + "/" + preview.target), color = ink.muted)
                    if (preview.hooks) Text(t(R.string.ship_hooks))
                    if (preview.setUpstream) Text(t(R.string.ship_upstream), color = ink.muted)
                }
            },
            confirmButton = { TextButton({ desk.confirmPush(preview) }, Modifier.testTag("push-confirm")) { Text(t(R.string.ship_push)) } },
            dismissButton = { TextButton({ desk.pushing = null }) { Text(t(R.string.cancel)) } })
    }
}

@Composable
private fun BranchLine(page: ReviewPage) {
    val ship = page.desk.status
    val branch = ship?.branch?.ifEmpty { null } ?: page.repo?.branch.orEmpty()
    val base = ship?.base?.takeIf { it.isNotEmpty() && it != branch }
    Row(Modifier.fillMaxWidth().padding(start = 10.dp, end = 10.dp, top = 10.dp, bottom = 10.dp).testTag("changes-branch"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        Sign(S.Branch, tint = ink.muted, size = 17.dp)
        Text(visibleText(branch), Modifier.weight(1f, false), fontSize = 15.sp, fontWeight = FontWeight.Medium,
            maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        if (base != null) Text(t(R.string.ship_from, base), color = ink.quiet, fontSize = 15.sp, maxLines = 1)
    }
}

private val merged = Color(0xFFA371F7)

@Composable
private fun PullLine(pr: PullRequest, open: (() -> Unit)? = null) {
    val context = LocalContext.current
    val tone = when (pr.state) {
        "merged" -> merged
        "closed" -> ink.danger
        "draft" -> ink.muted
        else -> ink.good
    }
    val state = t(when (pr.state) {
        "merged" -> R.string.ship_merged
        "closed" -> R.string.ship_closed
        "draft" -> R.string.ship_draft
        else -> R.string.ship_open_state
    })
    Row(Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) {
        if (open != null) open() else try { context.startActivity(Intent(Intent.ACTION_VIEW, pr.url.toUri())) } catch (_: ActivityNotFoundException) {}
    }.padding(horizontal = 10.dp).testTag("changes-pr"), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Sign(S.PullRequest, tint = tone, size = 17.dp)
        Text("#${pr.number}", fontSize = 15.sp, fontWeight = FontWeight.Medium)
        Text(state, color = ink.muted, fontSize = 15.sp)
        Spacer(Modifier.weight(1f))
        when (pr.checks) {
            "failing" -> {
                Box(Modifier.size(7.dp).background(ink.danger, CircleShape))
                Text(t(R.string.ship_checks_failing), color = ink.muted, fontSize = 14.sp)
            }
            "running" -> {
                WorkSign(size = 14.dp)
                Text(t(R.string.ship_checks_running), color = ink.muted, fontSize = 14.sp)
            }
        }
    }
}

/** The step a button names, and its label for this answer. */
internal enum class Step { Commit, Push, Open, View, Delete }

@Composable
private fun label(step: Step, page: ReviewPage): String {
    val ship = page.desk.status
    return when (step) {
        Step.Commit -> pluralStringResource(R.plurals.ship_commit, ship?.files ?: 0, ship?.files ?: 0)
        Step.Push -> if ((ship?.ahead ?: 0) > 0) pluralStringResource(R.plurals.ship_push, ship!!.ahead, ship.ahead) else t(R.string.ship_push_branch)
        Step.Open -> t(R.string.ship_open)
        Step.View -> t(R.string.ship_view, ship?.pr?.number ?: 0)
        Step.Delete -> t(R.string.ship_delete)
    }
}

/** The page of the workspace's pull request, where its computer has one (0.29). */
internal fun ReviewPage.pullPage(number: Long): PullPage? =
    desk.workspace?.takeIf { host.board.able }?.let { PullPage(host, it, number.takeIf { n -> n > 0 }) }

internal fun ReviewPage.next(): Step? = when (desk.status?.next) {
    "commit" -> Step.Commit
    "push" -> Step.Push
    "open" -> Step.Open
    "view" -> Step.View
    "delete" -> Step.Delete
    else -> null
}

/** What else can be done now, for the caret's menu. */
internal fun ReviewPage.others(main: Step?): List<Step> {
    val ship = desk.status ?: return emptyList()
    return buildList {
        if (ship.files > 0) add(Step.Commit)
        if (ship.ahead > 0 || !ship.published && ship.remote.isNotEmpty()) add(Step.Push)
        if (ship.pr == null && ship.repo.isNotEmpty() && ship.checked) add(Step.Open)
        if (ship.pr != null) add(Step.View)
        if (desk.workspace?.deletable == true) add(Step.Delete)
    }.filter { it != main }
}

private fun take(fleet: Fleet, page: ReviewPage, step: Step, open: (String) -> Unit) {
    val desk = page.desk
    when (step) {
        Step.Commit -> desk.commit()
        Step.Push -> desk.push()
        Step.Open -> desk.pull()
        // A computer of 0.29 has the pull request's page; an older one, GitHub's.
        Step.View -> desk.status?.pr?.let { pr -> page.pullPage(pr.number.toLong())?.let(fleet::open) ?: open(pr.url) }
        Step.Delete -> desk.workspace?.let { fleet.open(DeleteWorkspace(page.host, it)) }
    }
}

/** The other steps there are now; Delete workspace… last, after a divider. */
@Composable
private fun StepsMenu(fleet: Fleet, page: ReviewPage, steps: List<Step>, open: Boolean, dismiss: () -> Unit) {
    val context = LocalContext.current
    val link = { url: String ->
        try { context.startActivity(Intent(Intent.ACTION_VIEW, url.toUri())) } catch (_: ActivityNotFoundException) {}
    }
    Menu(open, dismiss) {
        for (step in steps.filter { it != Step.Delete }) DropdownMenuItem(text = { Text(label(step, page)) },
            modifier = Modifier.testTag("step-" + step.name.lowercase()), onClick = { dismiss(); take(fleet, page, step, link) })
        if (Step.Delete in steps) {
            if (steps.size > 1) HorizontalDivider(color = ink.hairline)
            DropdownMenuItem(text = { Text(label(Step.Delete, page), color = ink.danger) },
                modifier = Modifier.testTag("step-delete"), onClick = { dismiss(); take(fleet, page, Step.Delete, link) })
        }
    }
}

@Composable
private fun NextStep(fleet: Fleet, page: ReviewPage) {
    val desk = page.desk
    val ship = desk.status ?: return
    val context = LocalContext.current
    val main = page.next()
    val others = page.others(main)
    var menu by remember { mutableStateOf(false) }
    val open = { url: String ->
        try { context.startActivity(Intent(Intent.ACTION_VIEW, url.toUri())) } catch (_: ActivityNotFoundException) {}
    }
    val busy = desk.working
    Column(Modifier.padding(horizontal = 2.dp, vertical = 2.dp)) {
        // No button when there is nothing to do.
        if (main != null || busy != null) Row(Modifier.fillMaxWidth().height(50.dp).clip(RoundedCornerShape(14.dp))
            .background(ink.text), verticalAlignment = Alignment.CenterVertically) {
            val title = busy?.let { t(it) } ?: main?.let { label(it, page) } ?: t(R.string.ship_more)
            Row(Modifier.weight(1f).fillMaxHeight().clickable(enabled = busy == null, role = Role.Button) {
                if (main != null) take(fleet, page, main, open) else menu = true
            }.testTag("next-step").semantics { contentDescription = title }, verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center) {
                if (busy != null) {
                    CircularProgressIndicator(Modifier.size(16.dp), color = ink.base, strokeWidth = 2.dp)
                    Spacer(Modifier.width(9.dp))
                }
                Text(title, color = ink.base, fontWeight = FontWeight.SemiBold, fontSize = 16.sp, maxLines = 1)
            }
            if (others.isNotEmpty()) Box(Modifier.width(1.dp).fillMaxHeight().background(ink.base.copy(alpha = .18f)))
            if (others.isNotEmpty()) Box {
                val more = t(R.string.ship_more)
                Box(Modifier.width(48.dp).fillMaxHeight().clickable(enabled = busy == null, role = Role.Button) { menu = true }
                    .semantics { contentDescription = more }.testTag("next-more"), contentAlignment = Alignment.Center) {
                    Sign(S.Down, tint = ink.base, size = 18.dp)
                }
                StepsMenu(fleet, page, others, menu) { menu = false }
            }
        }
        val lines = listOfNotNull(desk.note?.let { it to true }, page.done?.let { it to false },
            ship.reason.takeIf { it.isNotBlank() }?.let { it to false })
        for ((said, wrong) in lines) Text(visibleText(said), Modifier.padding(start = 6.dp, end = 6.dp, top = 9.dp).testTag("next-note"),
            color = if (wrong) ink.danger else ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
    }
}

@Composable
private fun Counts(added: Int, removed: Int, size: Int = 14) {
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Text("+$added", color = ink.good, fontSize = size.sp, fontFamily = FontFamily.Monospace)
        if (removed > 0 || added == 0) Text("−$removed", color = ink.danger, fontSize = size.sp, fontFamily = FontFamily.Monospace)
    }
}

@Composable
internal fun LetterOf(file: ChangedFile) {
    val tone = when (file.letter) {
        'A' -> ink.good
        'D', 'U' -> ink.danger
        'R', 'C' -> ink.muted
        else -> ink.warning
    }
    Text(file.letter.toString(), Modifier.width(14.dp), color = tone, fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.SemiBold, fontSize = 13.sp)
}

/** Its name, then its folder in the quieter colour; the folder gives way first. */
@Composable
private fun FileName(file: ChangedFile, modifier: Modifier) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(visibleText(file.name), fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (file.folder.isNotEmpty()) Text(visibleText(file.folder), Modifier.weight(1f, false), color = ink.quiet, fontSize = 13.sp,
            maxLines = 1, overflow = TextOverflow.StartEllipsis)
    }
}

private fun LazyListScope.files(fleet: Fleet, page: ReviewPage, changed: List<ChangedFile>, panel: Boolean) {
    item("files") {
        val ship = page.desk.status
        Row(Modifier.fillMaxWidth().padding(start = 10.dp, end = 10.dp, top = 18.dp, bottom = 6.dp)) {
            Text(pluralStringResource(R.plurals.file_count, changed.size, changed.size), Modifier.weight(1f),
                color = ink.muted, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            if (ship != null && ship.linesComplete && (ship.added > 0 || ship.removed > 0)) Counts(ship.added, ship.removed, 13)
        }
    }
    items(changed, key = { "file/" + it.path }) { file ->
        val counts = page.desk.counts[file.path]
        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp))
            .clickable(enabled = page.ready, role = Role.Button) {
                // From a wide screen's panel the diff opens over the card.
                if (panel) fleet.open(ReviewPage(page.terminal, focus = file.path))
                else page.preview(file.changes.first { !it.staged || file.changes.size == 1 })
            }
            .background(if (page.detail?.file?.path == file.path) activeTab else Color.Transparent)
            .padding(horizontal = 10.dp).testTag("change-${file.path}"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            LetterOf(file)
            FileName(file, Modifier.weight(1f))
            if (counts != null) Counts(counts.first, counts.second, 13)
        }
    }
}

private fun LazyListScope.commits(fleet: Fleet, page: ReviewPage, panel: Boolean) {
    val list = page.desk.commits ?: return
    if (list.isEmpty()) return
    item("commits") {
        val base = page.desk.status?.base?.ifEmpty { null } ?: "main"
        Text(pluralStringResource(R.plurals.ship_commits, list.size, list.size, base),
            Modifier.padding(start = 10.dp, end = 10.dp, top = 18.dp, bottom = 6.dp), color = ink.muted, fontSize = 13.sp,
            fontWeight = FontWeight.SemiBold)
    }
    items(list, key = { "commit/" + it.key }) { commit ->
        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp))
            .clickable(enabled = page.ready, role = Role.Button) {
                if (panel) fleet.open(ReviewPage(page.terminal, start = commit)) else page.refresh(commit)
            }
            .padding(horizontal = 10.dp).testTag("commit-${commit.short}"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Sign(S.Commit, tint = ink.quiet, size = 15.dp)
            Text(visibleText(commit.name), Modifier.weight(1f), fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val days = age(commit.detail)
            if (days != null) Text(when {
                days == 0L -> t(R.string.ship_today)
                days < 14 -> t(R.string.ship_days, days)
                days < 120 -> t(R.string.ship_weeks, days / 7)
                else -> t(R.string.ship_months, days / 30)
            }, color = ink.quiet, fontSize = 13.sp)
        }
    }
}

/** Commit as a sheet: the message (the proposed one selected, so typing
 * replaces it) and the files with checkmarks. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun CommitSheet(page: ReviewPage, choice: CommitChoice) {
    val desk = page.desk
    val changed = remember(page.repo) { files(page.repo?.changes.orEmpty()) }
    val paths = changed.map { it.path }.filter { it in choice.paths }.ifEmpty { choice.paths }
    // All changed files, or only the staged ones when some are staged and others are not.
    val partly = choice.staged.isNotEmpty() && choice.unstaged.orEmpty().any { it !in choice.staged }
    val chosen = remember(choice) { mutableStateListOf<String>().apply { addAll(if (partly || !choice.choosable) choice.staged else paths) } }
    var touched by remember(choice) { mutableStateOf(false) }
    val message = rememberTextFieldState(desk.message)
    val focus = remember { FocusRequester() }
    LaunchedEffect(choice) {
        message.edit { selectAll() }
        focus.requestFocus()
    }
    LaunchedEffect(message.text) { desk.message = message.text.toString() }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet({ desk.committing = null }, sheetState = sheet, containerColor = ink.sheet, contentColor = ink.text,
        modifier = Modifier.sheetEdge().testTag("commit-sheet")) {
        Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 18.dp).imePadding()) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.padding(start = 4.dp, bottom = 10.dp)) {
                Sign(S.Branch, tint = ink.muted, size = 15.dp)
                Text(visibleText(choice.branch), fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            }
            val hint = t(R.string.ship_message)
            BasicTextField(message, Modifier.fillMaxWidth().heightIn(min = 96.dp, max = 220.dp).focusRequester(focus)
                .clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .06f))
                .padding(horizontal = 13.dp, vertical = 11.dp).semantics { contentDescription = hint }.testTag("commit-message"),
                textStyle = TextStyle(color = ink.text, fontSize = 16.sp, lineHeight = 22.sp), cursorBrush = SolidColor(ink.tint),
                decorator = { field ->
                    Box {
                        if (message.text.isEmpty()) Text(hint, color = ink.quiet, fontSize = 16.sp)
                        field()
                    }
                })
            val total = chosen.mapNotNull { desk.counts[it] }.fold(0 to 0) { a, b -> a.first + b.first to a.second + b.second }
            Row(Modifier.fillMaxWidth().padding(start = 6.dp, end = 6.dp, top = 16.dp, bottom = 4.dp)) {
                Text(pluralStringResource(R.plurals.ship_chosen, paths.size, chosen.size, paths.size), Modifier.weight(1f), color = ink.muted, fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold)
                if (total.first + total.second > 0) Counts(total.first, total.second, 13)
            }
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 300.dp)) {
                items(paths, key = { it }) { path ->
                    val file = changed.firstOrNull { it.path == path } ?: ChangedFile(path, 'M', false, true, emptyList())
                    val on = path in chosen
                    Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(10.dp))
                        .toggleable(on, enabled = choice.choosable, role = Role.Checkbox) {
                            touched = true
                            if (it) chosen.add(path) else chosen.remove(path)
                        }.padding(horizontal = 4.dp).testTag("commit-file-$path"),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                        // Ink on paper, also where this computer commits only what is staged.
                        Checkbox(on, null, enabled = choice.choosable, colors = CheckboxDefaults.colors(
                            checkedColor = ink.text, checkmarkColor = ink.base, uncheckedColor = ink.quiet,
                            disabledCheckedColor = ink.text, disabledUncheckedColor = ink.quiet.copy(alpha = .5f),
                        ))
                        LetterOf(file)
                        FileName(file, Modifier.weight(1f))
                        desk.counts[path]?.let { Counts(it.first, it.second, 13) }
                    }
                }
            }
            if (choice.hooks) Text(t(R.string.ship_hooks), Modifier.padding(start = 6.dp, top = 8.dp), color = ink.muted, fontSize = 13.sp)
            desk.sheetProblem?.let { Text(it, Modifier.padding(start = 6.dp, top = 8.dp), color = ink.danger, fontSize = 14.sp) }
            Spacer(Modifier.height(14.dp))
            val text = message.text.toString()
            val ready = text.isNotBlank() && Shipping.validText(text) && chosen.isNotEmpty() && desk.working == null
            val label = pluralStringResource(R.plurals.ship_commit_now, chosen.size, chosen.size)
            Box(Modifier.fillMaxWidth().height(50.dp).clip(RoundedCornerShape(15.dp))
                .background(if (ready) ink.text else ink.text.copy(alpha = .2f))
                .clickable(enabled = ready, role = Role.Button) {
                    // Untouched where some were staged: nothing is sent, so a partly staged file keeps its parts.
                    val send = if (!choice.choosable || partly && !touched) null else chosen.toList()
                    desk.confirmCommit(choice, text, send)
                }.semantics { contentDescription = label }.testTag("commit-confirm"), contentAlignment = Alignment.Center) {
                if (desk.working != null) CircularProgressIndicator(Modifier.size(18.dp), color = ink.base, strokeWidth = 2.dp)
                else Text(label, color = ink.base, fontWeight = FontWeight.SemiBold, fontSize = 17.sp)
            }
        }
    }
}

/** The pull request, full height: title, text, draft and "into main". */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PullSheet(page: ReviewPage, answer: PullAnswer) {
    val form = answer.form ?: return
    val desk = page.desk
    val title = rememberTextFieldState(form.title)
    val body = rememberTextFieldState(form.body)
    var draft by remember(answer) { mutableStateOf(form.draft) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(answer) {
        title.edit { selectAll() }
        focus.requestFocus()
    }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet({ desk.pulling = null }, sheetState = sheet, containerColor = ink.sheet, contentColor = ink.text,
        modifier = Modifier.sheetEdge().testTag("pull-sheet")) {
        Column(Modifier.fillMaxWidth().fillMaxHeight(.94f).padding(start = 18.dp, end = 18.dp, bottom = 18.dp).imePadding()) {
            val titleHint = t(R.string.ship_title)
            BasicTextField(title, Modifier.fillMaxWidth().focusRequester(focus).padding(horizontal = 4.dp, vertical = 6.dp)
                .semantics { contentDescription = titleHint }.testTag("pull-title"),
                textStyle = TextStyle(color = ink.text, fontSize = 18.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold),
                cursorBrush = SolidColor(ink.tint), lineLimits = androidx.compose.foundation.text.input.TextFieldLineLimits.SingleLine)
            HorizontalDivider(color = ink.hairline, modifier = Modifier.padding(vertical = 8.dp))
            val bodyHint = t(R.string.ship_body)
            BasicTextField(body, Modifier.fillMaxWidth().weight(1f).padding(horizontal = 4.dp)
                .semantics { contentDescription = bodyHint }.testTag("pull-body"),
                textStyle = TextStyle(color = ink.text, fontSize = 16.sp, lineHeight = 22.sp), cursorBrush = SolidColor(ink.tint),
                decorator = { field ->
                    Box {
                        if (body.text.isEmpty()) Text(bodyHint, color = ink.quiet, fontSize = 16.sp)
                        field()
                    }
                })
            @OptIn(ExperimentalLayoutApi::class)
            FlowRow(Modifier.padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Pill { Text(visibleText(form.repo), fontSize = 15.sp, maxLines = 1) }
                Pill {
                    Sign(S.Branch, tint = ink.muted, size = 15.dp)
                    Text(t(R.string.ship_into, form.base), fontSize = 15.sp, maxLines = 1)
                }
                Pill(Modifier.toggleable(draft, role = Role.Switch) { draft = it }.testTag("pull-draft")) {
                    Text(t(R.string.ship_draft), fontSize = 15.sp)
                    Switch(draft, null, Modifier.height(24.dp))
                }
            }
            desk.sheetProblem?.let { Text(it, Modifier.padding(start = 4.dp, top = 10.dp), color = ink.danger, fontSize = 14.sp) }
            Spacer(Modifier.height(14.dp))
            val name = title.text.toString().trim()
            val text = body.text.toString()
            val ready = Shipping.validTitle(name) && Shipping.validText(text) && desk.working == null
            val label = t(R.string.ship_open_now)
            Row(Modifier.fillMaxWidth().height(50.dp).clip(RoundedCornerShape(15.dp))
                .background(if (ready) ink.text else ink.text.copy(alpha = .2f))
                .clickable(enabled = ready, role = Role.Button) { desk.confirmPull(answer, draft, name, text) }
                .semantics { contentDescription = label }.testTag("pull-confirm"),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
                if (desk.working != null) CircularProgressIndicator(Modifier.size(18.dp), color = ink.base, strokeWidth = 2.dp)
                else {
                    Sign(S.PullRequest, tint = ink.base, size = 17.dp)
                    Spacer(Modifier.width(9.dp))
                    Text(label, color = ink.base, fontWeight = FontWeight.SemiBold, fontSize = 17.sp)
                }
            }
        }
    }
}

@Composable
private fun Pill(modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) {
    Row(modifier.height(38.dp).clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .07f)).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp), content = content)
}
