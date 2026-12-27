package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatClone
import com.bgnresearch.moonship.bridge.ChatMoved
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells

/* What a chat has to say of the folder it works in: that its repository is on its way there, that it is there, and that the conversation goes on in another one. */

/** The key of the first of these in the conversation's list, which stands over all that is said. */
internal const val CLONE = "clone"

/** What is said fills the list from its end; what tells of the clone stands at the top meanwhile, and goes up with the rest once that needs the room. */
internal val UnderClone = object : Arrangement.Vertical {
    override fun Density.arrange(totalSize: Int, sizes: IntArray, outPositions: IntArray) {
        var end = totalSize
        for (at in sizes.indices.reversed()) {
            end -= sizes[at]
            outPositions[at] = if (at == 0) 0 else end
        }
    }
}

/** A repository on its way into the folder of the chat: from where, to which computer and folder, how far it is, and Stop, which brings the page back that it was begun on. */
@Composable
internal fun CloneLine(fleet: Fleet, room: ChatRoom, clone: ChatClone) {
    val coming = room.host.projects.listing.coming.firstOrNull { it.terminal == room.terminal }
    val stopping = clone.stopping || coming != null && fleet.finds.stops(room.host.id, coming.id)
    FolderLine(room, t(R.string.clone_on, called(clone.address)), clone.folder, "chat-cloning", end = if (stopping) null else ({
        Act(t(R.string.start_stop), "chat-cloning-stop") { fleet.stop(room, coming) }
    })) {
        val percent = clone.percent
        when {
            stopping -> Text(t(R.string.start_stopping), Modifier.testTag("chat-cloning-says"), color = ink.muted, style = Type.second)
            clone.waits.isNotEmpty() -> Text(t(R.string.start_waiting, visibleText(clone.waits)), Modifier.testTag("chat-cloning-says"), color = ink.muted, style = Type.second)
            percent != null -> Far(percent, Modifier.testTag("chat-cloning-percent"), wide = true)
        }
    }
}

/** The same once it is there: the first line of the conversation from then on. */
@Composable
internal fun ClonedLine(room: ChatRoom, clone: ChatClone) = FolderLine(room, t(R.string.clone_done, called(clone.address)), clone.folder, "chat-cloned")

/** A repository by its owner and its name. */
private fun called(address: String) = visibleText(RepositoryPlace.of(address)?.shown ?: address)

/** One of these: what it says, and under it in quieter words on which computer and where. At the [end] what can be done, under the words where those are large. */
@Composable
private fun FolderLine(room: ChatRoom, says: String, folder: String, tag: String, end: (@Composable () -> Unit)? = null, more: (@Composable () -> Unit)? = null) {
    val where = visibleText(room.host.profile.name) + " · " + visibleText(abbreviate(folder))
    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag(tag), Arrangement.spacedBy(Work.gap)) {
        AtFirstLine(Type.row, width = Work.sign) { Glyph(G.Download, tint = ink.muted, size = Work.mark.grown()) }
        Column(Modifier.weight(1f)) {
            Column(Modifier.semantics(mergeDescendants = true) {}.tells("$says. $where")) {
                NameText(says, color = ink.muted, style = Type.row)
                NameText(where, color = ink.quiet, style = Type.second)
            }
            more?.invoke()
            if (largeText) end?.invoke()
        }
        if (!largeText && end != null) Column(Modifier.align(Alignment.Bottom)) { end() }
    }
}

/** The conversation goes on in another folder, and what stayed where it was. [undo] takes that back, as long as it can be. */
@Composable
internal fun MovedLine(room: ChatRoom, moved: ChatMoved, busy: Boolean, undo: () -> Unit) {
    val path = visibleText(abbreviate(moved.folder))
    val stayed = StartTells(appWords(), LocalConfiguration.current.locales[0]).stayed(moved.loose, moved.from)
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
