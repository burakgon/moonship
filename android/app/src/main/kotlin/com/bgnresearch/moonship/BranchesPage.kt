package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Branches
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.OnOff
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.toEnd

/** The branches a project's folder can go to, by where each is, and among them what is typed. */
internal class BranchChoice(private val current: String, private val local: List<String>, private val remote: List<String>, held: Map<String, String>) {
    constructor(branches: Branches) : this(branches.current, branches.local, branches.remote, branches.held)

    enum class Where(@param:StringRes val title: Int) {
        Here(R.string.changes_branches_here), Remotes(R.string.changes_branches_remotes),

        /** Checked out in another folder: Git lets no second one have it. */
        Folders(R.string.changes_branches_folders),

        /** None yet: it is made from the branch that is checked out. */
        New(R.string.changes_branches_new),
    }

    /** [folder] is the one that has the branch checked out. */
    data class Row(val name: String, val folder: String = "")

    private val held = held.toSortedMap()

    /** Those that hold what is [typed], and a new branch of that name where there is none and Git takes it for one. */
    fun rows(typed: String): List<Pair<Where, List<Row>>> {
        val name = typed.trim()
        val sought = name.fileFold()
        fun List<Row>.fit() = filter { sought in it.name.fileFold() }.take(MOST)
        val known = name == current || name in local || name in held || remote.any { it.substringAfter('/') == name }
        return listOf(
            Where.Here to local.map { Row(it) }.fit(), Where.Remotes to remote.map { Row(it) }.fit(), Where.Folders to held.map { Row(it.key, it.value) }.fit(),
            Where.New to if (valid(name) && !known) listOf(Row(name)) else emptyList(),
        ).filter { it.second.isNotEmpty() }
    }

    /** No branch has what is [typed] in its name, and Git takes it for no new one. */
    fun refuses(typed: String) = typed.isNotBlank() && !valid(typed.trim()) && rows(typed).isEmpty()

    companion object {
        private const val MOST = 300
        private val NEVER = listOf("..", "//", "@{")

        /** The folder another branch is checked out in, by its name. A piece of work in several repositories has a worktree of each, under the name that
         * each has in the project ([home]): that alone says nothing of which work it is, so the folder before it is named too, as in "fix-login/server". */
        fun place(folder: String, home: String?): String {
            val parts = folder.split('/').filter { it.isNotEmpty() }
            val own = home.orEmpty().split('/').filter { it.isNotEmpty() }
            val alike = parts.asReversed().zip(own.asReversed()).takeWhile { (part, its) -> part == its }.size
            return if (parts.isEmpty()) folder else parts.takeLast(alike + 1).joinToString("/")
        }

        /** A name that Git takes for a branch. */
        fun valid(name: String) = name.isNotEmpty() && name.first() !in "-/." && name.last() !in "/." && !name.endsWith(".lock") && name != "@" &&
            NEVER.none { it in name } && name.none { it.isISOControl() || it.isWhitespace() || it in "~^:?*[\\" }
    }
}

/** Switch Branch: the branches the project's folder can go to, under a search. A name that no branch has makes a new one from here. A press switches
 * and goes back to Changes, which says how it went. Of several repositories it is about the one with the id [repository], whichever is chosen by then. */
internal class BranchesPage(val from: ChangesPage, private val repository: String? = null) : TaskPanel() {
    val host get() = from.host
    override val subject get() = listOf("branches", from.session, repository)
    val book: ChangesBook get() = repository?.let(host.ships::book) ?: from.book

    /** What is looked for. The name of a branch that could not be made stands in it again. */
    val field = TextFieldState(book.newBranch)

    /** What is changed and not committed stays behind in Git's stash, instead of going along. */
    var keeps by mutableStateOf(false)
    var branches by mutableStateOf<Branches?>(null)
        private set
    var failure by mutableStateOf<Say?>(null)
        private set

    fun read() {
        failure = if (book.item == null) Say.of(R.string.changes_no_workspace) else null
        if (failure == null) run({ failure = host.ships.words(it) }) { branches = book.branches() }
    }

    fun switch(fleet: Fleet, name: String, new: Boolean) {
        val branches = branches ?: return
        if (!able || !fleet.close(this)) return
        book.switch(branches, name, new, keep = keeps && branches.changed > 0)
    }

    /** An agent that works in the folder would have its files changed under it. */
    val able get() = book.let { it.ready && it.step == null && !it.agentWorks }
}

@Composable
internal fun BranchesScreen(fleet: Fleet, page: BranchesPage) {
    val host = page.host
    val book = page.book
    val branches = page.branches
    val connect = connecting(fleet)
    // One that could not be read is read by itself, once the computer is reached anew and has told its workspaces again.
    LaunchedEffect(page, host.connectionId, host.interactive, book.item != null) { if (host.interactive && page.branches == null) page.read() }
    LaunchedEffect(page) { snapshotFlow { page.field.text.isEmpty() }.collect { if (it) book.newBranch = "" } }
    Column(Modifier.fillMaxSize().testTag("branches")) {
        PageHead(t(R.string.changes_switch), subtitle = book.name, back = { fleet.back() })
        if (branches == null) {
            val place = PlaceState.of(host.interactive, host.connecting, able = true, read = false, failed = page.failure != null, empty = false)
            PlaceState(place, visibleText(host.profile.name), Modifier.weight(1f), "branches-place", { connect(host) }, page::read,
                failed = page.failure?.let { said(it) }.orEmpty(), empty = PlaceWords(""))
            return@Column
        }
        SearchField(page.field, t(R.string.changes_switch_search), "branch-search", most = NAME)
        val choice = remember(branches) { BranchChoice(branches) }
        val typed = page.field.text.toString()
        val away = lasting(!host.interactive, host)
        val tint = if (page.able) ink.text else ink.muted
        val current = visibleText(Conflict.plain(branches.current)).ifEmpty { branchName(book) }
        val home = host.ships.row(book.id)?.repositories?.firstOrNull { it.id == book.id }?.folder
        LazyColumn(Modifier.weight(1f).then(if (away) Modifier else Modifier.toEnd()).fillMaxWidth().testTag("branches-list"),
            contentPadding = PaddingValues(bottom = if (away) FOOT_FADE else LocalEnd.current + 8.dp)) {
            item("current") {
                val here = t(R.string.changes_branch_current)
                SignRow(G.GitBranch, Modifier.tagged("branch-current"), end = { Glyph(G.Check, Modifier.semantics { contentDescription = here }, Brand.word, 20.dp) }) {
                    NameAndAbout(current, null)
                }
            }
            if (book.agentWorks) item("works") { Note(t(R.string.changes_switch_waits), "branch-waits") }
            else if (branches.changed > 0) item("changed") { Along(page, branches.changed) }
            if (choice.refuses(typed)) item("refused") { Note(t(R.string.changes_switch_refused), "branch-refused") }
            for ((where, rows) in choice.rows(typed)) {
                item("$where", "title") { PartTitle(t(where.title)) }
                items(rows, { "$where/${it.name}" }, { "branch" }) { row ->
                    val name = visibleText(row.name)
                    when (where) {
                        // Another workspace's: that one is opened instead.
                        BranchChoice.Where.Folders -> SignRow(G.GitBranch, Modifier.tagged("branch-held-" + row.name)) {
                            NameAndAbout(name, t(R.string.changes_branch_held, visibleText(BranchChoice.place(row.folder, home))), tint = ink.muted)
                        }
                        BranchChoice.Where.New -> SignRow(G.Plus, Modifier.tagged("branch-new"), press = { page.switch(fleet, row.name, new = true) }, enabled = page.able) {
                            NameAndAbout(t(R.string.changes_branch_new, name), t(R.string.changes_from, current), tint = tint)
                        }
                        else -> SignRow(G.GitBranch, Modifier.tagged("branch-" + row.name), press = { page.switch(fleet, row.name, new = false) }, enabled = page.able) {
                            NameAndAbout(name, null, tint = tint)
                        }
                    }
                }
            }
        }
        if (away) PageFoot { ConnectionLine(fleet, host) }
    }
}

/** What there is to say of all the branches, where their own words begin. */
@Composable
private fun Note(words: String, tag: String) = NameText(words, Modifier.inPage().tagged(tag).padding(start = ChangesRow.words, end = Measure.margin).padding(vertical = 9.dp),
    ink.muted, Type.second)

/** What becomes of the files that are changed and not committed: they go along to the branch that is chosen, or wait in Git's stash for this one. */
@Composable
private fun Along(page: BranchesPage, changed: Int) =
    Row(Modifier.inPage().toggleable(page.keeps, role = Role.Switch) { page.keeps = it }.tagged("branch-keep").lined().heightIn(min = Measure.target)
        .padding(start = ChangesRow.words, end = Measure.margin).padding(vertical = 9.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            NameText(t(R.string.changes_keep_aside), style = ChangesRow.name)
            NameText(pluralStringResource(if (page.keeps) R.plurals.changes_files_wait else R.plurals.changes_files_along, changed, changed), color = ink.muted, style = Type.second)
        }
        OnOff(page.keeps)
    }

/** As long as a branch's name is at most. */
private const val NAME = 256
