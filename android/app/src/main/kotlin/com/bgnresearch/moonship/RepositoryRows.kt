package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.AlignmentLine
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.RepositoryLook
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.tagged

/** The repositories of a row that has several, in its Changes: those with changes first, each with its files under its name, then the others, a row
 * each. What is strong is the one the button at the foot takes. [look] opens a file in conflict as it is in its folder, where it can be. */
internal fun LazyListScope.repositories(several: Repositories, look: (ChangesBook) -> ((String) -> Unit)?, open: (ChangesBook, ChangedFile) -> Unit) {
    val order = several.order
    for (one in order.changed) {
        heading(several, one, changed = true)
        if (several.isOpen(one.id)) files(several, one, look, open)
    }
    if (several.calm) item("repositories/none", "none") { Calm() }
    for (one in order.quiet) heading(several, one, changed = false)
    if (order.folded > 0) item("repositories/more", "more") { Others(order.folded, several::showQuiet) }
}

/** At how many rows after the first heading that of [id] stands; none where it is in none of its own. */
internal fun Repositories.placeOf(id: String): Int? {
    val order = order
    var at = 0
    for (one in order.changed) {
        if (one.id == id) return at
        at += 1 + if (isOpen(one.id)) rowsOf(one.id) else 0
    }
    return order.quiet.indexOfFirst { it.id == id }.takeIf { it >= 0 }?.let { at + it + if (calm) 1 else 0 }
}

private fun Repositories.rowsOf(id: String): Int {
    val book = book(id)
    val ship = book.ship ?: return if (book.failure != null) 1 else roomFor(id)
    return (ship.paused?.let(Conflict::files)?.size ?: 0) + book.shown().size
}

/** Room for its files until they are read, so that they come into it. */
private fun Repositories.roomFor(id: String): Int = minOf(looks[id]?.files ?: 0, 30)

private fun LazyListScope.heading(several: Repositories, one: ProjectRepository, changed: Boolean) = item("repository/" + one.id, "repository") {
    val chosen = one.id == several.chosen
    val look = several.looks[one.id]
    // The branch on top of the page is not said once more.
    val branch = look?.branch?.takeIf { it.isNotEmpty() && it != several.looks[several.chosen]?.branch }?.let(Conflict::plain)
    RepositoryHeading(visibleText(one.name), look, gone = one.missing, there = several.isThere(one), chosen = chosen, changed = changed, open = several.isOpen(one.id),
        branch = branch?.let(::visibleText), doing = if (chosen) null else several.doing(one.id) ?: several.book(one.id).doing, short = several.all.short(one), calm = several.calm) { several.press(one.id) }
}

private fun LazyListScope.files(several: Repositories, one: ProjectRepository, look: (ChangesBook) -> ((String) -> Unit)?, open: (ChangesBook, ChangedFile) -> Unit) {
    val book = several.book(one.id)
    val within = Within(one, taken = one.id == several.chosen)
    val ship = book.ship
    val failure = book.failure
    when {
        // What is done in one chooses it.
        ship != null -> {
            ship.paused?.let { paused ->
                conflictRows(book, paused, ship.branch, look(book), within) { path, how ->
                    several.turn(one.id)
                    book.settle(path, how)
                }
            }
            fileRows(book, { open(book, it) }, within) { several.turn(one.id) }
        }
        failure != null -> item("why/" + one.id, "why") {
            NameText(said(failure), Modifier.inPage().padding(start = ChangesRow.words, end = Measure.margin).padding(vertical = 9.dp), ink.danger, Type.second)
        }
        else -> items(several.roomFor(one.id), { "room/${one.id}/$it" }, { "room" }) { Spacer(Modifier.fillMaxWidth().height(Measure.target)) }
    }
}

/** Nothing changed in any of them. */
@Composable
private fun Calm() = Row(Modifier.inPage().tagged("changes-none").heightIn(min = Measure.target).padding(horizontal = Measure.margin, vertical = 9.dp),
    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
    RowSign(G.CircleCheck)
    NameText(t(R.string.repository_calm), color = ink.muted)
}

/** Those with nothing to say, in one row that opens them. */
@Composable
private fun Others(count: Int, open: () -> Unit) = Row(Modifier.inPage().clickable(role = Role.Button, onClick = open).tagged("changes-more-repositories")
    .heightIn(min = Measure.target).padding(horizontal = Measure.margin, vertical = 9.dp),
    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
    FoldSign(open = false)
    NameText(pluralStringResource(R.plurals.repository_more, count, count), color = ink.muted, style = Type.second)
}

/** Whether what is under a name is open, in the column of a row's sign. */
@Composable
private fun FoldSign(open: Boolean) = Box(Modifier.width(ChangesRow.sign), contentAlignment = Alignment.Center) {
    Glyph(if (open) G.ChevronDown else G.ChevronRight, tint = ink.quiet, size = 16.dp)
}

/** One repository by its name: how many files changed in it, its branch where that is another than the chosen one's, and at its end what it waits for,
 * its pull request and its lines. A press chooses it. What has no room goes, the least of it first; its name and a conflict stay.
 *
 * [look] is what waits there; without one only the name is told. [gone]: its folder is not there any more. [there]: it can be chosen. [changed]: it has
 * something to commit, and its files stand under it. [doing] is what is done in it while another is chosen. [short]: its name where the whole one has
 * no room. [calm]: that nothing changed is said over all of them. */
@Composable
internal fun RepositoryHeading(name: String, look: RepositoryLook?, gone: Boolean, there: Boolean, chosen: Boolean, changed: Boolean, open: Boolean, branch: String?,
    doing: Say?, short: String = RepositoryWords.short(name), calm: Boolean = false, press: () -> Unit) {
    val folds = (look?.files ?: 0) > 0
    val problem = if (gone) RepositoryWords.GONE else look?.takeIf { !it.changed }?.problem?.ifEmpty { null }
    val heading = Heading(name, short, look?.files ?: 0, same = look != null && !look.changed && !calm, branch, look?.takeIf { there }?.let(RepositoryWords::waiting),
        look?.pull?.takeIf { there }?.let { PullNote(it.number.toLong(), it.state, it.checks, conflict = false) }, look?.added ?: 0, look?.removed ?: 0,
        counted = look?.complete == true, doing?.let { said(it) }, if (chosen) ink.text else ink.muted)
    val why = problem?.let { saidSentences(it) }
    val spoken = heading.spoken(chosen, why)
    val stands = if (folds) t(if (open) R.string.home_unfolded else R.string.home_folded) else null
    Row(Modifier.inPage().then(if (there) Modifier.clickable(role = Role.Button, onClick = press) else Modifier).tagged("changes-repository-$name")
        .clearAndSetSemantics {
            contentDescription = spoken
            if (stands != null) stateDescription = stands
            heading()
        }
        // A name over its files stands apart from what is above it.
        .padding(top = if (changed) 12.dp else 0.dp).heightIn(min = Measure.target).padding(horizontal = Measure.margin, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        if (folds) FoldSign(open) else Spacer(Modifier.width(ChangesRow.sign))
        when {
            // A sentence is never cut: where it has no room it goes under the name.
            why != null -> NameAndAbout(name, why, Modifier.weight(1f), tint = heading.tint, style = NAME, most = Int.MAX_VALUE)
            largeText -> heading.Stacked(Modifier.weight(1f).padding(vertical = 4.dp))
            else -> heading.Line(Modifier.weight(1f))
        }
    }
}

/** What a repository is called in its heading. */
private val NAME = Type.row.copy(fontWeight = FontWeight.SemiBold)

/** What a heading has to say, for the line that says it. */
private class Heading(val name: String, val short: String, val files: Int, val same: Boolean, val branch: String?, val waiting: RepositoryWords.Waiting?, val pull: PullNote?,
    val added: Int, val removed: Int, val counted: Boolean, val doing: String?, val tint: Color) {

    /** How many files changed in it, or that none did; none of a merge whose files are all settled. */
    @Composable
    fun changes(words: Boolean): String? = when {
        files > 0 -> if (words) pluralStringResource(R.plurals.file_count, files, files) else files.toString()
        same -> t(R.string.repository_same)
        else -> null
    }

    /** The heading read aloud: "web, chosen, 3 files, 42 added, 7 removed". [why]: nothing can be done in it. */
    @Composable
    fun spoken(chosen: Boolean, why: String?): String = listOfNotNull(name, if (chosen) t(R.string.repository_chosen) else null, why ?: changes(words = true),
        branch?.let { t(R.string.panel_on_branch, it) }, doing, waiting?.takeIf { doing == null }?.let { said(it.words) }, pull?.takeIf { doing == null }?.said(),
        added.takeIf { counted && it > 0 }?.let { pluralStringResource(R.plurals.repository_added, it, it) },
        removed.takeIf { counted && it > 0 }?.let { pluralStringResource(R.plurals.repository_removed, it, it) }).joinToString(", ")

    // Its parts.

    /** In the line each is cut in its middle where it has no room. Under the name it goes on in the next one. */
    @Composable
    fun Words(words: String, modifier: Modifier = Modifier, color: Color = ink.muted, style: TextStyle = Type.second) =
        if (largeText) NameText(words, modifier, color, style)
        else Text(words, modifier, color = color, style = style, overflow = TextOverflow.MiddleEllipsis, softWrap = false, maxLines = 1)

    @Composable
    fun Branch(modifier: Modifier = Modifier) = Row(modifier, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        AtFirstLine(Type.second, width = 13.dp) { Glyph(G.GitBranch, tint = ink.muted, size = 13.dp.grown()) }
        Words(branch.orEmpty())
    }

    @Composable
    fun Waits(modifier: Modifier = Modifier) = waiting?.let { Words(said(it.words), modifier, it.tint(ink)) }

    @Composable
    fun Doing(modifier: Modifier = Modifier) = Row(modifier, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        AtFirstLine(Type.second, width = 14.dp) { TurningRing(size = 14.dp.grown(), tint = ink.muted) }
        Words(doing.orEmpty())
    }

    /** All in one line, with what has room there. */
    @Composable
    fun Line(modifier: Modifier) = Layout({
        Words(name, Modifier.layoutId(Part.Name), tint, NAME)
        if (short != name) Words(short, Modifier.layoutId(Part.Short), tint, NAME)
        changes(words = true)?.let { Words(it, Modifier.layoutId(Part.Files)) }
        changes(words = false)?.let { Words(it, Modifier.layoutId(Part.Count)) }
        if (branch != null) Branch(Modifier.layoutId(Part.Branch))
        if (doing != null) Doing(Modifier.layoutId(Part.Doing)) else {
            if (waiting != null) Waits(Modifier.layoutId(if (waiting.held) Part.Held else Part.Waits))
            if (pull != null) Box(Modifier.layoutId(Part.Pull)) { PullMark(pull) }
            if (counted && added + removed > 0) LineCounts(added, removed, Modifier.layoutId(Part.Lines))
        }
    }, modifier) { pieces, constraints ->
        val by = pieces.associateBy { it.layoutId as Part }
        val room = constraints.maxWidth
        val gap = 8.dp.roundToPx()
        fun wide(piece: Measurable) = piece.maxIntrinsicWidth(Constraints.Infinity)
        fun parts(fit: Fit) = Part.entries.mapNotNull { part -> by[part]?.takeIf { fit.shows(part, Part.Short in by) }?.let { part to it } }
        val shown = Fit.entries.map(::parts).let { all -> all.firstOrNull { one -> one.sumOf { wide(it.second) } + gap * (one.size - 1) <= room } ?: all.last() }
        // The rest whole; the name has what they leave.
        val placed = shown.map { (part, piece) ->
            val left = if (part.isName) room - shown.sumOf { if (it.first.isName) 0 else wide(it.second) + gap } else Constraints.Infinity
            part to piece.measure(Constraints(maxWidth = left.coerceAtLeast(0)))
        }
        fun line(at: Int) = placed[at].second[FirstBaseline].takeIf { it != AlignmentLine.Unspecified } ?: (placed[at].second.height * 4 / 5)
        // All of it on one line of writing.
        val over = placed.indices.maxOf(::line)
        layout(room, placed.indices.maxOf { over - line(it) + placed[it].second.height }) {
            var from = 0
            var to = room - placed.filter { it.first.atEnd }.let { ends -> ends.sumOf { it.second.width } + gap * (ends.size - 1).coerceAtLeast(0) }
            placed.forEachIndexed { at, (part, piece) ->
                piece.placeRelative(if (part.atEnd) to else from, over - line(at))
                if (part.atEnd) to += piece.width + gap else from += piece.width + gap
            }
        }
    }

    /** Where the words are large each stands under the name. */
    @Composable
    fun Stacked(modifier: Modifier) = Column(modifier, Arrangement.spacedBy(4.dp)) {
        NameText(name, color = tint, style = NAME, maxLines = 2)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            changes(words = true)?.let { NameText(it, color = ink.muted, style = Type.second) }
            if (doing == null && counted) LineCounts(added, removed)
        }
        if (doing != null) Doing() else {
            Waits()
            if (pull != null) PullMark(pull)
        }
        if (branch != null) Branch()
    }

    /** What can stand in the line, from its start to its end. */
    private enum class Part(val atEnd: Boolean = false) {
        Name, Short, Files, Count, Branch, Doing(true), Held(true), Waits(true), Pull(true), Lines(true);
        val isName get() = this == Name || this == Short
    }

    /** What a line has room for, the most first: a long name is cut in its middle, "3 files" is only how many, and then the branch goes, the lines, and
     * what is to be pushed. */
    private enum class Fit(vararg val without: Part) {
        Whole(Part.Short, Part.Count), Shorter(Part.Name, Part.Count), Counted(Part.Name, Part.Files), NoBranch(Part.Name, Part.Files, Part.Branch),
        NoLines(Part.Name, Part.Files, Part.Branch, Part.Lines), Least(Part.Name, Part.Files, Part.Branch, Part.Lines, Part.Waits);

        /** [cut]: its name has a shorter form. Without one it stands as it is. */
        fun shows(part: Part, cut: Boolean) = part == Part.Name && !cut || part !in without
    }
}
