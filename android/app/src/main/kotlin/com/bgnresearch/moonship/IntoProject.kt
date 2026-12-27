package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.MadeThere
import com.bgnresearch.moonship.bridge.MovedThere
import com.bgnresearch.moonship.bridge.Places
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.TurnTo
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.turn
import com.bgnresearch.moonship.bridge.turnLook
import com.bgnresearch.moonship.bridge.turnUndo
import java.io.File
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/* A conversation that belongs to no project goes on in one: where that is offered, what its page is for, and the way back. It stays on its computer, and it stays the same
 * conversation on every device. */

/** What is chosen on such a page goes with it: nothing of it is kept, and what is written for new work is not touched by it. */
private class Passing : StartShelf {
    override var rows: String? = null
    override var kinds: String? = null
    override suspend fun settle() {}
}

/** The page: the conversation of a [terminal] stands where the words of new work would, and what is chosen is where it goes on. */
@Stable
internal class IntoProject private constructor(fleet: Fleet, val host: Computer, val terminal: Int,
    /** The folder it made that was pressed on the way here. */
    private val pressed: String?, drafts: StartDrafts) : StartFront(fleet, drafts, drafts.begin()) {
    constructor(fleet: Fleet, host: Computer, terminal: Int, pressed: String? = null) :
        this(fleet, host, terminal, pressed, StartDrafts(Passing(), File(fleet.app.cacheDir, "into-project"), host.scope))

    init { draft.choose(StartAim.New(), host.id) }

    override val kinds get() = listOf(StartKind.Project, StartKind.New)
    override val stays get() = true
    override val subject: Any get() = listOf("into-project", host.id, terminal)
    val session: Session? get() = host.sessions[terminal]
    val program: AgentProgram? get() = session?.facts?.let { AgentProgram.told(it.app, it.program) }

    /** It is on its way there. */
    var going by mutableStateOf(false)
        private set
    /** Why its computer did not tell how it stands. */
    var unheard by mutableStateOf<String?>(null)
        private set
    /** What was asked for and under which key, as long as nobody told what became of it. */
    private var asked: Pair<TurnTo, String>? = null

    /** Asks its computer how it stands. What was chosen here stays as long as it is there. */
    suspend fun looks() {
        try {
            val told = ProjectDirectory(host::request).turnLook(terminal)
            unheard = null
            val first = turn == null
            if (!turns(told.copy(waits = fleet.inWords(visibleText(told.waits))), pressed) && first)
                draft.refused(fleet.app.getString(R.string.turn_folder_gone, visibleText(pressed.orEmpty().leaf)))
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            if (turn == null) unheard = fleet.saidOf(error)
        }
    }

    /** The same press has the same key for as long as its answer did not come, and then it is done once however often it is asked for. The page goes as soon as the conversation is
     * there, or asks in itself whether that folder is trusted. */
    override fun does(view: StartView) {
        val to = view.turns() ?: return
        if (going || fleet.locked) return
        val key = asked?.takeIf { it.first == to }?.second ?: UUID.randomUUID().toString().replace("-", "")
        asked = to to key
        going = true
        draft.refused(null)
        host.scope.launch {
            try {
                val turned = fleet.untilTold(host, System.currentTimeMillis() + LONGEST) { turn(terminal, key, to) }
                asked = null
                host.projects.refresh()
                if (turned.warning.isNotBlank()) fleet.warn(turned.warning)
                // Whoever left the page is somewhere else by then.
                if (fleet.pages(fleet.tab).any { it === this@IntoProject }) {
                    // An agent in a Terminal asks there itself whether that folder is trusted, and its chat has no answer for it.
                    if (turned.trust && host.chat(turned.terminal) == null) terminal() else fleet.show(host, turned.terminal)
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (error !is StartUnsure) asked = null
                val why = fleet.saidOf(error)
                if (fleet.pages(fleet.tab).any { it === this@IntoProject }) draft.refused(why) else fleet.startRefused(why)
                host.projects.refresh()
            } finally {
                going = false
            }
        }
    }

    /** Its Terminal: what stands there unsent is sent or taken out by the person. */
    fun terminal() {
        val session = session
        fleet.show(host, terminal)
        if (session != null) host.chatShown(session)?.showTerminal()
    }

    private companion object {
        /** As long as it may take until its agent goes on there, and its computer is reached again. */
        const val LONGEST = 180_000L
    }
}

/** Why it is not for now. */
internal enum class TurnWait(@StringRes val words: Int) { Done(R.string.turn_when_done), Answered(R.string.turn_when_answered), Older(R.string.start_older) }

/** A way into a project stands there; [wait]: grey, with why. */
internal class TurnOffer(val wait: TurnWait? = null)

/** Whether what goes on in a [terminal] can go on in a project: a conversation that has none, and is nobody's Helper; or a shell alone, in a folder that can be one. Null: it is not offered. */
internal fun Fleet.turnOffer(host: Computer, terminal: Int): TurnOffer? = host.turnOffer(terminal, finds.places(host.id))

internal fun Computer.turnOffer(terminal: Int, places: Places?): TurnOffer? {
    val session = sessions[terminal]?.takeIf { interactive && !it.raw } ?: return null
    val row = projects.listing.temps.firstOrNull { terminal in it.terminals }.takeIf { terminal !in sidebar.parents }
    return turnOffer(row, projects.listing.turns, session.signal, session.facts.folder.takeIf { isShell(session) }, places)
}

/** The same of one that stands in that [row] of no project, on a computer that can do it or does not know it yet ([turns]); [shell]: nothing but a shell is in it, and in this folder now, "" where
 * that is not told. */
internal fun turnOffer(row: WorkspaceInfo?, turns: Boolean, signal: Signal, shell: String?, places: Places?): TurnOffer? {
    if (row == null) return null
    // Where a shell went since it was opened is told by itself and not by the list.
    if (shell != null && if (shell.isEmpty() || shell == row.folder) row.general else places?.everyday(shell) == true) return null
    return TurnOffer(if (!turns) TurnWait.Older else when (signal) {
        Signal.Working, Signal.Waking -> TurnWait.Done
        Signal.Waiting -> TurnWait.Answered
        else -> null
    })
}

/** No agent is in it, and none was. */
private fun Computer.isShell(session: Session) = session.facts.let { bareShell(session.signal, AgentProgram.told(it.app, it.program), session.id in sidebar.chats, it.status, it.conversation) }

/** Whether a folder is never a project: the home folder with all that is over it, those that every account has, and the one that new projects go into. */
internal fun Places.everyday(folder: String): Boolean {
    val at = folder.trimEnd('/')
    return home.trimEnd('/').let { it == at || it.startsWith("$at/") } || folder in general || folder == usual
}

/** A folder that the conversation of a [terminal] made and that could be its project: the last, as its computer tells it. None while it works, or once that folder is one. */
internal fun Computer.madeBy(terminal: Int): MadeThere? = if (!canTurn(terminal)) null else
    projects.listing.temps.firstOrNull { terminal in it.terminals }?.made?.lastOrNull { it.terminal == terminal }?.takeIf { offers(it.folder) }

/** Whether the conversation of a [terminal] can go into a project as it stands. */
internal fun Computer.canTurn(terminal: Int) = turnOffer(terminal, null)?.let { it.wait == null } == true

/** No project has that folder yet. */
internal fun Computer.offers(folder: String) = projects.listing.let { it.turns && it.workspaces.none { row -> row.folder == folder } }

/** The conversation of a [terminal] came into its project from none, and that can be taken back still. */
internal fun Computer.movedBy(terminal: Int): MovedThere? = projects.listing.workspaces.firstNotNullOfOrNull { row -> row.moved.firstOrNull { it.terminal == terminal } }

/** The way into a project for what goes on in a [terminal]; [folder] is one it made, where that was pressed. A shell has nothing to be asked: the folder it stands in becomes the project at once,
 * or it goes to the one that has that. */
internal fun Fleet.turnInto(host: Computer, terminal: Int, folder: String? = null) {
    if (locked || host !in saved) return
    val session = host.sessions[terminal] ?: return
    if (!host.isShell(session)) {
        // Whoever looks at its Terminal is there again afterwards, and not in its chat.
        if (host.selected == terminal && !session.talk.decided) session.talk.choose(session.talk.chat)
        return open(IntoProject(this, host, terminal, folder))
    }
    turns(host, terminal) { api ->
        val look = api.turnLook(terminal)
        if (!look.can) throw StartRefused(StartTells({ id, values -> app.getString(id, *values) }, app.resources.configuration.locales[0]).say(StartSentence.NotNow(inWords(visibleText(look.waits)))))
        val to = look.project?.let { TurnTo.Project(it.id, it.work) } ?: look.own.firstOrNull()?.let { TurnTo.Own(it.folder) } ?: throw LinkException(Failure.Invalid)
        val turned = api.turn(terminal, UUID.randomUUID().toString().replace("-", ""), to)
        if (turned.warning.isNotBlank()) warn(turned.warning)
    }
}

/** Takes the way of a conversation into its project back. */
internal fun Fleet.turnBack(host: Computer, terminal: Int) = turns(host, terminal) { it.turnUndo(terminal) }

/** One thing at a time for each Terminal. */
private fun Fleet.turns(host: Computer, terminal: Int, run: suspend (ProjectDirectory) -> Unit) {
    if (locked || terminal in host.turning) return
    host.turning += terminal
    host.scope.launch {
        try {
            run(ProjectDirectory(host::answerTo))
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            startRefused(saidOf(error))
        } finally {
            host.turning -= terminal
        }
        host.projects.refresh()
    }
}
