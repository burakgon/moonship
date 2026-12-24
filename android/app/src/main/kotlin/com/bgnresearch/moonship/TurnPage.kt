package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.ProjectRepository
import java.io.Closeable

/** What one turn of a chat changed in several repositories of its project: the files of each under its name. Each asks for its own, and shows the changes of
 * one of its files as a page about that one alone does. */
internal class TurnPage(terminal: Session, turns: List<Pair<ProjectRepository, ChatTurn>>) : Panel, Closeable {
    val host = terminal.host
    val parts = turns.map { (one, turn) -> ReviewPage(terminal, turn = turn, repository = one) }
    override val subject = listOf("turn", terminal, turns.first().second.number)
    private var chosen by mutableStateOf(parts.first())

    /** The one whose file is in sight. While that of another is read, it is the one before. */
    val shown: ReviewPage get() = if (chosen.detail != null) chosen else parts.firstOrNull { it.detail != null } ?: chosen

    fun preview(part: ReviewPage, file: Change) {
        if (!part.ready) return
        // The notes stay where they were asked for.
        chosen = part
        part.preview(file)
    }

    fun back(fleet: Fleet) {
        val page = shown
        if (page.notesVisible || page.detail == null) return page.back(fleet)
        if (parts.none { it.busy }) parts.forEach(ReviewPage::leave)
    }

    override fun close() = parts.forEach(ReviewPage::close)
}
