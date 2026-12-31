package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.called
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** Tells a chat's field what its words may name, as that comes to be known. Where words that were kept or brought there name files or commands, these are asked for. */
@Composable
internal fun KeepsNames(room: ChatRoom, session: Session) {
    val writing = room.writing
    val field = writing.field
    val files by remember(room) { derivedStateOf { !writing.runs && '@' in field.text } }
    val commands by remember(room) { derivedStateOf { !writing.runs && '/' in field.text } }
    val chat = room.hello?.chat
    LaunchedEffect(files, room.connected, chat) { if (files && room.paths == null) room.readPaths(session) }
    LaunchedEffect(commands, room.ready, chat) { if (commands) room.readCommands() }
    // What the chat does changes with each step, and what it can be told seldom.
    val known by remember(room) { derivedStateOf { if (commands) Slash.known(room.commands.orEmpty(), room.hello?.agent.orEmpty(), room.state) else emptyMap() } }
    val marks = remember(writing.quotes, writing.kept) { (writing.quotes + writing.kept).map { it.optString("mark") }.filter { it.length > 2 && it.startsWith('[') } }
    val paths = if (files) room.paths else null
    val keys = writing.keys.tails.toMap()
    val folder = room.folder(session).trimEnd('/')
    val names = remember(paths, folder, known, marks, keys) { PieceNames(paths, folder, known, marks, keys) }
    SideEffect { if (writing.pieces.names !== names) writing.pieces.names = names }
}

/** What a tap on a thing in a chat's field opens: a file beside the chat, a skill of the project by the file that says what it does, and a conversation. A folder and what lies elsewhere open nothing. */
@Composable
internal fun opensPieces(state: WorkspaceState, session: Session, room: ChatRoom): (WordPiece) -> (() -> Unit)? {
    val link = LocalChatLink.current
    val here = LocalCodeFiles.current
    val folder = room.folder(session).trimEnd('/')
    return { piece ->
        val reached = piece.reached
        when {
            piece.sort == PieceSort.Key -> ({ room.writing.keys.asks = piece.leads })
            piece.sort == PieceSort.File -> ({ link(pathFrom(folder, piece.leads) + piece.line?.let { "#L$it" }.orEmpty()) })
            piece.sort == PieceSort.Skill -> room.commands?.firstOrNull { Slash.nameOf(it) == piece.leads }?.optString("path")?.takeIf { path -> path.startsWith('/') && here?.holds(ChatLink(path, null)) == true }
                ?.let { path -> { link(path) } }
            reached?.session != null -> ({ state.fleet.goTo(reached, session.host) })
            else -> null
        }
    }
}

/** The whole path of what is called [way] from [folder] on: it may lie beside that, as "../server/main.rs" does. */
internal fun pathFrom(folder: String, way: String): String {
    if (way.startsWith('/')) return way
    var from = folder
    var rest = way
    while (rest.startsWith("../")) {
        from = from.substringBeforeLast('/', "")
        rest = rest.removePrefix("../")
    }
    return "$from/$rest"
}

/** Brings a conversation that words name before the person, as a press on its row does: its tab where it is open, and else it goes on. [from]: the computer of whom the words are for. */
internal fun Fleet.goTo(one: Reached, from: Computer) {
    val session = one.session ?: return
    val host = if (one.on == null) from else saved.firstOrNull { it.profile.name == one.on }
    if (host == null) {
        from.notice = R.string.piece_no_computer
        return
    }
    val bar = host.sidebar
    (bar.talks.entries + bar.chats.entries).firstOrNull { it.value == session && host.sessions[it.key]?.closing == false }?.let { return show(host, it.key) }
    val book = host.conversations
    if (!book.able) {
        from.notice = R.string.failure_offline
        return
    }
    book.freshen()
    host.scope.launch {
        snapshotFlow { book.awaited }.first { !it }
        val row = book.rows?.called(session, one.agent.orEmpty())
        if (row == null) from.notice = R.string.piece_talk_gone
        else book.press(this@goTo, row) { why ->
            host.scope.launch {
                if (why is ResumeNote.Said) tellRefused(host, why.words, answered = true)
                else if (why is ResumeNote.Own) tellRefused(host, host.app.getString(why.words), answered = false)
            }
        }
    }
}
