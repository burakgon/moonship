package com.bgnresearch.moonship

import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Directory
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.RemoteFile
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.ONE_LINE
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.SheetCard
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import com.bgnresearch.moonship.kit.WrittenAtOnce
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.keepsFocus
import com.bgnresearch.moonship.kit.tagged
import java.text.Collator
import kotlinx.coroutines.CancellationException

/* A computer's folders, in Moonship's own list and without a Terminal: to open one as a project, to work in one, or to say where a folder that is made goes. */

/** Where one is among them: a folder is read as one goes into it, and one that was read before stands at once as one comes back. */
@Stable
internal class StartFolders(val use: StartUse) {
    /** The folders gone through, the one in sight at the end; null: the one that is likely, which its computer has to be asked for. */
    private var way by mutableStateOf(emptyList<Directory>())
    val here: Directory? get() = way.lastOrNull()
    /** The way leads back to one that was seen before. */
    val deep get() = way.size > 1
    var failure by mutableStateOf<Failure?>(null)
        private set
    /** Counts how often it was asked for anew. */
    var again by mutableIntStateOf(0)
        private set
    private var wanted by mutableStateOf<String?>(null)
    /** The person's own folder there, for a computer that does not tell it by itself. */
    var home by mutableStateOf<String?>(null)
        private set

    /** What is to be read now: the folder [first] where none was yet. */
    fun next(first: String): String? = wanted ?: first.takeIf { here == null }
    fun to(folder: String) {
        failure = null
        wanted = folder
    }
    fun retry() {
        failure = null
        again++
    }
    fun back() {
        failure = null
        wanted = null
        way = way.dropLast(1)
    }

    suspend fun read(folder: String, list: suspend (String) -> Directory) {
        try {
            // That folder is where the files of an account begin.
            val read = list(if (folder.startsWith('~')) "." + folder.drop(1) else folder)
            if (folder == HOME) home = read.path
            way = way.filter { it.path != read.path } + read
            wanted = null
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            failure = (error as? LinkException)?.failure ?: Failure.CannotRead
        }
    }

    companion object {
        /** The folders in one as they are offered: none that is hidden, in the order of the person's own letters. A link may lead to one. */
        fun of(read: Directory, find: String, order: Comparator<in String>): List<RemoteFile> {
            val search = ClientSearch(find)
            return read.files.filter { (it.directory || it.link) && !it.name.startsWith('.') && (find.isBlank() || search.score(it.name) != null) }.sortedWith { one, other -> order.compare(one.name, other.name) }
        }

        const val HOME = "~"

        /** A path as it was typed, whole; null where it is none. "~" stays where nobody knows what it is short for: the computer does. */
        fun typed(text: String, home: String?): String? {
            val path = text.trim()
            if (!path.startsWith('/') && path != HOME && !path.startsWith("$HOME/")) return null
            return (if (home != null && path.startsWith(HOME)) home + path.drop(1) else path).trimEnd('/').ifEmpty { "/" }
        }
    }
}

/** The folders of one computer, and at the foot the one that is chosen by it: the one in sight, or the one whose path is typed. */
@Composable
internal fun FoldersSheet(fleet: Fleet, sheet: StartSheet, stop: StartSheet.Stop, place: StartSheet.Place.Folders, view: StartView, hands: StartHands, leave: () -> Unit) {
    val page = sheet.page
    val folders = stop.folders ?: return
    val site = view.world.site(place.computer)
    val host = fleet.lookup(place.computer)
    val first = when (place.use) {
        StartUse.Loose -> null
        StartUse.Parent -> view.put?.first ?: site?.places?.usual
        // The usual folder of a computer nobody made a project on is not there yet.
        else -> site?.places?.usual?.takeIf { site.places.usualThere }
    } ?: site?.places?.home ?: StartFolders.HOME
    FolderSheet(folders, stop.field, site, host, first, connecting(fleet), leave, back = if (sheet.deep) sheet::back else null) { path, git ->
        val home = site?.places?.home ?: folders.home
        when (place.use) {
            // The whole home folder is no project: work there has none.
            StartUse.Open -> if (path == home) page.loose(null, place.computer) else page.folder(place.computer, path, git)
            StartUse.Loose -> page.loose(path, place.computer)
            StartUse.Parent -> page.put(path)
            StartUse.There -> page.there(place.computer, path, git)
            StartUse.Moved -> view.now.source?.let { source -> host?.let { hands.moved(it, source, path) } }
        }
    }
}

/** A computer's folders to choose one of them. [choose] gets its path, and whether a repository was seen in it. */
@Composable
internal fun FolderSheet(folders: StartFolders, field: TextFieldState, site: StartThere?, host: Computer?, first: String, connect: (Computer) -> Unit, leave: () -> Unit, back: (() -> Unit)?,
    choose: (path: String, git: Boolean) -> Unit) {
    val home = site?.places?.home ?: folders.home
    val able = host?.interactive == true
    val reads = host?.canUseFiles == true
    val next = folders.next(first)
    LaunchedEffect(host, host?.connectionId, able, reads, next, folders.again) { if (able && reads && next != null && folders.failure == null) folders.read(next) { host.files().list(it) } }
    // What was looked for in one folder is not looked for in the next.
    LaunchedEffect(folders.here?.path) { if (folders.here != null && StartFolders.typed(field.text.toString(), home) == null) field.clearText() }
    val typed = StartFolders.typed(field.text.toString(), home)
    val here = folders.here?.path
    WholeSheet(when {
        here == null -> t(R.string.start_choose_folder)
        here == home -> t(R.string.folder_home)
        else -> visibleText(here.leaf.ifEmpty { "/" })
    }, leave, "start", about = visibleText(site?.name.orEmpty()), back = if (folders.deep) folders::back else back) { go ->
        val focus = remember { FocusRequester() }
        val goes = {
            // A path that is typed is gone to; and of what is looked for the first is opened.
            if (typed != null) {
                if (reads) folders.to(typed)
                field.clearText()
            } else folders.here?.let { read -> StartFolders.of(read, field.text.toString(), Collator.getInstance()).firstOrNull()?.let { folders.to(it.path) } }
        }
        SearchField(field, t(if (reads) R.string.start_find_folder else R.string.start_type_path), "start-folder-filter", most = 4096, focus = focus, done = if (field.text.isBlank() || !reads) null else ({ goes() }))
        if (!reads && able) WrittenAtOnce(focus)
        Folders(folders, field, site, home, host, able, reads, connect)
        // The foot has no room of its own while a name is looked for: the row is there to be pressed.
        val chosen = typed ?: here?.takeIf { folders.failure == null }
        PageFoot(tag = "start-folder", holds = true, ground = ink.sheet, line = chosen?.let { visibleText(abbreviate(it)) }) {
            MainAction(t(R.string.start_choose_folder), tag = "start-folder-choose", enabled = able && chosen != null && fits(folders.use, chosen, home)) {
                if (chosen != null) {
                    choose(chosen, typed == null && folders.here?.files?.any { it.name == ".git" } == true)
                    go()
                }
            }
        }
    }
}

/** Whether a folder is one for that: everything of the computer is no project, and neither is everything of the person's a repository. */
internal fun fits(use: StartUse, folder: String, home: String?) = when (use) {
    StartUse.Parent -> true
    StartUse.Open, StartUse.Loose -> folder != "/"
    StartUse.There, StartUse.Moved -> folder != "/" && folder != home
}

@Composable
private fun ColumnScope.Folders(folders: StartFolders, field: TextFieldState, site: StartThere?, home: String?, host: Computer?, able: Boolean, reads: Boolean, connect: (Computer) -> Unit) {
    val name = visibleText(site?.name ?: host?.profile?.name.orEmpty())
    val here = folders.here
    val failure = folders.failure
    val find = field.text.toString()
    val rows = remember(here, find) { here?.let { StartFolders.of(it, if (StartFolders.typed(find, home) == null) find else "", Collator.getInstance()) } }
    if (!able || !reads || failure != null || rows == null) {
        val place = when {
            !able -> if (host?.connecting == true) PlaceState.Dialing else PlaceState.Offline
            !reads -> PlaceState.Empty
            failure != null -> PlaceState.Failed
            else -> PlaceState.Reading
        }
        return PlaceState(place, name, Modifier.weight(1f), "start-folder-place", host?.let { { connect(it) } }, folders::retry,
            failed = t(when (failure) { Failure.Overflow -> R.string.start_folder_many; Failure.NotFound -> R.string.start_folder_gone; null -> R.string.project_access; else -> failure.message() }),
            empty = PlaceWords(t(R.string.start_no_files, name), icon = G.Folder))
    }
    val projects = site?.listing?.workspaces.orEmpty().filter { it.folder == it.root }.associateBy { it.folder }
    val known = site?.places?.folders.orEmpty().filter { it.git }.mapTo(HashSet()) { it.folder }
    LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("start-folder-rows"), contentPadding = PaddingValues(bottom = Measure.margin)) {
        item("over") { Over(folders, here!!.path, home) }
        if (rows.isEmpty()) item("none") { NameText(if (find.isBlank()) t(R.string.start_no_folders) else t(R.string.home_no_results, visibleText(find.trim())),
            Modifier.inPage().padding(horizontal = Measure.margin, vertical = 10.dp).tagged("start-folder-none"), ink.muted, Type.second) }
        items(rows, { it.path }) { one ->
            val project = projects[one.path]
            Row(Modifier.inPage().fillMaxWidth().clickable(role = Role.Button) { folders.to(one.path) }.tagged("start-folder-" + one.name).heightIn(min = Measure.target)
                .padding(horizontal = Measure.margin, vertical = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Box(Modifier.size(28.dp), contentAlignment = Alignment.Center) {
                    if (project != null) StartSign(StartTile.Project(project), host, 28.dp) else Glyph(G.Folder, tint = ink.muted, size = 18.dp.grown())
                }
                Text(visibleText(one.name), Modifier.weight(1f), color = ink.text, style = Type.row, maxLines = if (largeText) 3 else 1, overflow = TextOverflow.MiddleEllipsis)
                val kind = if (project != null) R.string.start_folder_project else if (one.path in known) R.string.start_folder_git else null
                if (kind != null) Text(t(kind), color = ink.muted, style = Type.second, maxLines = 1)
                Glyph(G.ChevronRight, tint = ink.quiet, size = 16.dp.grown())
            }
        }
    }
}

/** The path of the folder in sight, with every one above it in a menu, and the home folder. */
@Composable
private fun Over(folders: StartFolders, path: String, home: String?) {
    var open by remember { mutableStateOf(false) }
    val above = generateSequence(path.takeIf { it != "/" }?.over) { one -> one.takeIf { it != "/" }?.over }.toList()
    if (above.isEmpty()) return
    val up = t(R.string.start_folders_above)
    Box(Modifier.inPage()) {
        Row(Modifier.fillMaxWidth().clickable(onClickLabel = up, role = Role.DropdownList) { open = true }.tagged("start-folder-up").heightIn(min = Measure.target).padding(horizontal = Measure.margin, vertical = 6.dp),
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Box(Modifier.size(28.dp), contentAlignment = Alignment.Center) { Glyph(G.FolderOpen, tint = ink.muted, size = 18.dp.grown()) }
            Text(visibleText(abbreviate(path)), Modifier.weight(1f, false), color = ink.muted, style = Type.row, maxLines = if (largeText) 3 else 1, overflow = TextOverflow.StartEllipsis)
            Glyph(G.ChevronDown, tint = ink.muted, size = 14.dp.grown())
        }
        MenuPopup(open, { open = false }) {
            group { for (one in above) item(visibleText(if (one == home) t(R.string.folder_home) else one.leaf.ifEmpty { "/" }), G.Folder, "start-folder-to-" + one.leaf, note = visibleText(abbreviate(one)).takeIf { one != home && one != "/" }) { folders.to(one) } }
            if (home != null && home !in above && home != path) group { item(t(R.string.folder_home), G.House, "start-folder-to-home") { folders.to(home) } }
        }
    }
}

// Where the folder goes that is made.

/** The whole path to be written, and the folders that are likely: the usual one of the computer, and where the last ones went. */
@Composable
internal fun PathSheet(sheet: StartSheet, view: StartView, leave: () -> Unit) {
    val page = sheet.page
    val put = view.put
    val field = remember(sheet) { TextFieldState(put?.let { (over, leaf) -> abbreviate(if (leaf.isNullOrEmpty()) over.trimEnd('/') + "/" else inFolder(over, leaf)) }.orEmpty()) }
    var wrong by remember { mutableStateOf(false) }
    val on = view.there?.id
    WholeSheet(t(R.string.folder), leave, "start", about = visibleText(view.there?.name.orEmpty()), back = if (sheet.deep) sheet::back else null) { go ->
        val focus = remember { FocusRequester() }
        val done = {
            wrong = !page.path(field.text.toString())
            if (!wrong) go()
        }
        WrittenAtOnce(focus)
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            PathField(field, focus, done)
            if (wrong) NameText(t(R.string.start_path_wrong), Modifier.inPage().padding(horizontal = Measure.margin, vertical = 6.dp).tagged("start-path-wrong"), ink.danger, Type.second)
            SheetCard(R.string.start_put) {
                for (one in view.places()) row(one) {
                    StartWayRow(G.Folder, visibleText(abbreviate(one)), null, "start-path-in-" + one.leaf, chosen = one == put?.first) {
                        page.put(one)
                        go()
                    }
                }
                row("other") { StartWayRow(G.FolderOpen, t(R.string.start_another), null, "start-path-other") { if (on != null) sheet.go(StartSheet.Place.Folders(on, StartUse.Parent)) } }
            }
            // One that the computer has already is no copy to be made.
            if (view.aim is StartAim.Repository) SheetCard {
                row("there") { StartWayRow(G.FolderPlus, t(R.string.start_already_there), null, "start-path-there") { if (on != null) sheet.go(StartSheet.Place.Folders(on, StartUse.There)) } }
            }
        }
        PageFoot(holds = true, ground = ink.sheet) { MainAction(t(R.string.done), tag = "start-path-done", enabled = field.text.isNotBlank(), onClick = done) }
    }
}

/** A path on a computer: whole, over as many lines as it needs. Return is that it is done, for no path has a line in it. */
@Composable
private fun PathField(field: TextFieldState, focus: FocusRequester, done: () -> Unit) {
    val name = t(R.string.start_path)
    BasicTextField(field, Modifier.inPage().padding(horizontal = Measure.margin).keepsFocus(field, asks = false, focus).semantics { contentDescription = name }.tagged("start-path"),
        inputTransformation = ONE_LINE, textStyle = Type.code.copy(color = ink.text, fontSize = Type.body.fontSize, lineHeight = Type.body.lineHeight), cursorBrush = SolidColor(Brand.blue),
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done), onKeyboardAction = { done() },
        lineLimits = TextFieldLineLimits.MultiLine(maxHeightInLines = 4), decorator = { written ->
            Box(Modifier.fillMaxWidth().background(Plane.field, RoundedCornerShape(Measure.corner)).heightIn(min = Measure.target).padding(horizontal = Measure.inset, vertical = 12.dp), contentAlignment = Alignment.CenterStart) {
                if (field.text.isEmpty()) Text(HINT, color = ink.muted, style = Type.body)
                written()
            }
        })
}

/** What a path looks like, in every language. */
private const val HINT = "~/Developer"
