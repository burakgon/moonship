package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.SheetCard
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import com.bgnresearch.moonship.kit.WrittenAtOnce
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.tagged

/* What a name on the page of new work opens: the one list of all that work can begin in, by what is typed, and what stands behind it: a repository to clone, a folder of a computer,
 * and where one that is made goes. Nothing is made here: a row is only chosen, and the page has it then. */

/** For what a folder is looked for. */
internal enum class StartUse {
    /** A project begins in it. */
    Open,
    /** Work without a project goes on in it. */
    Loose,
    /** What is made goes into it. */
    Parent,
    /** The repository of the page is there already, in a folder that nobody knew. */
    There,
    /** The project whose folder is gone moved there. */
    Moved
}

/** The sheet over the page, with every place that was gone to in it. */
internal class StartSheet(val page: StartFront, first: Place, find: String = "") : Panel, Overlay {
    sealed interface Place {
        data class List(val within: StartIn) : Place
        data class Folders(val computer: String, val use: StartUse) : Place
        /** Where the folder that is made goes. */
        data object Path : Place
    }

    /** One of its places, with what is typed there: that stands again as one comes back to it. */
    class Stop(val place: Place, find: String) {
        val field = TextFieldState(find)
        val folders = (place as? Place.Folders)?.let { StartFolders(it.use) }
    }

    val draft = page.draft
    private val way = mutableStateListOf(Stop(first, find))
    val here get() = way.last()
    val deep get() = way.size > 1
    override val subject: Any get() = listOf("start-sheet", draft.id)

    fun go(place: Place, find: String = "") { way.add(Stop(place, find)) }
    fun back() { if (deep) way.removeAt(way.lastIndex) }
}

@Composable
internal fun StartSheetScreen(fleet: Fleet, sheet: StartSheet) {
    val page = sheet.page
    // The page went on to something else, or what was written for it went: nothing here is about that.
    LaunchedEffect(page.draft === sheet.draft, page.sent) { if (page.draft !== sheet.draft || page.sent != null) fleet.close(sheet) }
    val view = page.shown()
    val back = waysBack(fleet)
    val hands = remember(fleet, page) { StartHands(fleet, page, back) }
    val leave = {
        if (fleet.panel === sheet) fleet.back()
        page.land()
    }
    val stop = sheet.here
    val host = view.there?.let { fleet.lookup(it.id) }
    when (val place = stop.place) {
        is StartSheet.Place.List -> WholeSheet(t(when (place.within) { StartIn.All -> R.string.start_project; StartIn.Clone -> R.string.start_clone_title; StartIn.Which -> R.string.start_which }), leave, "start",
            back = if (sheet.deep) sheet::back else null) { go ->
            val list = StartList(view, stop.field.text.toString(), place.within, turns = page.stays)
            StartRowsOf(fleet, list, place.within, stop.field, open = {
                // Why there is nothing of the other computers.
                if (page.stays && view.world.many) Note(startTells().hereOnly(list.there), "start-find-here")
                if (keyboardUp()) StartPills(list, it) else StartFeet(list, view, it)
            }, stays = page.stays, pick = { one ->
                val thing = one.thing
                if (thing == null) sheet.go(StartSheet.Place.Folders(one.key.removePrefix("on:"), StartUse.Open)) else {
                    page.pick(thing)
                    go()
                }
            }) { way ->
                when (way) {
                    StartWay.New -> { page.kind(StartKind.New); go() }
                    StartWay.Named -> { page.named(stop.field.text.toString()); go() }
                    StartWay.SignIn -> { go(); host?.let(hands::signIn) }
                    StartWay.All -> if (sheet.deep) sheet.back() else sheet.go(StartSheet.Place.List(StartIn.All))
                    // With one computer nobody asks which.
                    StartWay.Open -> if (view.world.many && !page.stays) sheet.go(StartSheet.Place.List(StartIn.Which)) else view.there?.let { sheet.go(StartSheet.Place.Folders(it.id, StartUse.Open)) }
                    StartWay.Clone -> sheet.go(StartSheet.Place.List(StartIn.Clone), stop.field.text.toString())
                }
            }
        }
        is StartSheet.Place.Folders -> FoldersSheet(fleet, sheet, stop, place, view, hands, leave)
        StartSheet.Place.Path -> PathSheet(sheet, view, leave)
    }
}

/** The list: the field with the keyboard at once, what fits what is typed in it, and what to do where that is not among it. Return takes the first that was found; it makes
 * nothing. */
@Composable
internal fun ColumnScope.StartRowsOf(fleet: Fleet, list: StartList, within: StartIn, field: TextFieldState, open: @Composable ((StartWay) -> Unit) -> Unit, stays: Boolean = false,
    pick: (StartItem) -> Unit, way: (StartWay) -> Unit) {
    val tells = startTells()
    val focus = remember { FocusRequester() }
    val find = list.text
    val stands = remember(field) { StartStands() }
    val rows = remember(list) { stands.rows(list) }
    // Of a few computers nobody types the name.
    val few = within == StartIn.Which && rows.size <= FEW && find.isEmpty()
    if (!few) WrittenAtOnce(focus)
    if (!few) SearchField(field, if (stays) (if (list.many) tells.findThere(list.there) else t(R.string.turn_find)) else t(if (within == StartIn.Clone) R.string.start_find_repository else if (within == StartIn.Which) R.string.start_which else R.string.start_find),
        "start-find", most = 512, focus = focus, done = if (find.isEmpty()) null else ({ rows.firstOrNull { it.enabled }?.let(pick) }))
    val host = list.hub?.let(fleet::lookup)
    // Only where a repository is asked for: what is typed elsewhere is nobody's but this phone's and the person's computers'.
    if (within == StartIn.Clone && host != null && list.address == null) LaunchedEffect(host, host.connectionId, host.interactive, find) {
        if (host.interactive) fleet.finds.find(host.id, find, ProjectDirectory(host::request))
    }
    val asks = within == StartIn.Clone && host != null && fleet.finds.finds(host.id, find)
    LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("start-rows"), contentPadding = PaddingValues(bottom = Measure.gap)) {
        itemsIndexed(rows, { _, one -> one.key }) { at, one ->
            val before = rows.getOrNull(at - 1)
            val heading = if (before != null && before.group == one.group) null else when (one.group) {
                StartGroup.Folders -> t(R.string.start_group_found)
                StartGroup.Hub -> tells.hub(list.there)
                StartGroup.Address -> t(R.string.start_group_address)
                StartGroup.There -> if (list.many) tells.onIt(list.there) else t(R.string.turn_group)
                StartGroup.Which -> null
                // The project of a computer that told of it late stands under what was found meanwhile.
                null -> if (before == null) null else t(R.string.turn_group)
            }
            Column {
                if (heading != null) SectionTitle(heading)
                StartRowOf(one, one.thing?.let { thing -> (thing as? StartThing.Project)?.let { fleet.lookup(it.computer) } }, tells) { pick(one) }
            }
        }
        val notes = buildList {
            if (list.nothing && !asks) add("nothing" to R.string.start_nothing)
            if (asks) add("asks" to R.string.start_asks_hub)
            if (within == StartIn.Clone && list.signedOut && find.isEmpty()) add("account" to R.string.start_no_account)
        }
        for ((key, words) in notes) item(key) { Note(if (key == "nothing") t(words, visibleText(find)) else t(words), "start-find-$key") }
        // What a computer that is away has is in the list as it last told it, or not at all.
        if (list.silent.isNotEmpty() && within == StartIn.All) item("silent") { Note(tells.silent(list.silent), "start-find-silent") }
    }
    open(way)
}

/** So many rows are chosen from without a search. */
private const val FEW = 7

@Composable
private fun Note(words: String, tag: String) = NameText(words, Modifier.inPage().padding(horizontal = Measure.margin, vertical = 10.dp).tagged(tag), ink.muted, Type.second)

/** One of the list: its sign, its name, and at the end which computer it is on and what else is to be known before it is chosen. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun StartRowOf(one: StartItem, host: Computer?, tells: StartTells, press: () -> Unit) {
    val side = one.side?.let(tells::say)
    val name = visibleText(one.name)
    val owned: AnnotatedString = buildAnnotatedString {
        withStyle(SpanStyle(color = ink.muted, fontWeight = FontWeight.Normal)) { append(visibleText(one.owner)) }
        append(name)
    }
    Row(Modifier.inPage().fillMaxWidth().clickable(one.enabled, role = Role.Button, onClick = press).semantics { selected = one.chosen }.tagged("start-find-" + one.name)
        .heightIn(min = Measure.target).alpha(if (one.enabled) 1f else .5f).padding(horizontal = Measure.margin, vertical = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        when {
            one.tile != null -> StartSign(one.tile, host, 28.dp)
            else -> Box(Modifier.size(28.dp), contentAlignment = Alignment.Center) {
                Glyph(when (one.group) { StartGroup.Which -> G.Monitor; StartGroup.Folders -> G.Folder; else -> G.Download }, tint = ink.muted, size = 18.dp.grown())
            }
        }
        // Where both have no room beside each other the rest goes under the name.
        FlowRow(Modifier.weight(1f), Arrangement.SpaceBetween, itemVerticalAlignment = Alignment.CenterVertically) {
            Text(owned, Modifier.padding(end = 12.dp), color = ink.text, style = Type.row.copy(fontWeight = FontWeight.Medium), maxLines = if (largeText) 3 else 1, overflow = TextOverflow.MiddleEllipsis)
            if (one.computer != null || side != null) Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                if (one.computer != null) Glyph(G.Monitor, tint = ink.muted, size = 13.dp.grown())
                Text(listOfNotNull(one.computer?.let(::visibleText), side).joinToString(" · "), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            }
        }
        if (one.chosen) Glyph(G.Check, tint = Brand.word, size = 18.dp.grown())
    }
}

private val StartWay.tag get() = "start-find-" + when (this) {
    StartWay.New -> "new"
    StartWay.Named -> "named"
    StartWay.SignIn -> "sign-in"
    StartWay.All -> "all"
    StartWay.Open -> "open-folder"
    StartWay.Clone -> "clone"
}

private val StartWay.sign get() = when (this) {
    StartWay.New, StartWay.Named -> G.Plus
    StartWay.SignIn -> G.LogIn
    StartWay.All -> G.List
    StartWay.Open -> G.FolderOpen
    StartWay.Clone -> G.Download
}

@Composable
private fun StartWay.words(list: StartList) = when (this) {
    StartWay.New -> t(R.string.start_new_project)
    StartWay.Named -> t(R.string.start_new_named, visibleText(list.text))
    StartWay.SignIn -> t(R.string.start_sign_in)
    StartWay.All -> t(R.string.start_all)
    StartWay.Open -> t(R.string.home_open_folder)
    StartWay.Clone -> t(R.string.start_clone_asked)
}

/** What to do besides, over the keyboard: short, for the list has the room. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun StartPills(list: StartList, way: (StartWay) -> Unit) = FlowRow(Modifier.fillMaxWidth().padding(horizontal = Measure.margin, vertical = Measure.gap), Arrangement.spacedBy(Measure.gap), Arrangement.spacedBy(Measure.gap)) {
    for (one in list.ways) Row(Modifier.heightIn(min = 40.dp).clip(CircleShape).background(Plane.field).clickable(role = Role.Button) { way(one) }.tagged(one.tag).padding(horizontal = 14.dp, vertical = 8.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        Glyph(one.sign, tint = ink.muted, size = 16.dp.grown())
        Text(one.words(list), color = ink.text, style = Type.second.copy(fontWeight = FontWeight.Medium))
    }
}

/** The same as rows of their own, with the keyboard away. */
@Composable
internal fun StartFeet(list: StartList, view: StartView, way: (StartWay) -> Unit) = Box(Modifier.padding(bottom = Measure.gap)) {
    SheetCard { for (one in list.ways) row(one.tag) { StartWayRow(one.sign, one.words(list), null, one.tag) { way(one) } } }
}

/** A way to begin, or a place to begin in, as a row: what it is, and what it is for. */
@Composable
internal fun StartWayRow(sign: G, words: String, about: String?, tag: String, chosen: Boolean = false, press: () -> Unit) =
    Row(Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = press).semantics { if (chosen) selected = true }.tagged(tag).heightIn(min = Measure.target).padding(horizontal = Measure.margin, vertical = 8.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Box(Modifier.size(28.dp).background(Color.Transparent), contentAlignment = Alignment.Center) { Glyph(sign, tint = ink.muted, size = 18.dp.grown()) }
        Column(Modifier.weight(1f)) {
            Text(words, color = ink.text, style = Type.row.copy(fontWeight = FontWeight.Medium), maxLines = if (largeText) 4 else 2, overflow = TextOverflow.MiddleEllipsis)
            if (about != null) Text(about, color = ink.muted, style = Type.second)
        }
        if (chosen) Glyph(G.Check, tint = Brand.word, size = 18.dp.grown())
    }
