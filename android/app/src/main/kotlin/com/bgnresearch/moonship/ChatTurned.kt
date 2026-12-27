package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatMade
import com.bgnresearch.moonship.bridge.ChatMoved
import com.bgnresearch.moonship.bridge.MadeThere
import com.bgnresearch.moonship.bridge.MovedThere
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.RoundTarget
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells

/* A conversation without a project where it stands itself: the folder its agent made, which a press takes for its project, and where it goes on since it has one, with the way back. A chat
 * says both among what was said; a Terminal has them at the end of its tabs, for Moonship writes nothing into the screen of a program. */

/** The key of the line that tells of it in a chat's list. */
internal const val MOVED = "moved"

/** Where the conversation goes on since it has a project. Of one in a Terminal that is shown as a chat its computer's list alone tells. */
internal val ChatRoom.went: ChatMoved? get() = state?.moved ?: if (!follows) null else host.movedBy(terminal)?.let { ChatMoved(it.folder, it.left, undo = true, it.loose, it.from) }

/** The folder that was made in a [turn] and could be its project: not while its agent goes on, for that may not be done yet. */
internal fun ChatRoom.made(turn: ChatItem, newest: Boolean): ChatMade? =
    (turn.made ?: if (follows && newest) host.madeBy(terminal)?.let { ChatMade(it.folder, it.name) } else null)?.takeIf { host.canTurn(terminal) && host.offers(it.folder) }

/** The way into a project, first in every menu that such a conversation has; grey, with why, while it is not for now. */
internal fun MenuRows.turnRows(offer: TurnOffer?, computer: String, run: () -> Unit) {
    if (offer == null) return
    val why = offer.wait?.let { t(it.words, visibleText(computer)) }
    group { item(t(R.string.turn_into_asked), G.Folder, "turn-into", note = why, enabled = why == null, onClick = run) }
}

internal fun MenuRows.turnRows(fleet: Fleet, host: Computer, terminal: Int) =
    turnRows(fleet.turnOffer(host, terminal), host.profile.name) { fleet.turnInto(host, terminal) }

/** Under the answer of the turn that made it, where a turn in a project has the files it changed: the folder's name and what a press does with it. Both in one line, or one under the other. */
@Composable
internal fun MadeButton(fleet: Fleet, room: ChatRoom, made: ChatMade) {
    val name = visibleText(made.name)
    val turn = t(R.string.turn_into_asked)
    val press = remember { MutableInteractionSource() }
    Box(Modifier.heightIn(min = Measure.target).clickable(press, null, role = Role.Button) { fleet.turnInto(room.host, room.terminal, made.folder) }.tells("$name, $turn").testTag("made-${made.name}")
        .padding(vertical = 4.dp),
        contentAlignment = Alignment.CenterStart) {
        Row(Modifier.footPlane(press), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Glyph(G.Folder, tint = ink.muted, size = 16.dp.grown())
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                NameText(name, color = ink.text, style = Type.row.copy(fontWeight = FontWeight.SemiBold))
                NameText(turn, color = Brand.word, style = Type.row)
            }
        }
    }
}

/** The conversation goes on in another folder, and what stayed where it was. [undo] takes that back, as long as it can be. */
@Composable
internal fun MovedLine(moved: ChatMoved, busy: Boolean, undo: () -> Unit) {
    val path = visibleText(abbreviate(moved.folder))
    val stayed = startTells().stayed(moved.loose, moved.from)
    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag("chat-moved"), Arrangement.spacedBy(Work.gap)) {
        AtFirstLine(Type.row, width = Work.sign) { Glyph(G.Folder, tint = ink.muted, size = Work.mark.grown()) }
        Column(Modifier.weight(1f)) {
            Column(Modifier.semantics(mergeDescendants = true) {}.tells("${t(R.string.turn_goes_on)} $path. ${stayed.orEmpty()}")) {
                Text(t(R.string.turn_goes_on), color = ink.muted, style = Type.row)
                NameText(path, Modifier.testTag("chat-moved-to"), ink.text, Type.row)
                if (stayed != null) NameText(stayed, Modifier.testTag("chat-moved-left"), ink.muted, Type.second)
            }
            if (moved.undo && largeText) Act(t(R.string.undo), "chat-moved-undo", !busy, press = undo)
        }
        if (moved.undo && !largeText) Column(Modifier.align(Alignment.CenterVertically).widthIn(max = 160.dp)) { Act(t(R.string.undo), "chat-moved-undo", !busy, press = undo) }
    }
}

/** Both of a conversation in its Terminal, at the end of its tabs: with their words where the row has room for them, else a sign that opens to them. Nothing under the row moves for it. */
@Composable
internal fun TurnedSign(state: WorkspaceState, session: Session) {
    val host = state.host
    if (session.document != null || host.chatShown(session) != null) return
    val moved = host.movedBy(session.id)
    val made = if (moved == null) host.madeBy(session.id) else null
    if (moved == null && made == null) return
    val busy = session.id in host.turning
    BoxWithConstraints(contentAlignment = Alignment.CenterEnd) {
        when {
            maxWidth < WORDS -> TurnedMenu(state, session, moved, made, busy)
            moved != null -> GoesOnChip(moved, busy, Modifier.widthIn(max = maxWidth / 2)) { state.fleet.turnBack(host, session.id) }
            made != null -> MadeChip(made, Modifier.widthIn(max = maxWidth / 2)) { state.fleet.turnInto(host, session.id, made.folder) }
        }
    }
}

/** From this width of the row the words of it stand there. */
private val WORDS = 560.dp

@Composable
private fun TurnedMenu(state: WorkspaceState, session: Session, moved: MovedThere?, made: MadeThere?, busy: Boolean) {
    val host = state.host
    val fleet = state.fleet
    val focus = LocalFocusManager.current
    var open by remember(session) { mutableStateOf(false) }
    val says = if (moved == null) visibleText(made?.name.orEmpty()) else goesOn(moved)
    Box {
        RoundTarget(G.Folder, says, Color.Transparent, Brand.word, Modifier, "session-turned", enabled = true, chosen = null, busy = busy) {
            focus.clearFocus()
            open = true
        }
        MenuPopup(open, { open = false }, head = true) {
            if (moved != null) group(says, quiet = true) { item(t(R.string.undo), G.Undo2, "session-turn-undo") { fleet.turnBack(host, session.id) } }
            else if (made != null) group(says) { item(t(R.string.turn_into_asked), G.Folder, "session-turn-into") { fleet.turnInto(host, session.id, made.folder) } }
        }
    }
}

/** Where it goes on and what stayed, as one says it. */
@Composable
private fun goesOn(moved: MovedThere): String {
    val stayed = startTells().stayed(moved.loose, moved.from)
    return listOfNotNull(t(R.string.turn_goes_on) + " " + visibleText(abbreviate(moved.folder)) + if (stayed == null) "" else ".", stayed).joinToString(" ")
}

@Composable
private fun MadeChip(made: MadeThere, modifier: Modifier, press: () -> Unit) {
    val name = visibleText(made.name)
    val turn = t(R.string.turn_into_asked)
    TurnedChip(modifier, "session-turn-into", "$name, $turn", press) {
        ChipWords(name, ink.text, Modifier.weight(1f, fill = false), FontWeight.SemiBold)
        ChipWords(turn, Brand.word)
    }
}

@Composable
private fun GoesOnChip(moved: MovedThere, busy: Boolean, modifier: Modifier, undo: () -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
    TurnedChip(modifier.testTag("session-moved"), "", goesOn(moved), null) {
        ChipWords(t(R.string.turn_goes_on), ink.muted)
        ChipWords(visibleText(abbreviate(moved.folder)), ink.text, Modifier.weight(1f, fill = false))
    }
    Act(t(R.string.undo), "session-turn-undo", !busy, press = undo)
}

/** A plane in the row of the tabs, with the sign of a folder before its words. */
@Composable
private fun TurnedChip(modifier: Modifier, tag: String, says: String, press: (() -> Unit)?, words: @Composable RowScope.() -> Unit) =
    Box((if (press == null) modifier else modifier.clickable(role = Role.Button, onClick = press)).heightIn(min = Measure.target).tells(says).then(if (tag.isEmpty()) Modifier else Modifier.testTag(tag)),
        contentAlignment = Alignment.Center) {
        Row(Modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(12.dp)).background(Plane.raised).padding(horizontal = 12.dp, vertical = 6.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            Glyph(G.Folder, tint = ink.muted, size = 16.dp.grown())
            words()
        }
    }

/** Words of such a plane, which has one line. */
@Composable
private fun ChipWords(words: String, color: Color, modifier: Modifier = Modifier, weight: FontWeight = FontWeight.Normal) =
    Text(words, modifier, color = color, style = Type.row.copy(fontWeight = weight), maxLines = 1, softWrap = false, overflow = TextOverflow.MiddleEllipsis)
