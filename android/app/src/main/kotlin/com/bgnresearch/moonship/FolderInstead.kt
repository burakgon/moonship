package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import com.bgnresearch.moonship.bridge.ChatItem

/** The folders of the chat's computer, to choose the one its conversation goes on in, where its own is gone. */
@Composable
internal fun FolderInstead(room: ChatRoom, note: ChatItem) {
    val folders = remember(note.id) { StartFolders(StartUse.Loose) }
    val field = remember(note.id) { TextFieldState() }
    val host = room.host
    FolderSheet(folders, field, StartThere(host.id, host.profile.name), host, StartFolders.HOME, {}, { room.picksFolder = null }, null) { path, _ ->
        room.goesTo(note, path)
        room.picksFolder = null
    }
}
