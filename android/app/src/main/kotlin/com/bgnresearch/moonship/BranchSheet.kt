package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.tagged
import kotlinx.coroutines.CancellationException

/* What one more press on "New Branch" opens: every branch of the project, on the computer and on its remotes, to find the one that new work starts from. Of a project with several
 * repositories these come first, each with a tick, and the branches of each are behind its row. */

internal class BranchSheet(val page: NewWork) : Panel, Overlay {
    val draft = page.draft
    val query = TextFieldState()
    override val subject: Any get() = listOf("start-branches", draft.id)

    /** Of several repositories the one whose branches are looked through, by its id in the project; none: they stand there with their ticks. */
    var of by mutableStateOf<String?>(null)
        private set
    var failure by mutableStateOf<Say?>(null)
        private set
    /** The branches of those that were opened. */
    private val lists = mutableStateMapOf<String, List<BranchBase>>()

    fun open(one: StartSeveral.One) {
        query.clearText()
        failure = null
        of = one.id
    }

    fun back() { of = null }

    fun branches(one: StartSeveral.One): List<BranchBase>? = lists[one.asks]

    suspend fun read(host: Computer, one: StartSeveral.One) {
        failure = null
        try {
            lists[one.asks] = ProjectDirectory(host::request).bases(one.asks).bases
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            failure = host.ships.words(error)
        }
    }

    /** What is chosen of several repositories holds from now on, and nothing that was chosen while there was one. */
    fun choose(ticks: StartTicks) {
        draft.ticks = ticks
        draft.place = StartPlace.Main
    }
}

@Composable
internal fun BranchSheetScreen(fleet: Fleet, sheet: BranchSheet) {
    val page = sheet.page
    val now = page.shown().now
    // Other words stand in the field: a branch would be chosen for them.
    LaunchedEffect(page.draft === sheet.draft) { if (page.draft !== sheet.draft) fleet.close(sheet) }
    val several = now.several
    val one = several?.ones?.firstOrNull { it.id == sheet.of }
    val rows = rememberLazyListState()
    WholeSheet(t(if (several != null && one == null) R.string.repositories else R.string.branch_other), { if (fleet.panel === sheet) fleet.back() }, "branches",
        about = one?.let { visibleText(it.name) }, back = if (one == null) null else sheet::back) { go ->
        when {
            several == null -> {
                val first = now.defaultBase?.name
                Branches(sheet, now.branches?.bases.orEmpty(), { now.place == if (it.name == first) StartPlace.Main else StartPlace.From(it.name) }) { base ->
                    sheet.draft.place = if (base.name == first) StartPlace.Main else StartPlace.From(base.name)
                    go()
                }
            }
            one == null -> Repositories(sheet, several, rows)
            else -> BranchesOf(sheet, one, now.there?.let { fleet.lookup(it.id) }, connecting(fleet), if (one.id == several.first?.id) now.branches?.bases else sheet.branches(one)) { base ->
                sheet.choose(several.starting(one, base))
                sheet.back()
            }
        }
    }
}

/** The branches of [one] of several repositories, which its computer is asked for as they are opened. */
@Composable
private fun ColumnScope.BranchesOf(sheet: BranchSheet, one: StartSeveral.One, host: Computer?, connect: (Computer) -> Unit, all: List<BranchBase>?, choose: (BranchBase) -> Unit) {
    var asks by remember(one.id) { mutableIntStateOf(0) }
    LaunchedEffect(one.id, host, host?.connectionId, host?.interactive, all == null, asks) { if (all == null && host?.interactive == true) sheet.read(host, one) }
    if (all != null) return Branches(sheet, all, one::starts, choose)
    val place = PlaceState.of(host?.interactive == true, host?.connecting == true, able = true, read = false, failed = sheet.failure != null, empty = false)
    PlaceState(place, visibleText(host?.profile?.name.orEmpty()), Modifier.weight(1f), "branch-place", host?.let { { connect(it) } }, { asks++ },
        failed = sheet.failure?.let { said(it) }.orEmpty(), empty = PlaceWords(""))
}

@Composable
private fun ColumnScope.Branches(sheet: BranchSheet, all: List<BranchBase>, chosen: (BranchBase) -> Boolean, choose: (BranchBase) -> Unit) {
    SearchField(sheet.query, t(R.string.branch_find), "branch-query", most = 256)
    val typed = sheet.query.text.toString()
    val found = remember(all, typed) { ClientSearch(typed).let { search -> all.filter { search.score(it.name) != null } } }
    if (found.isEmpty()) return PlaceState(PlaceState.Empty, "", tag = "branch-none", failed = "",
        empty = PlaceWords(t(R.string.home_no_results, visibleText(typed)), icon = G.Search))
    LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("branch-rows"), contentPadding = PaddingValues(bottom = Measure.margin)) {
        items(found, { it.key }) { base ->
            val taken = chosen(base)
            SignRow(if (base.remote) G.Globe else G.GitBranch, Modifier.tagged("branch-" + base.name).semantics { this.selected = taken }, press = { choose(base) },
                end = if (taken) ({ Glyph(G.Check, tint = Brand.word, size = 20.dp.grown()) }) else null) {
                BranchName(if (base.name == HEAD) t(R.string.branch_commit) else visibleText(base.name), base.short.takeUnless { taken })
            }
        }
    }
}

/** The repositories, each with its tick and with what the branch starts from in it. */
@Composable
private fun ColumnScope.Repositories(sheet: BranchSheet, several: StartSeveral, rows: LazyListState) {
    val say = startWords()
    LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("start-repositories"), rows, contentPadding = PaddingValues(bottom = Measure.margin)) {
        items(several.ones, { it.id }) { one ->
            val fixed = several.fixed(one)
            RepositoryTick(one, when (fixed) {
                null -> null
                StartSeveral.Fixed.Own -> t(R.string.place_own)
                StartSeveral.Fixed.Last -> t(R.string.place_last)
                StartSeveral.Fixed.Never -> saidSentences(visibleText(one.why))
            }, if (one.why.isEmpty()) say.start(visibleText(one.from)) else null, fixed == null, { sheet.choose(several.turned(one)) }) { sheet.open(one) }
        }
        val notes = say.along(several.loose.isNotEmpty(), several.large.map(::visibleText))
        if (notes.isNotEmpty()) item("along") {
            Column(Modifier.inPage().padding(horizontal = Measure.margin).padding(top = 16.dp), Arrangement.spacedBy(6.dp)) {
                for (note in notes) NameText(note, color = ink.muted, style = Type.second)
            }
        }
    }
}

/** A repository with its tick, which a press on its name turns where it is [free], and at its end the branch it starts [from], which opens all it has. Where both have no room beside
 * each other the branch stands under the name. [why]: what keeps the tick as it is. */
@Composable
private fun RepositoryTick(one: StartSeveral.One, why: String?, from: String?, free: Boolean, turn: () -> Unit, open: () -> Unit) {
    val name = visibleText(one.name)
    Layout({
        Row(Modifier.toggleable(one.ticked, enabled = free, role = Role.Checkbox) { turn() }.tagged("start-repository-" + one.name)
            .semantics { contentDescription = listOfNotNull(name, why).joinToString(", ") }.heightIn(min = Measure.target), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(ChangesRow.words).padding(start = Measure.margin, end = 12.dp).alpha(if (free) 1f else .5f), contentAlignment = Alignment.Center) {
                TickRound(if (one.ticked) Tick.On else Tick.Off)
            }
            Text(one.short, Modifier.padding(vertical = 9.dp), color = if (one.ticked) ink.text else ink.muted, style = ChangesRow.name)
        }
        // Read aloud it goes with the name.
        Box { if (why != null) NameText(why, Modifier.tagged("start-why-" + one.name).semantics { hideFromAccessibility() }.padding(end = Measure.margin, bottom = 9.dp), ink.muted, Type.second) }
        Box {
            if (from != null) Row(Modifier.clickable(onClickLabel = t(R.string.place_branches), role = Role.Button, onClick = open).tagged("start-from-" + one.name)
                .semantics(mergeDescendants = true) { contentDescription = "$name, $from" }.heightIn(min = Measure.target).padding(end = Measure.margin),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(from, Modifier.padding(vertical = 6.dp), color = if (one.ticked) ink.muted else ink.quiet, style = Type.second)
                WaySign(G.ChevronRight)
            }
        }
    }, Modifier.inPage().lined()) { (tick, line, starts), space ->
        val width = space.maxWidth
        val words = ChangesRow.words.roundToPx()
        val branch = starts.maxIntrinsicWidth(Constraints.Infinity)
        val beside = tick.maxIntrinsicWidth(Constraints.Infinity) + 12.dp.roundToPx() + branch <= width
        val at = if (beside && branch > 0) width - branch - 12.dp.roundToPx() else width
        val first = tick.measure(Constraints(minWidth = at, maxWidth = at))
        val about = line.measure(Constraints(maxWidth = width - words))
        val from = starts.measure(Constraints(maxWidth = if (beside) branch else width - words))
        // The line belongs to the name, and stands closer to it than two rows do.
        val under = if (about.height == 0) first.height else first.height - 9.dp.roundToPx()
        layout(width, under + about.height + if (beside) 0 else from.height) {
            first.placeRelative(0, 0)
            about.placeRelative(words, under)
            // Beside a name written large the branch stands in the same middle.
            from.placeRelative(if (beside) width - from.width else words, if (beside) (first.height - from.height) / 2 else under + about.height)
        }
    }
}

/** A branch, and its commit's number at the row's end where both fit whole in one line. Else the number stands under the name, which has the row's width. */
@Composable
internal fun BranchName(name: String, number: String?) = Layout({
    NameText(name, style = ChangesRow.name, maxLines = 3)
    if (number != null) Text(number, color = ink.quiet, style = Type.code, maxLines = 1, softWrap = false)
}, Modifier.fillMaxWidth()) { parts, constraints ->
    val loose = constraints.copy(minWidth = 0, minHeight = 0)
    val beside = parts.sumOf { it.maxIntrinsicWidth(Constraints.Infinity) } + 12.dp.roundToPx() <= constraints.maxWidth
    val first = parts[0].measure(loose)
    val second = parts.getOrNull(1)?.measure(loose)
    val height = if (second == null) first.height else if (beside) maxOf(first.height, second.height) else first.height + second.height
    layout(constraints.maxWidth, height) {
        first.placeRelative(0, if (beside) (height - first.height) / 2 else 0)
        second?.placeRelative(if (beside) constraints.maxWidth - second.width else 0, if (beside) (height - second.height) / 2 else first.height)
    }
}
