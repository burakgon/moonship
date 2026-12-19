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
import com.bgnresearch.moonship.bridge.GitPaused
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.bridge.conflictHas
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
    desk.asking?.let { GitAsk(desk, it) }
    desk.committing?.let { CommitSheet(page, it) }
    desk.branches?.let { SwitchSheet(page, it) }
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
        // The branch whole where it fits, then where it came from under it.
        Column(Modifier.weight(1f)) {
            Text(visibleText(branch), fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            if (base != null) Text(t(R.string.ship_from, base), color = ink.quiet, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        // 0.31: Switch Branch… on the branch's line too, where the folder can change its branch: the project's own folder.
        if (ship?.step != null && ship.paused == null && page.desk.switchable) TextButton({ page.desk.readBranches() }, Modifier.testTag("changes-switch")) {
            Text(t(R.string.git_switch), maxLines = 1)
        }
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
            "passing" -> if (pr.state != "merged") {
                Box(Modifier.size(7.dp).background(ink.good, CircleShape))
                Text(t(R.string.ship_checks_passing), color = ink.muted, fontSize = 14.sp)
            }
        }
    }
}

/** The step a button names, and its label for this answer. */
internal enum class Step { Continue, Commit, CommitPush, Amend, Push, Pull, Replace, Update, Fetch, Rebase, Switch, CommitPushOpen, Open, View, Restore, Discard, Delete }

@Composable
private fun label(step: Step, page: ReviewPage): String {
    val ship = page.desk.status
    return when (step) {
        Step.Commit -> pluralStringResource(R.plurals.ship_commit, ship?.files ?: 0, ship?.files ?: 0)
        Step.Push -> if ((ship?.ahead ?: 0) > 0) pluralStringResource(R.plurals.ship_push, ship!!.ahead, ship.ahead) else t(R.string.ship_push_branch)
        Step.Open -> t(R.string.ship_open)
        Step.View -> t(R.string.ship_view, ship?.pr?.number ?: 0)
        Step.Delete -> t(R.string.ship_delete)
        Step.Pull -> pluralStringResource(R.plurals.git_pull_step, ship?.behind ?: 0, ship?.behind ?: 0)
        Step.Update -> t(R.string.git_update_step, visibleText(ship?.baseName.orEmpty()))
        Step.Replace -> t(R.string.git_replace_step)
        Step.Continue -> t(R.string.git_continue, ship?.paused?.operation.orEmpty()).trim()
        Step.Discard -> t(R.string.git_discard_step)
        Step.Fetch -> t(R.string.git_fetch_step, visibleText(ship?.remote.orEmpty()))
        Step.Restore -> t(R.string.git_restore_kept)
        Step.CommitPush -> t(R.string.git_commit_push)
        Step.Amend -> t(R.string.git_amend)
        Step.Rebase -> t(R.string.git_rebase_onto, visibleText(ship?.baseName?.ifEmpty { null } ?: ship?.base.orEmpty()))
        Step.Switch -> t(R.string.git_switch)
        Step.CommitPushOpen -> t(R.string.git_commit_push_open)
    }
}

/** What the button says while there is no step, as the window's does: the step it would be, and the line under it says why
 * that cannot be now. Where the repository has no remote, no push and no count of commits to push. */
@Composable
private fun idle(page: ReviewPage): String {
    val ship = page.desk.status ?: return t(R.string.ship_commit_off)
    return when {
        ship.files > 0 -> label(Step.Commit, page)
        ship.ahead > 0 && !ship.remoteless -> label(Step.Push, page)
        ship.published && ship.commits?.list?.isNotEmpty() == true && ship.pr == null -> t(R.string.ship_open)
        else -> t(R.string.ship_commit_off)
    }
}

/** The page of the workspace's pull request, where its computer has one (0.29). */
internal fun ReviewPage.pullPage(number: Long): PullPage? =
    desk.workspace?.takeIf { host.board.able }?.let { PullPage(host, it, number.takeIf { n -> n > 0 }) }

internal fun ReviewPage.next(): Step? = when (desk.status?.let { it.step ?: it.next }) {
    "pull" -> Step.Pull
    "update" -> Step.Update
    "replace" -> Step.Replace
    "continue" -> Step.Continue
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
    // A computer of 0.29 names its steps: the window's list, the phone's part of it.
    if (ship.step != null) {
        val stuck = ship.next == "none" && !(ship.reason.isEmpty() && ship.files == 0)
        val paused = ship.paused
        val calm = paused == null
        // 0.31, in the window's order: Commit and Push, Amend Last Commit, Push, Pull, Fetch, Rebase onto main…, Switch
        // Branch…, Commit, Push and Open Pull Request…; then what else holds now; Delete workspace… last.
        val commits = ship.files > 0 && !stuck && calm
        val remote = ship.remote.isNotEmpty()
        return listOf(
            Step.Continue to (paused != null && paused.unresolved.isEmpty()),
            Step.Commit to commits,
            Step.CommitPush to (commits && remote && ship.behind == 0),
            Step.Amend to (calm && ship.ahead > 0 && ship.head.isNotEmpty()),
            Step.Push to (ship.ahead > 0 && remote && !stuck && calm && ship.behind == 0),
            Step.Pull to (calm && ship.behind > 0 && !ship.rewritten),
            Step.Fetch to (calm && remote),
            Step.Rebase to (calm && ship.head.isNotEmpty() && ship.branch.isNotEmpty() && ship.baseNew > 0),
            Step.Switch to (calm && desk.switchable),
            Step.CommitPushOpen to (commits && remote && ship.behind == 0 && ship.pr == null && ship.checked),
            Step.Replace to (calm && ship.behind > 0 && ship.rewritten && ship.ahead > 0),
            Step.Update to (calm && ship.head.isNotEmpty() && ship.branch.isNotEmpty() && ship.baseNew > 0),
            Step.Open to (ship.checked && ship.pr == null && ship.published && ship.ahead == 0 && ship.commits?.list?.isNotEmpty() == true && !stuck),
            Step.View to (ship.pr != null),
            Step.Restore to (calm && ship.kept != null),
            Step.Discard to (calm && ship.files > 0),
            Step.Delete to (desk.workspace?.deletable == true),
        ).filter { (step, can) -> can && step != main }.map { it.first }
    }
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
        Step.Pull -> desk.bring(update = false)
        Step.Update -> desk.bring(update = true)
        Step.Replace -> desk.replace()
        Step.Continue -> desk.proceed()
        Step.Discard -> desk.discard(desk.status?.changes.orEmpty().flatMap { listOf(it.from, it.path) }.filter { it.isNotEmpty() }.distinct(), all = true)
        Step.Fetch -> desk.fetch()
        Step.Restore -> desk.restoreKept()
        Step.CommitPush -> desk.commit(ShipDesk.After.Push)
        Step.CommitPushOpen -> desk.commit(ShipDesk.After.Open)
        Step.Amend -> desk.amend()
        Step.Rebase -> desk.rebase()
        Step.Switch -> desk.readBranches()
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
        for (step in steps.filter { it != Step.Delete }) DropdownMenuItem(text = { Text(label(step, page), color = if (step == Step.Discard) ink.danger else ink.text) },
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
        ship.paused?.let { paused -> Paused(fleet, page, paused) }
        // Where a computer of 0.29 names no step, the button is off and says the step it would be, as the window's does; one
        // of before has no button then. While Git waits, the block above has the steps.
        val off = main == null && busy == null && ship.step != null
        if (ship.paused == null && (main != null || busy != null || off)) Row(Modifier.fillMaxWidth().height(50.dp).clip(RoundedCornerShape(14.dp))
            .background(if (off) ink.text.copy(alpha = .35f) else ink.text), verticalAlignment = Alignment.CenterVertically) {
            val title = busy?.let { t(it) } ?: main?.let { label(it, page) } ?: if (off) idle(page) else t(R.string.ship_more)
            Row(Modifier.weight(1f).fillMaxHeight().clickable(enabled = busy == null && !off, role = Role.Button) {
                if (main != null) take(fleet, page, main, open) else menu = true
            }.testTag("next-step").semantics { contentDescription = title }, verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center) {
                if (busy != null) {
                    CircularProgressIndicator(Modifier.size(16.dp), color = ink.base, strokeWidth = 2.dp)
                    Spacer(Modifier.width(9.dp))
                }
                Text(title, color = ink.base, fontWeight = FontWeight.SemiBold, fontSize = 16.sp, maxLines = 1)
            }
            // Off, what else can be done is behind the page's "…".
            if (others.isNotEmpty() && !off) Box(Modifier.width(1.dp).fillMaxHeight().background(ink.base.copy(alpha = .18f)))
            if (others.isNotEmpty() && !off) Box {
                val more = t(R.string.ship_more)
                Box(Modifier.width(48.dp).fillMaxHeight().clickable(enabled = busy == null, role = Role.Button) { menu = true }
                    .semantics { contentDescription = more }.testTag("next-more"), contentAlignment = Alignment.Center) {
                    Sign(S.Down, tint = ink.base, size = 18.dp)
                }
                StepsMenu(fleet, page, others, menu) { menu = false }
            }
        }
        // 0.31: Git may merge, rebase or run hooks there for minutes; after four seconds the page says it still works.
        if (slow(busy != null)) Row(Modifier.padding(start = 6.dp, end = 6.dp, top = 9.dp).testTag("changes-still-working"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            CircularProgressIndicator(Modifier.size(13.dp), color = ink.muted, strokeWidth = 1.5.dp)
            Text(t(R.string.git_still_working), color = ink.muted, fontSize = 14.sp)
        }
        desk.discarded?.let { kept -> Discarded(desk, kept) }
        // A computer of 0.29 says one line on the step, or why there is none.
        val line = if (ship.step != null) ship.why.takeIf { ship.paused == null } else ship.reason
        val lines = listOfNotNull(desk.note?.let { it to true }, page.done?.let { it to false },
            line?.takeIf { it.isNotBlank() }?.let { it to false })
        for ((words, wrong) in lines) Text(saidSentences(visibleText(words)), Modifier.padding(start = 6.dp, end = 6.dp, top = 9.dp).testTag("next-note"),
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
    val ship = page.desk.status
    // 0.31: two groups, Staged and Changes, a box on each file; a computer before 0.29 has one list, as before.
    val grouped = ship?.step != null && ship.paused == null
    if (!grouped) {
        item("files") {
            Row(Modifier.fillMaxWidth().padding(start = 10.dp, end = 10.dp, top = 18.dp, bottom = 6.dp)) {
                Text(pluralStringResource(R.plurals.file_count, changed.size, changed.size), Modifier.weight(1f),
                    color = ink.muted, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                if (ship != null && ship.linesComplete && (ship.added > 0 || ship.removed > 0)) Counts(ship.added, ship.removed, 13)
            }
        }
        items(changed, key = { "file/" + it.path }) { file -> FileRow(fleet, page, file, panel, null) }
        return
    }
    val staged = changed.filter { it.staged }
    val unstaged = changed.filter { it.unstaged }
    if (staged.isNotEmpty()) {
        item("staged") { GroupHead(t(R.string.git_staged, staged.size), t(R.string.git_unstage_all), "unstage-all", page) { page.desk.stageAll(false) } }
        items(staged, key = { "staged/" + it.path }) { file -> FileRow(fleet, page, file, panel, true) }
    }
    if (unstaged.isNotEmpty()) {
        item("unstaged") { GroupHead(t(R.string.git_unstaged, unstaged.size), t(R.string.git_stage_all), "stage-all", page) { page.desk.stageAll(true) } }
        items(unstaged, key = { "unstaged/" + it.path }) { file -> FileRow(fleet, page, file, panel, false) }
    }
}

@Composable
private fun GroupHead(title: String, action: String, tag: String, page: ReviewPage, press: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(start = 10.dp, end = 2.dp, top = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), color = ink.muted, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        TextButton(press, Modifier.testTag(tag), enabled = page.desk.working == null) { Text(action, fontSize = 14.sp) }
    }
}

/** What happened to a file, in a word (0.31): Changed, New, Deleted, Renamed, in conflict. */
@Composable
private fun statusWord(file: ChangedFile): Pair<String, Color> = when (file.letter) {
    'A' -> t(R.string.git_file_new) to ink.good
    'D' -> t(R.string.git_file_deleted) to ink.danger
    'R', 'C' -> t(R.string.git_file_renamed) to ink.muted
    'U' -> t(R.string.git_file_conflict) to ink.danger
    else -> t(R.string.git_file_changed) to ink.warning
}

/** A changed file: [staged] its box (ticked in Staged, open in Changes), none in the one list of an older computer; its name,
 * what happened to it in a word, its lines. */
@Composable
private fun FileRow(fleet: Fleet, page: ReviewPage, file: ChangedFile, panel: Boolean, staged: Boolean?) {
    val counts = page.desk.counts[file.path]
    val ship = page.desk.status
    val paused = ship?.paused
    // A computer of 0.29 discards with a long press, as the window's file menu does; not while Git waits.
    val discardable = ship?.step != null && paused == null && page.desk.working == null
    var menu by remember { mutableStateOf(false) }
    Box {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp))
            .combinedClickable(enabled = page.ready, role = Role.Button, onLongClick = if (discardable) ({ menu = true }) else null) {
                // From a wide screen's panel the diff opens over the card.
                if (panel) fleet.open(ReviewPage(page.terminal, focus = file.path))
                else page.preview(file.changes.firstOrNull { it.staged == (staged == true) } ?: file.changes.first())
            }
            .background(if (page.detail?.file?.path == file.path) activeTab else Color.Transparent)
            .padding(start = if (staged != null) 0.dp else 10.dp, end = 10.dp).testTag((if (staged == true) "staged-" else "change-") + file.path),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (staged != null) Checkbox(staged, { on -> page.desk.stage(listOf(file.path), on) }, Modifier.testTag("stage-box-" + file.path),
                enabled = page.desk.working == null, colors = CheckboxDefaults.colors(checkedColor = ink.text, checkmarkColor = ink.base, uncheckedColor = ink.quiet))
            Column(Modifier.weight(1f)) {
                FileName(file, Modifier)
                val (word, tone) = statusWord(file)
                Text(word, color = tone, fontSize = 13.sp, maxLines = 1)
            }
            if (ship != null && paused != null) Settle(page, ship, paused, file.path)
            else if (counts != null) Counts(counts.first, counts.second, 13)
        }
        Menu(menu, { menu = false }) {
            DropdownMenuItem(text = { Text(t(R.string.git_discard_file), color = ink.danger) }, modifier = Modifier.testTag("discard-${file.path}"),
                onClick = {
                    menu = false
                    val row = ship?.changes?.firstOrNull { it.path == file.path }
                    page.desk.discard(listOfNotNull(row?.from?.takeIf { it.isNotEmpty() }, file.path), all = false)
                })
        }
    }
}

/** The branch the commits are counted since, as the computer names it: none where that is the branch itself, as for a
 * repository Moonship did not start a workspace in (`"base":"main"` on `main`, no `baseFrom`), or where it names none; the
 * heading then says the count alone. */
internal fun commitsSince(status: ShipStatus?): String? =
    status?.base?.takeIf { it.isNotEmpty() && it != status.branch }

private fun LazyListScope.commits(fleet: Fleet, page: ReviewPage, panel: Boolean) {
    val list = page.desk.commits ?: return
    if (list.isEmpty()) return
    item("commits") {
        // 0.31: "Commits on this branch · 2", the newest ten first and Show more under them.
        Text(t(R.string.git_commits_here, list.size),
            Modifier.padding(start = 10.dp, end = 10.dp, top = 18.dp, bottom = 6.dp), color = ink.muted, fontSize = 13.sp,
            fontWeight = FontWeight.SemiBold)
    }
    val shown = page.desk.shownCommits
    items(list.take(shown), key = { "commit/" + it.key }) { commit ->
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
    if (list.size > shown) item("commits-more") {
        TextButton({ page.desk.shownCommits = shown + 20 }, Modifier.padding(start = 2.dp).testTag("commits-more")) { Text(t(R.string.git_show_more)) }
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
            if (desk.amending) Text(t(R.string.git_amend), Modifier.padding(start = 4.dp, bottom = 4.dp), fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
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
            // Amending takes what is staged, or nothing but the words anew.
            val ready = text.isNotBlank() && Shipping.validText(text) && (desk.amending || chosen.isNotEmpty()) && desk.working == null
            val label = if (desk.amending) t(R.string.git_amend_now) else when (desk.then) {
                ShipDesk.After.Push -> t(R.string.git_commit_push)
                ShipDesk.After.Open -> t(R.string.git_commit_push_open)
                ShipDesk.After.Nothing -> pluralStringResource(R.plurals.ship_commit_now, chosen.size, chosen.size)
            }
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

/** What Git waits in, as the window's panel says it: what it does, how many files are in conflict, Hand to the Agent while
 * one is, then Continue (dim until none is) and Abort. */
@Composable
private fun Paused(fleet: Fleet, page: ReviewPage, paused: GitPaused) {
    val desk = page.desk
    val ship = desk.status ?: return
    val open = paused.unresolved.size
    Column(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp).testTag("git-paused"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Sign(if (open > 0) S.Failed else S.Check, tint = if (open > 0) ink.danger else ink.good, size = 17.dp)
            Text(pausedTitle(paused), fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        Text(if (open == 0) t(R.string.git_conflict_none, paused.operation) else pluralStringResource(R.plurals.git_conflicts, open, open),
            color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
        val busy = desk.working
        if (busy != null) Row(Modifier.fillMaxWidth().height(46.dp).clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .08f)),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
            CircularProgressIndicator(Modifier.size(16.dp), color = ink.text, strokeWidth = 2.dp)
            Spacer(Modifier.width(9.dp))
            Text(t(busy), fontSize = 15.sp)
        } else {
            val words = remember(ship, paused) { conflictWords(ship, paused) }
            if (open > 0) GitButton(t(R.string.pull_hand), "git-hand", strong = true) {
                desk.workspace?.let { handToAgent(fleet, page.host, it, words) }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                GitButton(t(R.string.git_continue, paused.operation), "git-continue", Modifier.weight(1f), strong = open == 0,
                    enabled = open == 0) { desk.proceed() }
                GitButton(t(R.string.git_abort_step), "git-abort") { desk.abort() }
            }
        }
    }
}

@Composable
private fun GitButton(words: String, tag: String, modifier: Modifier = Modifier.fillMaxWidth(), strong: Boolean = false, enabled: Boolean = true,
    press: () -> Unit) {
    Box(modifier.heightIn(min = 46.dp).clip(RoundedCornerShape(12.dp))
        .background(if (strong) ink.text else ink.text.copy(alpha = if (enabled) .1f else .05f))
        .clickable(enabled = enabled, role = Role.Button, onClick = press).padding(horizontal = 16.dp)
        .semantics { contentDescription = words }.testTag(tag), contentAlignment = Alignment.Center) {
        Text(words, color = if (strong) ink.base else if (enabled) ink.text else ink.quiet, fontSize = 15.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}

@Composable
private fun pausedTitle(paused: GitPaused): String {
    val onto = visibleText(paused.onto)
    val place = if (paused.of > 1 && paused.at > 0) t(R.string.git_place, paused.at, paused.of) else ""
    return when (paused.operation) {
        "merge" -> if (onto.isEmpty()) t(R.string.git_title_merge_bare) else t(R.string.git_title_merge, onto)
        "rebase" -> if (onto.isEmpty()) t(R.string.git_title_rebase_bare, place) else t(R.string.git_title_rebase, onto, place)
        "cherry-pick" -> if (onto.isEmpty()) t(R.string.git_title_pick_bare, place) else t(R.string.git_title_pick, onto, place)
        else -> if (onto.isEmpty()) t(R.string.git_title_revert_bare, place) else t(R.string.git_title_revert, onto, place)
    }
}

/** The two sides of a file in conflict, as names, each with Git's side it is: the branch the work is on, and what comes in.
 * A rebase puts the branch's own commits on top of the other, so Git's ours is then the other's (the window's `sides`). */
@Composable
private fun sides(ship: ShipStatus, paused: GitPaused): List<Pair<String, Boolean>> {
    val branch = visibleText(paused.branch.ifEmpty { ship.branch }).ifEmpty { "HEAD" }
    val onto = when (paused.operation) {
        "merge", "rebase" -> visibleText(paused.onto).ifEmpty { t(R.string.git_side_incoming) }
        "cherry-pick" -> t(R.string.git_side_picked)
        else -> t(R.string.git_side_revert)
    }
    return if (paused.operation == "rebase") listOf(onto to false, branch to true) else listOf(branch to false, onto to true)
}

/** A file in conflict: its choices, folded into one Resolve where the row is narrow; a settled one says what was taken, with Undo. */
@Composable
private fun Settle(page: ReviewPage, ship: ShipStatus, paused: GitPaused, path: String) {
    val desk = page.desk
    val sides = sides(ship, paused)
    val side = { theirs: Boolean -> sides.firstOrNull { it.second == theirs }?.first.orEmpty() }
    val settled = paused.settled(path)
    if (settled != null) {
        val both = conflictHas(settled.kind, false) && conflictHas(settled.kind, true)
        Text(when {
            settled.took == "deleted" -> t(R.string.git_kept_deleted)
            settled.took == "edited" -> t(R.string.git_resolved)
            !both -> t(R.string.git_kept_file)
            else -> t(R.string.git_took, side(settled.took == "theirs"))
        }, color = ink.muted, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (settled.undo) Chip(t(R.string.undo), "settle-undo-$path", desk.working == null) { desk.resolve(path, "undo") }
        return
    }
    if (path !in paused.unresolved) return
    val kind = paused.kind(path)
    val takes = if (conflictHas(kind, false) && conflictHas(kind, true)) sides.map { (name, theirs) ->
        Triple(t(R.string.git_use, name), if (theirs) "theirs" else "ours", t(R.string.git_takes, side(theirs), side(!theirs)))
    } else buildList {
        val keeper = conflictHas(kind, true)
        add(Triple(t(R.string.git_keep_deleted), "delete",
            if (kind == "both-deleted") t(R.string.git_takes_both_deleted) else t(R.string.git_takes_delete, side(keeper))))
        if (kind != "both-deleted") add(Triple(t(R.string.git_keep_file), "keep", t(R.string.git_takes_keep, side(keeper), side(!keeper))))
    }
    BoxWithConstraints {
        // Both chips where the page is wide (an open fold); one Resolve with the choices and what each does on a phone.
        if (maxWidth >= 420.dp) Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((words, how, _) in takes) Chip(words, "settle-$how-$path", desk.working == null) { desk.resolve(path, how) }
        } else Box {
            var open by remember { mutableStateOf(false) }
            Chip(t(R.string.git_resolve), "settle-$path", desk.working == null) { open = true }
            Menu(open, { open = false }) {
                for ((words, how, tip) in takes) DropdownMenuItem(text = {
                    Column {
                        Text(words, fontSize = 15.sp)
                        Text(tip, color = ink.muted, fontSize = 13.sp, lineHeight = 17.sp)
                    }
                }, modifier = Modifier.testTag("settle-$how-$path"), onClick = { open = false; desk.resolve(path, how) })
            }
        }
    }
}

@Composable
private fun Chip(words: String, tag: String, enabled: Boolean, press: () -> Unit) {
    Box(Modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(9.dp)).background(ink.text.copy(alpha = .09f))
        .clickable(enabled = enabled, role = Role.Button, onClick = press).padding(horizontal = 11.dp).testTag(tag),
        contentAlignment = Alignment.Center) {
        Text(words, color = ink.text, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
    }
}

/** "Discarded 3 files." with Undo, while it is the last thing done here. */
@Composable
private fun Discarded(desk: ShipDesk, kept: com.bgnresearch.moonship.bridge.Discarded) {
    val count = desk.discardedCount
    Row(Modifier.fillMaxWidth().padding(start = 6.dp, top = 8.dp).testTag("git-discarded"), verticalAlignment = Alignment.CenterVertically) {
        Text(if (count > 0) pluralStringResource(R.plurals.git_discarded, count, count) else visibleText(kept.message),
            Modifier.weight(1f), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
        TextButton({ desk.undoDiscard() }, Modifier.testTag("git-discard-undo"), enabled = desk.working == null) { Text(t(R.string.undo)) }
    }
}

/** A question before a step that rewrites or throws away: what it changes, in the window's words. */
@Composable
private fun GitAsk(desk: ShipDesk, question: GitQuestion) {
    AlertDialog(onDismissRequest = { desk.asking = null },
        title = { Text(question.title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((line, lost) in question.lines) Text(line, color = if (lost) ink.danger else ink.muted, fontSize = 15.sp, lineHeight = 21.sp)
            }
        },
        confirmButton = {
            TextButton({ desk.answer(question) }, Modifier.testTag("git-confirm")) {
                Text(question.accept, color = if (question.danger) ink.danger else ink.text, fontWeight = FontWeight.SemiBold)
            }
        },
        dismissButton = { TextButton({ desk.asking = null }, Modifier.testTag("git-cancel")) { Text(t(R.string.cancel)) } })
}

/** What the agent is sent for a conflict, as the window words it: the operation, its files, and how to finish it. */
internal fun conflictWords(ship: ShipStatus, paused: GitPaused): String {
    val branch = visibleText(paused.branch.ifEmpty { ship.branch })
    val onto = visibleText(paused.onto)
    val what = when (paused.operation) {
        "merge" -> if (onto.isEmpty()) "a merge into $branch" else "merging $onto into $branch"
        "rebase" -> if (onto.isEmpty()) "a rebase of $branch" else "rebasing $branch onto $onto"
        "cherry-pick" -> "a cherry-pick of \u201c$onto\u201d onto $branch"
        else -> "a revert of \u201c$onto\u201d on $branch"
    }
    val step = if (paused.of > 1 && paused.at > 0) ", at commit ${paused.at} of ${paused.of}" else ""
    val files = paused.conflicts.ifEmpty { paused.unresolved }
    val count = if (files.size == 1) "this file" else "these ${files.size} files"
    val listed = files.take(40).joinToString("") { "- ${visibleText(it)}\n" } + if (files.size > 40) "- and ${files.size - 40} more\n" else ""
    var words = "Git paused $what$step because of conflicts in $count:\n$listed" +
        "Resolve each conflict so that the result keeps what both sides meant, remove the conflict markers, stage the files and run `git ${paused.operation} --continue`."
    if (paused.operation != "merge") words += " If it stops at another conflict, resolve that one the same way until it is done."
    return words
}

/** Switch Branch…: the branches of the folder, the one checked out ticked; one checked out in another folder says where; a
 * new branch from here by its name. Where files are changed they go along, or wait aside in Git's stash. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SwitchSheet(page: ReviewPage, branches: com.bgnresearch.moonship.bridge.Branches) {
    val desk = page.desk
    var keep by remember(branches) { mutableStateOf(false) }
    val name = rememberTextFieldState("")
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet({ desk.branches = null }, sheetState = sheet, containerColor = ink.sheet, contentColor = ink.text,
        modifier = Modifier.sheetEdge().testTag("switch-sheet")) {
        Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 18.dp).imePadding()) {
            Text(t(R.string.git_switch_title), Modifier.padding(start = 4.dp, bottom = 8.dp), fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
            if (branches.changed) Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(keep, role = Role.Switch) { keep = it }
                .padding(horizontal = 4.dp).testTag("switch-keep"), verticalAlignment = Alignment.CenterVertically) {
                Text(t(R.string.git_switch_keep), Modifier.weight(1f), color = ink.text, fontSize = 15.sp, lineHeight = 20.sp)
                Switch(keep, onCheckedChange = null)
            }
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 360.dp)) {
                val local = branches.local
                val remote = branches.remote.filter { r -> local.none { r.endsWith("/$it") } }
                items(local + remote, key = { it }) { branch ->
                    val current = branch == branches.current
                    val elsewhere = branches.held[branch]
                    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp))
                        .clickable(enabled = !current && elsewhere == null && desk.working == null, role = Role.Button) { desk.switch(branch, false, keep) }
                        .padding(horizontal = 8.dp).testTag("switch-$branch"), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Sign(S.Branch, tint = ink.muted, size = 15.dp)
                        Column(Modifier.weight(1f)) {
                            Text(visibleText(branch), color = if (elsewhere != null) ink.quiet else ink.text, fontSize = 15.5.sp, maxLines = 1,
                                overflow = TextOverflow.MiddleEllipsis)
                            if (elsewhere != null) Text(t(R.string.git_switch_held, visibleText(elsewhere.trimEnd('/').substringAfterLast('/'))),
                                color = ink.quiet, fontSize = 13.sp, maxLines = 1)
                        }
                        if (current) Glyph(G.Check, tint = ink.text, size = 18.dp)
                    }
                }
            }
            Spacer(Modifier.height(10.dp))
            val hint = t(R.string.git_switch_new)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                BasicTextField(name, Modifier.weight(1f).heightIn(min = 46.dp).clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .06f))
                    .padding(horizontal = 13.dp, vertical = 12.dp).semantics { contentDescription = hint }.testTag("switch-new-name"),
                    lineLimits = androidx.compose.foundation.text.input.TextFieldLineLimits.SingleLine,
                    textStyle = TextStyle(color = ink.text, fontSize = 16.sp), cursorBrush = SolidColor(ink.tint),
                    decorator = { field -> Box { if (name.text.isEmpty()) Text(hint, color = ink.quiet, fontSize = 16.sp); field() } })
                val typed = name.text.toString().trim()
                TextButton({ desk.switch(typed, true, keep) }, Modifier.testTag("switch-new"), enabled = typed.isNotEmpty() && desk.working == null) {
                    Text(t(R.string.git_switch_create))
                }
            }
            desk.sheetProblem?.let { Text(said(it), Modifier.padding(start = 6.dp, top = 8.dp), color = ink.danger, fontSize = 14.sp) }
        }
    }
}
