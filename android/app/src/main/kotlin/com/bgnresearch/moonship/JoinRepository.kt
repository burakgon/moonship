package com.bgnresearch.moonship

import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateListOf
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Joined
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The repositories of its project that the work [ws] has no branch in, in the project's order. None for the project's own row, nor on a computer that keeps one for each project. */
internal fun ProjectListing.lacking(ws: WorkspaceInfo): List<ProjectRepository> {
    if (!holdsRepositories || ws.id.isEmpty() || ws.folder == ws.root) return emptyList()
    // A row that tells of none has the project's own.
    val has = if (ws.repositories.isEmpty()) setOf(ws.root) else ws.repositories.mapTo(HashSet()) { it.source }
    return primary(ws.root)?.takeIf { it.folder == it.root }?.repositories.orEmpty().filter { !it.missing && it.source !in has }
}

/** Gives a piece of work one more of its project's repositories: the same branch there, in a folder beside its others. It goes on wherever its person is meanwhile,
 * and says at the foot what came of it. */
@Stable
internal class Joins(private val host: Computer) {
    /** Those on their way, by the work and by their ids in the project. */
    private val asked = mutableStateListOf<Pair<String, String>>()

    /** What the work [ws] can still be given. */
    fun offer(ws: WorkspaceInfo): List<ProjectRepository> = host.projects.listing.lacking(ws).filter { ws.id to it.id !in asked }

    fun join(ws: WorkspaceInfo, one: ProjectRepository) {
        val key = ws.id to one.id
        if (key in asked) return
        asked += key
        host.scope.launch {
            val slow = launch {
                delay(SOON)
                ListFoot.goes(host.app.getString(R.string.repository_adding, visibleText(one.name))) { key in asked }
            }
            try {
                val joined = ProjectDirectory(host::request).join(ws.id, one.id)
                slow.cancel()
                joined(host.projects.listing.same(ws) ?: ws, joined)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                slow.cancel()
                ListFoot.say(host.sleeping.say(host.wordsOf(error)), null, failed = true)
            } finally {
                asked -= key
                host.scope.launch { host.projects.refresh(explicit = true) }
            }
        }
    }

    private fun joined(ws: WorkspaceInfo, joined: Joined) {
        val agents = ws.terminals.mapNotNull(host.sessions::get).filter { !it.closing && !it.ended && it.id !in host.sidebar.chats }.mapNotNull { it.facts.agent }.distinct()
        val words: Words = { id, values -> host.app.getString(id, *values) }
        val next = words.gives(agents, wayTo(joined.folder, ws.folder))
        // What a person should look at in it, as a file that could not be copied.
        val warning = visibleText(joined.warning).ifBlank { null }?.let(host.sleeping::say)
        ListFoot.done(listOfNotNull(words(R.string.repository_was_added, arrayOf(visibleText(joined.name))), next, warning).joinToString(" "),
            next = next != null, failed = warning != null)
    }

    private companion object {
        /** So long nobody waits for it. */
        const val SOON = 500L
    }
}

/** The agent in a Terminal, by the name a computer has for it. One asleep starts again as one awake does; one that ended is none. */
internal val Facts.agent: String? get() = if (exitStatus == null) AgentProgram.running(app, program) else null

/** How [folder] is reached from another, as it is typed there: "../server". */
internal fun wayTo(folder: String, from: String): String {
    val (there, here) = listOf(folder, from).map { it.trimEnd('/').split('/') }
    val shared = there.zip(here).takeWhile { (a, b) -> a == b }.size
    return (List(here.size - shared) { ".." } + there.drop(shared)).joinToString("/")
}

/** The agents that take another folder as they start. The others go where they are told. */
private val START_WITH_FOLDERS = setOf("claude", "antigravity", "codex", "pi", "gemini", "qwen")

/** What gives the folder at [way] to the [agents] that already run in Terminals of the work, by the names a computer has for them: those that take one as they start are
 * started again, the others are told where it is. None where it lies in their own, and a chat tells its agent by itself. */
internal fun Words.gives(agents: List<String>, way: String): String? {
    if (agents.isEmpty() || !way.startsWith("..")) return null
    val (start, told) = agents.partition { it in START_WITH_FOLDERS }.toList().map { it.map(AgentProgram::called) }
    val tell = when {
        told.isEmpty() -> null
        told.size == 1 -> this(R.string.repository_tell, arrayOf(told.single(), way))
        start.isEmpty() -> this(R.string.repository_tell_all, arrayOf(way))
        else -> this(R.string.repository_tell_several, arrayOf(listed(told), way))
    }
    val again = when {
        start.isEmpty() -> null
        start.size == 1 -> this(R.string.repository_start_again, arrayOf(start.single()))
        told.isEmpty() -> this(R.string.repository_start_all_again, emptyArray())
        else -> this(R.string.repository_start_others_again, emptyArray())
    }
    return listOfNotNull(tell, again).joinToString(" ")
}
