package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameAlert
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.ProjectHue
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.grown

/* The groups a person puts projects in: their headings in the list, and what the menus there offer to arrange it. */

/** A group's heading over its projects, on a plane of its own: the arrow that folds them, its colour and its name. Folded it says how many agents are there and shows
 * the sign of what asks most, as a project's does. */
@Composable
internal fun GroupLine(page: ListPage, host: Computer, row: GroupRow, first: Boolean, gone: Boolean) {
    val group = row.group
    val sum = row.sum
    val name = visibleText(group.name)
    val fold = { host.fold(group.id, sum == null) }
    val sign = sum?.takeIf { it.signal != Signal.None }
    val wants = sign?.wants?.takeIf { host.interactive }
    val state = listOfNotNull(t(if (sum != null) R.string.home_folded else R.string.home_unfolded),
        sum?.agents?.takeIf { it > 0 }?.let { pluralStringResource(R.plurals.list_agents, it, it) }, sign?.let { t(it.signal.label) }).joinToString(", ")
    // What is held over the list would go into it.
    val enters = page.carry?.enters == host.id + "/" + row.key
    val plane = if (enters) Brand.blue.copy(alpha = .22f).compositeOver(Plane.raised) else Plane.raised
    Box(Modifier.padding(top = space(row, first))) {
        RowFrame(page, host.id + "/" + row.key, "group-" + group.name, t(R.string.group_called, name), lit = lit(page, host, row), faded = faded(row, gone), title = true,
            state = state, plane = plane.copy(alpha = if (page.beside && !enters) .6f else 1f), gap = 2.dp, press = fold, menu = groupRows(page, host, row, fold), steps = stepRows(page, host, row),
            end = if (sign == null || wants == null) null else ({ Box(Modifier.padding(end = 6.dp)) { SignTo(page, host, sign, wants, "sign-" + group.name) } }),
            mark = { Glyph(if (sum != null) G.ChevronRight else G.ChevronDown, tint = ink.quiet, size = 18.dp.grown()) }) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(ListSize.gap)) {
                GroupDot(group.color)
                Text(name, Modifier.weight(1f).padding(vertical = 4.dp), color = ink.text, style = ListType.name.copy(fontWeight = FontWeight.SemiBold),
                    maxLines = if (largeText) 2 else 1, overflow = TextOverflow.Ellipsis)
                if (sum != null && sum.agents > 0) Text(sum.agents.toString(), color = ink.muted, style = ListType.line.copy(fontFeatureSettings = "tnum"), maxLines = 1)
                if (sign != null && wants == null) StatusGlyph(Status.of(sign.signal), size = 20.dp.grown())
            }
        }
    }
}

/** A group's colour, as the dot before its name: one of those a project has, or grey. */
@Composable
internal fun GroupDot(colour: Int?) = Box(Modifier.size(11.dp).background(colour?.let(ProjectHue::dot) ?: ink.quiet, CircleShape))

/** The names of the colours, in the order of [WorkspaceInfo.COLORS]. */
private val COLOURS = listOf(R.string.group_blue, R.string.group_orange, R.string.group_purple, R.string.group_teal, R.string.group_red, R.string.group_green,
    R.string.group_pink, R.string.group_yellow)

/** What the heading of a group offers: folding it, where it stands, its name and its colour, and taking it apart. While its computer is away it only folds. */
private fun groupRows(page: ListPage, host: Computer, row: GroupRow, fold: () -> Unit): MenuRows.() -> Unit = {
    val arranger = Arranger(page.fleet, host)
    val group = row.group
    group { item(t(if (row.sum != null) R.string.group_show else R.string.group_fold), if (row.sum != null) G.ChevronDown else G.ChevronRight, "group-fold", onClick = fold) }
    if (host.interactive) {
        group {
            item(t(R.string.group_rename_ask), G.Pencil, "group-rename") { ListFoot.naming = NamingGroup(page.fleet.spot, host, group.id) }
            val colours = COLOURS.withIndex().map { (at, name) -> at to t(name) }
            val none = t(R.string.group_plain)
            more(t(R.string.group_colour), G.Palette, "group-colour", flat = {
                for ((colour, name) in colours + (null to none)) if (colour != group.color) item(t(R.string.group_colour_to, name)) { arranger.colour(group.id, colour) }
            }) {
                group {
                    for ((colour, name) in colours) item(name, tag = "colour-" + WorkspaceInfo.COLORS[colour], chosen = group.color == colour, mark = { GroupDot(colour) }) {
                        arranger.colour(group.id, colour)
                    }
                }
                group { item(none, tag = "colour-none", chosen = group.color == null, mark = { GroupDot(null) }) { arranger.colour(group.id, null) } }
            }
        }
        group { item(t(R.string.group_apart), G.SquareSlash, "group-apart") { arranger.apart(group) } }
    }
}

/** "Move Up" and "Move Down" for TalkBack, where there is something to move past: a finger holds the row and takes it there. */
internal fun stepRows(page: ListPage, host: Computer, row: Row): (MenuRows.() -> Unit)? {
    val steps = row.steps ?: return null
    val arranger = Arranger(page.fleet, host)
    if (arranger.hinders(row) != null) return null
    return {
        group {
            if (steps.up != null) item(t(R.string.list_up), G.ArrowUp, "row-up") { arranger.move(row, up = true) }
            if (steps.down != null) item(t(R.string.list_down), G.ArrowDown, "row-down") { arranger.move(row, up = false) }
        }
    }
}

/** "Move to Group" in a project's menu: the groups of its computer, the one it is in ticked, none of them, and a new one. */
internal fun MenuRows.placeRows(group: MenuGroup, page: ListPage, host: Computer, arranger: Arranger, row: ProjectRow) {
    val stand = row.entry.stand
    val root = row.entry.workspace.root
    if (!arranger.able) return group.item(t(R.string.group_move), G.Folders, "row-group", onClick = arranger::older)
    val new = { ListFoot.naming = NamingGroup(page.fleet.spot, host, null, root) }
    group.more(t(R.string.group_move), G.Folders, "row-group", flat = {
        for (one in arranger.groups) if (one.id != stand.group?.id) item(t(R.string.group_move_to, visibleText(one.name))) { arranger.put(root, one.id) }
        if (stand.group != null) item(t(R.string.group_leave)) { arranger.put(root, null) }
        if (stand.top == null) item(t(R.string.group_new_ask), onClick = new)
    }) {
        if (arranger.groups.isNotEmpty()) {
            group { for (one in arranger.groups) item(visibleText(one.name), tag = "to-group-" + one.name, chosen = stand.group?.id == one.id, mark = { GroupDot(one.color) }) { arranger.put(root, one.id) } }
            group { item(t(R.string.group_no), tag = "to-no-group", chosen = stand.group == null) { arranger.put(root, null) } }
        }
        // The new group's name stands in its heading. What is pinned stands on top of the list without one, and nothing would tell of the group.
        group { item(t(R.string.group_new_ask), G.Plus, "to-new-group", if (stand.top != null) t(R.string.group_pinned) else null, enabled = stand.top == null, onClick = new) }
    }
}

/** Asks what a group is called, or is to be. What another group is called is refused while it is written, as the computer would refuse it. The question goes with what
 * it is asked for. */
@Composable
internal fun NameOfGroup(fleet: Fleet, ask: NamingGroup, done: () -> Unit) {
    val listing = ask.host.projects.listing
    val group = listing.groups.firstOrNull { it.id == ask.group }
    val name = group?.name?.let(::visibleText).orEmpty()
    val taken = said(Unarranged.TAKEN)
    val refused = ask.why?.let { said(it) }
    val long = t(R.string.home_name_long)
    NameAlert(t(if (ask.group != null) R.string.group_rename else R.string.group_new), name, t(R.string.name), { given -> Arranger(fleet, ask.host).name(ask, given) }, done,
        tag = "group-name", confirm = t(if (ask.group != null) R.string.session_rename_now else R.string.create), start = ask.written ?: name) { given ->
        when {
            given.isEmpty() -> ""
            given.toByteArray().size > 512 -> long
            listing.groups.any { it.id != ask.group && it.name.lowercase() == given.lowercase() } -> taken
            given == ask.refused -> refused
            else -> null
        }
    }
}
