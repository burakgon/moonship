package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.triStateToggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.constrainWidth
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.GitPaused
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.PullRequest
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.tagged

/** What the rows of Changes and of its pages share. */
internal object ChangesRow {
    /** The column of a row's sign. */
    val sign = 24.dp

    /** From the edge to the words after a sign. The line under a row begins there. */
    val words = Measure.margin + sign + 12.dp

    /** What a file, a branch or a pull request is called. */
    val name = Type.row.copy(fontWeight = FontWeight.Medium)
}

/** A line under a row, from where its words begin to the page's margin. */
@Composable
internal fun Modifier.lined(from: Dp = ChangesRow.words): Modifier {
    val line = Plane.line
    return drawBehind {
        val thick = .75.dp.toPx()
        val y = size.height - thick / 2
        drawLine(line, Offset(from.toPx(), y), Offset(size.width - Measure.margin.toPx(), y), thick)
    }
}

/** A row's sign, in a column of its own and in the middle of a line of [style]. It grows no further than the column is wide: where the words
 * are large, they need the room. */
@Composable
internal fun RowSign(sign: G, tint: Color = ink.muted, style: TextStyle = Type.row) {
    val high = with(LocalDensity.current) { style.lineHeight.toDp() }
    Box(Modifier.width(ChangesRow.sign).heightIn(min = high), contentAlignment = Alignment.Center) {
        Glyph(sign, tint = tint, size = minOf(18.dp.grown(), ChangesRow.sign))
    }
}

/** A row by its [sign] and what it says beside it. [first] keeps the sign at the first of several lines of [style]. [press] is what it opens,
 * and [end] the sign of that. */
@Composable
internal fun SignRow(sign: G, modifier: Modifier = Modifier, tint: Color = ink.muted, style: TextStyle = Type.row, first: Boolean = false,
    press: (() -> Unit)? = null, enabled: Boolean = true, does: String? = null, end: (@Composable () -> Unit)? = null, content: @Composable () -> Unit) =
    Row(Modifier.inPage().then(if (press == null) Modifier.semantics(mergeDescendants = true) {}
        else Modifier.clickable(enabled, onClickLabel = does, role = Role.Button, onClick = press)).then(modifier).lined().heightIn(min = Measure.target)
        .padding(horizontal = Measure.margin, vertical = 9.dp), verticalAlignment = if (first) Alignment.Top else Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        RowSign(sign, tint, style)
        Box(Modifier.weight(1f)) { content() }
        if (end != null) end()
    }

/** The sign at a row's end for what a press on it opens. */
@Composable
internal fun WaySign(sign: G) = Glyph(sign, tint = ink.quiet, size = 16.dp)

/** What a row is called and, in quieter words, what there is to say of it: side by side while both fit whole in one line, else under each other, the
 * second in [most] lines. */
@Composable
internal fun NameAndAbout(name: String, about: String?, modifier: Modifier = Modifier, lines: Int = 3, tint: Color = ink.text, style: TextStyle = ChangesRow.name,
    most: Int = 2) = Layout({
    NameText(name, color = tint, style = style, maxLines = lines)
    if (!about.isNullOrEmpty()) NameText(about, color = ink.muted, style = Type.second, maxLines = most)
}, modifier) { pieces, constraints ->
    val loose = constraints.copy(minWidth = 0, minHeight = 0)
    val gap = 12.dp.roundToPx()
    val beside = pieces.size > 1 && pieces.sumOf { it.maxIntrinsicWidth(Constraints.Infinity) } + gap <= constraints.maxWidth
    val first = pieces.first().measure(loose)
    val second = pieces.getOrNull(1)?.measure(loose)
    when {
        second == null -> layout(constraints.constrainWidth(first.width), first.height) { first.placeRelative(0, 0) }
        beside -> {
            // Both on one line of writing.
            val line = maxOf(first[FirstBaseline], second[FirstBaseline])
            val over = line - first[FirstBaseline]
            val under = line - second[FirstBaseline]
            layout(constraints.constrainWidth(first.width + gap + second.width), maxOf(over + first.height, under + second.height)) {
                first.placeRelative(0, over)
                second.placeRelative(first.width + gap, under)
            }
        }
        else -> {
            val between = 2.dp.roundToPx()
            layout(constraints.constrainWidth(maxOf(first.width, second.width)), first.height + between + second.height) {
                first.placeRelative(0, 0)
                second.placeRelative(0, first.height + between)
            }
        }
    }
}

/** The branch by its name; without one, the commit that is checked out. Empty where nobody has told it yet. */
@Composable
internal fun branchName(book: ChangesBook): String {
    val ship = book.ship ?: return visibleText(book.reading?.repo?.branch ?: book.item?.branch.orEmpty())
    val branch = ship.branch.ifEmpty { ship.paused?.branch.orEmpty() }
    return when {
        branch.isNotEmpty() -> visibleText(Conflict.plain(branch))
        ship.head.isEmpty() -> t(R.string.changes_no_branch)
        else -> t(R.string.changes_detached, ship.head.take(7))
    }
}

/** The branch and where it comes from, or what Git does to it now. [switch] opens the branches it can be switched to. Of several repositories it is the
 * chosen one's, which is said by the name of that [repository] where it is read aloud. */
@Composable
internal fun BranchRow(name: String, ship: ShipStatus?, ready: Boolean, switch: (() -> Unit)?, repository: String? = null) {
    val about = ship?.paused?.let { said(Conflict.doing(it)) } ?: ship?.since?.let { t(R.string.changes_from, visibleText(Conflict.plain(it))) }
    SignRow(G.GitBranch, Modifier.tagged(if (switch == null) "changes-branch" else "changes-switch"), press = switch, enabled = ready, does = t(R.string.changes_switch),
        end = if (switch == null) null else ({ WaySign(G.ChevronsUpDown) })) {
        NameAndAbout(name, about, if (repository == null) Modifier else
            Modifier.clearAndSetSemantics { contentDescription = listOfNotNull(repository, name, about).joinToString(", ") })
    }
}

/** The branch's pull request: its number, where it stands and its checks. [out]: it opens on GitHub, where the computer has no page for it. */
@Composable
internal fun RequestRow(pull: PullRequest, out: Boolean, open: () -> Unit) =
    SignRow(G.GitPullRequest, Modifier.tagged("changes-pr"), press = open, end = { WaySign(if (out) G.ExternalLink else G.ChevronRight) }) {
        val checks = when (pull.checks.takeUnless { pull.state == "merged" }) {
            "failing" -> Status.Failed to R.string.changes_checks_failing
            "running" -> Status.Working to R.string.changes_checks_running
            "passing" -> Status.Done to R.string.changes_checks_passed
            else -> null
        }
        val state = t(when (pull.state) {
            "merged" -> R.string.changes_pull_merged
            "closed" -> R.string.changes_pull_closed
            "draft" -> R.string.changes_pull_draft
            else -> R.string.changes_pull_open
        })
        WordsAndEnd(Type.row, gap = 12.dp, below = 4.dp, end = checks?.let { (sign, words) -> {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                StatusGlyph(sign, size = minOf(18.dp.grown(), ChangesRow.sign), silent = true)
                NameText(t(words), color = ink.muted, style = Type.second)
            }
        } }) { NameAndAbout("#${pull.number}", state) }
    }

/** GitHub could not be asked for the branch's pull request, and why; or that there is none, where others beside it have one. */
@Composable
internal fun MissedRow(words: String, sign: G = G.GitPullRequest) = SignRow(sign, Modifier.tagged("changes-no-github"), style = Type.second, first = true) {
    NameText(saidSentences(visibleText(words)), color = ink.muted, style = Type.second)
}

/** The repository runs programs of its own, its [hooks] for one, and nobody has allowed them yet: Git takes no step here until someone does,
 * in the window on the computer. */
@Composable
internal fun ProgramsRow(hooks: Boolean) = SignRow(G.Hand, Modifier.tagged("changes-programs"), ink.warning, first = true) {
    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
        NameText(t(if (hooks) R.string.changes_hooks_wait else R.string.changes_settings_wait))
        NameText(t(R.string.changes_allow_there), color = ink.muted, style = Type.second)
    }
}

/** The name of a part of the page, and at the end of its line what there is to say of all of it. */
@Composable
internal fun PartTitle(title: String, tag: String = "", end: (@Composable () -> Unit)? = null) =
    Row(Modifier.inPage().padding(end = Measure.margin), verticalAlignment = Alignment.CenterVertically) {
        SectionTitle(title, Modifier.weight(1f), tag)
        if (end != null) Box(Modifier.padding(top = 12.dp, bottom = 4.dp)) { end() }
    }

/** A file by its name, and its folder after it in grey; under it where the words are large. */
@Composable
internal fun PathName(path: String, modifier: Modifier = Modifier) {
    val shown = visibleText(path)
    val name = shown.substringAfterLast('/')
    val folder = shown.substringBeforeLast('/', "")
    if (largeText) Column(modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        NameText(name, style = ChangesRow.name, maxLines = 2)
        if (folder.isNotEmpty()) NameText(folder, color = ink.muted, style = Type.second, maxLines = 2)
    } else Row(modifier, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        // The folder gives way first, from its start, and then the name in its middle: what is left still tells it from the others.
        Text(name, Modifier.alignByBaseline(), color = ink.text, style = ChangesRow.name, overflow = TextOverflow.MiddleEllipsis, maxLines = 1)
        if (folder.isNotEmpty()) Text(folder, Modifier.weight(1f, fill = false).alignByBaseline(), color = ink.muted, style = Type.second,
            overflow = TextOverflow.StartEllipsis, maxLines = 1)
    }
}

/** How many lines came and went, in one word of one colour: "+17 −3", and "+17" where none went. Nothing where neither did. */
internal fun lineWords(added: Int, removed: Int): String? =
    listOfNotNull("+$added".takeIf { added > 0 }, "−$removed".takeIf { removed > 0 }).joinToString(" ").ifEmpty { null }

/** How many lines came and went: "+17 −3". A new empty file and a name alone bring none. */
@Composable
internal fun LineCounts(added: Int, removed: Int, modifier: Modifier = Modifier) {
    if (added + removed <= 0) return
    val spoken = t(R.string.changes_lines, added, removed)
    val came = ink.good
    val went = ink.danger
    Text(buildAnnotatedString {
        if (added > 0) withStyle(SpanStyle(came)) { append("+$added") }
        if (added > 0 && removed > 0) append(' ')
        if (removed > 0) withStyle(SpanStyle(went)) { append("−$removed") }
    }, modifier.clearAndSetSemantics { contentDescription = spoken }, style = Type.code, softWrap = false, maxLines = 1)
}

/** Git's letter for what happened to a file, in its colour; said in a word. */
@Composable
internal fun ChangeLetter(code: Char) {
    val word = t(when (code) {
        'A' -> R.string.changes_file_new
        'D' -> R.string.changes_file_deleted
        'R' -> R.string.changes_file_renamed
        'U' -> R.string.changes_file_conflict
        else -> R.string.changes_file_changed
    })
    Text(code.toString(), Modifier.clearAndSetSemantics { contentDescription = word }, color = when (code) {
        'A' -> ink.good
        'D', 'U' -> ink.danger
        else -> ink.warning
    }, style = Type.code)
}

/** Whether a file goes into the next commit: a press puts it in whole, or takes it out. A dash says that only a part of it is staged. The finger
 * has all of the row before the file's own words. What the button at the foot does not take, being of another repository, is a ring in place of the
 * full round ([taken]). [tag] knows the file. */
@Composable
private fun FileMark(file: ChangedFile, tick: Tick, enabled: Boolean, taken: Boolean, tag: String, press: () -> Unit) {
    val place = Modifier.width(ChangesRow.words).heightIn(min = Measure.target)
    if (file.unmerged) {
        Box(place.padding(start = Measure.margin, end = 12.dp), contentAlignment = Alignment.Center) { StatusGlyph(Status.Failed, size = 18.dp, silent = true) }
        return
    }
    val words = t(if (tick == Tick.On) R.string.changes_unstage else R.string.changes_stage, visibleText(file.path))
    val state = when (tick) {
        Tick.On -> ToggleableState.On
        Tick.Part -> ToggleableState.Indeterminate
        Tick.Off -> ToggleableState.Off
    }
    Box(place.triStateToggleable(state, enabled, Role.Checkbox, onClick = press).tagged("mark-$tag").semantics { contentDescription = words }
        .padding(start = Measure.margin, end = 12.dp).alpha(if (enabled) 1f else .5f), contentAlignment = Alignment.Center) { TickRound(tick, taken) }
}

/** The round of a tick: full, or a ring where it is not [taken]. */
@Composable
internal fun TickRound(tick: Tick, taken: Boolean = true) {
    val size = minOf(20.dp.grown(), ChangesRow.sign)
    if (tick == Tick.Off) Glyph(G.Circle, tint = ink.quiet, size = size)
    // As wide as the ring round it is while it is empty.
    else Box(Modifier.size(size * .92f).then(if (taken) Modifier.background(ink.text, CircleShape) else Modifier.border(1.5.dp, ink.muted, CircleShape)),
        contentAlignment = Alignment.Center) {
        Glyph(if (tick == Tick.On) G.Check else G.Minus, tint = if (taken) ink.base else ink.muted, size = size * .64f)
    }
}

/** A changed file: what the next commit takes of it, where a commit can be made here ([tick]), Git's letter, its name and folder, and its lines.
 * Held, it offers what it can do alone ([discard]): back to how the last commit has it. [tag] is its path, after the name of its repository where
 * there are several, and [taken] whether the button at the foot is for that one. */
@Composable
internal fun ChangedRow(file: ChangedFile, tick: Tick?, marks: Boolean, mark: () -> Unit, open: () -> Unit, discard: (() -> Unit)?, tag: String = file.path,
    taken: Boolean = true) {
    var held by remember { mutableStateOf(false) }
    val gone = file.code == 'D'
    val single = t(if (gone) R.string.changes_restore_file else R.string.changes_discard_file)
    Row(Modifier.inPage().lined(if (tick == null) Measure.margin else ChangesRow.words), verticalAlignment = Alignment.CenterVertically) {
        if (tick != null) FileMark(file, tick, marks, taken, tag, mark)
        Box(Modifier.weight(1f)) {
            Row(Modifier.fillMaxWidth().combinedClickable(role = Role.Button, onLongClickLabel = if (discard == null) null else single,
                onLongClick = if (discard == null) null else ({ held = true }), onClick = open).tagged("change-$tag").heightIn(min = Measure.target)
                .padding(start = if (tick == null) Measure.margin else 0.dp, end = Measure.margin).padding(vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                ChangeLetter(file.code)
                val lines: @Composable () -> Unit = { if (file.added != null) LineCounts(file.added, file.removed ?: 0) }
                if (largeText) Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    PathName(file.path)
                    lines()
                } else {
                    PathName(file.path, Modifier.weight(1f))
                    lines()
                }
            }
            if (discard != null) MenuPopup(held, { held = false }) {
                group { item(single, if (gone) G.RotateCcw else G.Undo2, "discard-$tag", danger = !gone, onClick = discard) }
            }
        }
    }
}

/** A file in conflict: under its name what settles it, or what became of it, with the way back where there is one. A press on it opens the
 * file, to settle it by hand; none where it is not there. [tag] is as that of a changed file. */
@Composable
internal fun ConflictRow(path: String, paused: GitPaused, branch: String, settling: Boolean, enabled: Boolean, open: (() -> Unit)?, tag: String = path,
    settle: (String) -> Unit) {
    val stands = path in paused.unresolved
    val ended = Conflict.outcome(paused, path, branch)?.let { said(it) }
    val torn = t(R.string.changes_file_conflict)
    val ways = when {
        stands -> Conflict.takes(paused, path, branch).map { said(it.words) to it.how }
        Conflict.undoes(paused, path) -> listOf(t(R.string.kit_undo) to "undo")
        else -> emptyList()
    }
    Column(Modifier.inPage().lined()) {
        val opens = t(R.string.changes_open_file)
        Row((if (open == null) Modifier else Modifier.clickable(onClickLabel = opens, role = Role.Button, onClick = open)).tagged("conflict-open-$tag")
            .semantics(mergeDescendants = true) {}.fillMaxWidth().heightIn(min = Measure.target).padding(horizontal = Measure.margin, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.width(ChangesRow.sign).then(if (stands) Modifier.semantics { contentDescription = torn } else Modifier), contentAlignment = Alignment.Center) {
                StatusGlyph(if (stands) Status.Failed else Status.Done, size = 18.dp, silent = true)
            }
            val outcome: @Composable () -> Unit = {
                // What became of it, or that it is on its way.
                if (settling) TurningRing(size = 18.dp, tint = ink.muted)
                else if (ended != null) NameText(ended, if (largeText) Modifier else Modifier.atMostHalf(), ink.muted, Type.second, maxLines = 2)
            }
            if (largeText) Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                PathName(path)
                outcome()
            } else {
                PathName(path, Modifier.weight(1f))
                outcome()
            }
        }
        // Under each other the finger's room keeps them apart, but for the largest text, which fills it.
        if (ways.isNotEmpty()) FlowRow(Modifier.padding(start = ChangesRow.words, end = Measure.margin, bottom = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(Measure.gap), verticalArrangement = Arrangement.spacedBy(if (largeText) Measure.gap else 0.dp)) {
            for ((words, how) in ways) SideWay(words, "settle-$how-$tag", enabled && !settling) { settle(how) }
        }
    }
}

/** No wider than half of the row, so that a long name at its end leaves the file its own. */
private fun Modifier.atMostHalf(): Modifier = layout { measurable, constraints ->
    val placed = measurable.measure(constraints.copy(minWidth = 0, maxWidth = constraints.maxWidth / 2))
    layout(placed.width, placed.height) { placed.placeRelative(0, 0) }
}

/** One of a row's own ways to settle it, side by side where they fit and under each other where a branch's name is long. Less of it is seen than
 * the finger has. */
@Composable
internal fun SideWay(words: String, tag: String, enabled: Boolean, press: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(Modifier.heightIn(min = Measure.target).clickable(source, null, enabled, role = Role.Button, onClick = press).tagged(tag), contentAlignment = Alignment.Center) {
        Box(Modifier.heightIn(min = 36.dp).clip(CircleShape).background(if (enabled) Plane.field else ink.text.copy(alpha = .07f)).indication(source, LocalIndication.current)
            .padding(horizontal = 14.dp, vertical = 7.dp), contentAlignment = Alignment.Center) {
            NameText(words, color = if (enabled) ink.text else ink.muted.copy(alpha = .7f), style = ChangesRow.name, maxLines = 2)
        }
    }
}

/** A commit by its subject, and how long ago it was made. */
@Composable
internal fun CommitRow(commit: ChangesBook.Commits.Row, clock: Long, open: () -> Unit) =
    SignRow(G.CircleDot, Modifier.tagged("changes-commit-" + commit.subject), first = largeText, press = open) {
        // One whose computer does not say when has none.
        val age: @Composable () -> Unit = { if (commit.time > 0) Text(short(commit.time, clock), color = ink.muted, style = Type.second, softWrap = false, maxLines = 1) }
        if (largeText) Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            NameText(visibleText(commit.subject), maxLines = 3)
            age()
        } else Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(visibleText(commit.subject), Modifier.weight(1f), color = ink.text, style = Type.row, overflow = TextOverflow.Ellipsis, maxLines = 1)
            age()
        }
    }

/** How long ago, in a row's shortest words: "now", "4m", "2h". [time] is in seconds since 1970. */
@Composable
private fun short(time: Long, clock: Long): String {
    val (unit, count) = ago(clock, time * 1000)
    return if (unit == Ago.Now) t(unit.words) else t(unit.words, count)
}

/** The files in conflict while Git waits: those to settle and those that are settled. [look] opens one, where its files can be opened. */
internal fun LazyListScope.conflicts(book: ChangesBook, paused: GitPaused, branch: String, look: ((String) -> Unit)?) {
    val files = Conflict.files(paused)
    if (files.isEmpty()) return
    val open = paused.unresolved.size
    item("conflicts", "title") {
        val done = files.size - open
        PartTitle(if (open == 0) t(R.string.changes_settled_all) else pluralStringResource(R.plurals.changes_conflicts, open, open), "changes-paused",
            end = if (done == 0 || open == 0) null else ({ NameText(t(R.string.changes_settled, done), color = ink.muted, style = Type.second) }))
    }
    conflictRows(book, paused, branch, look) { path, how -> book.settle(path, how) }
}

/** What the rows of one repository are known by, where there are several: a file of the same name may lie in each. */
internal class Within(val repository: ProjectRepository, val taken: Boolean) {
    val key get() = repository.id + "/"
    val tag get() = repository.name + ":"
}

/** A row for each file in conflict, with the ways to settle it. */
internal fun LazyListScope.conflictRows(book: ChangesBook, paused: GitPaused, branch: String, look: ((String) -> Unit)?, within: Within? = null,
    settle: (String, String) -> Unit) = items(Conflict.files(paused), { "conflict/${within?.key.orEmpty()}$it" }, { "conflict" }) { path ->
    ConflictRow(path, paused, branch, book.settling.any { it.first == path }, book.ready && (book.step == null || book.step == ChangesBook.Step.Settling),
        look?.takeIf { Conflict.stands(paused, path) }?.let { { it(path) } }, within?.tag.orEmpty() + path) { settle(path, it) }
}

/** While Git waits, the files in conflict stand over the others by themselves, and the operation takes these as they are. */
internal fun ChangesBook.shown(): List<Pair<ChangedFile, Tick>> {
    val apart = ship?.paused?.let { (it.conflicts + it.unresolved).toSet() }.orEmpty()
    return choice.files.filter { it.first.path !in apart }
}

/** The changed files under how many they are. */
internal fun LazyListScope.changedFiles(book: ChangesBook, open: (ChangedFile) -> Unit) {
    val ship = book.ship
    val count = book.shown().size
    if (count == 0) return
    item("files", "title") {
        PartTitle(pluralStringResource(R.plurals.file_count, count, count), "changes-files",
            end = if (ship == null || !ship.linesComplete || ship.paused != null) null else ({ LineCounts(ship.added, ship.removed) }))
    }
    fileRows(book, open)
}

/** The changed files, each with a mark for what the next commit takes of it. [first] comes before what is done with one of them. */
internal fun LazyListScope.fileRows(book: ChangesBook, open: (ChangedFile) -> Unit, within: Within? = null, first: () -> Unit = {}) {
    val ship = book.ship
    // Only a workspace's files can be committed from here.
    val marked = ship?.paused == null && book.item != null && ship?.changes != null
    // Of one that Moonship there can put back: not while Git waits, which would take it as settled.
    val single = marked && ship.step != null && book.ready && book.step == null
    items(book.shown(), { "file/" + within?.key.orEmpty() + it.first.path }, { "file" }) { (file, tick) ->
        ChangedRow(file, tick.takeIf { marked }, book.marks, {
            first()
            book.press(file)
        }, { open(file) }, if (!single) null else ({
            first()
            book.take(Onward.Discard, file.names)
        }), within?.tag.orEmpty() + file.path, within?.taken != false)
    }
}

/** The branch's commits: those its remote does not have yet, then the rest. Of several repositories they are the chosen one's, and say its name. */
internal fun LazyListScope.commits(book: ChangesBook, clock: Long, open: (ChangesBook.Commits.Row) -> Unit) {
    val commits = book.commits
    val whole = book.ship?.remoteless == true
    val name = book.name
    fun part(key: String, rows: List<ChangesBook.Commits.Row>, words: Int, bare: Int, last: Boolean) {
        if (rows.isEmpty()) return
        val more = last && commits.more
        // "+" where the list goes on.
        val count = "${rows.size}" + if (more) "+" else ""
        item(key, "title") { PartTitle(if (name == null) t(words, count) else said(Say.of(bare).within(name)) + " · " + count, "changes-$key") }
        items(rows, { "commit/" + it.key }, { "commit" }) { CommitRow(it, clock) { open(it) } }
        if (more) item("$key/more", "more") {
            Row(Modifier.inPage().clickable(book.ready && !book.readingOlder, role = Role.Button) { book.showMore() }.tagged("changes-commits-more")
                .heightIn(min = Measure.target).padding(start = ChangesRow.words, end = Measure.margin), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                NameText(t(R.string.changes_more), color = Brand.word, style = ChangesRow.name)
                if (book.readingOlder) TurningRing(size = 16.dp, tint = ink.muted)
            }
        }
    }
    part("unpushed", commits.unpushed, R.string.changes_commits_unpushed, R.string.repository_commits_unpushed, last = commits.pushed.isEmpty())
    part("pushed", commits.pushed, if (whole) R.string.changes_commits else R.string.changes_commits_pushed,
        if (whole) R.string.repository_commits else R.string.repository_commits_pushed, last = true)
}
