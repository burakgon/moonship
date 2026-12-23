package com.bgnresearch.moonship

import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.AgentTab
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.Notice
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** An agent of a computer of before profiles in a new tab, in its Terminal. */
internal fun Computer.launch(program: AgentProgram) = newTab(asChat = false) { session -> openEarlier(program, session) }

/** A new tab of the workspace in front whose program is [words], as the computer knows them: `chat:claude` for a chat,
 * `agent:claude@work` for a profile in a Terminal. Once it is in front it is [there]. */
internal fun Computer.launchWords(words: List<String>, there: (Int) -> Unit = {}) = newTab(words.openChat, there) { session -> openWords(words, session) }

/** Whether these words of a start open a chat. */
internal val List<String>.openChat get() = firstOrNull().orEmpty().startsWith("chat:")

/** Opens [words] in the workspace of [session]: one of its tabs where the computer lists the workspace, else in its folder. Where no tab
 * is open it is where a Terminal of that computer opens by itself. */
internal suspend fun Computer.openWords(words: List<String>, session: Session?): Int {
    val workspace = session?.let { projects.listing.workspace(it.id) }
    return if (workspace != null) openWords(words, workspace) else opened(Request.open(words, session?.workspaceFolder.orEmpty()))
}

/** The same in the workspace given, whose folder others may have too. */
internal suspend fun Computer.openWords(words: List<String>, workspace: WorkspaceInfo): Int = opened(projects.listing.opening(words, workspace))

private suspend fun Computer.opened(asked: Request): Int = (answerTo(asked) as? Reply.Opened)?.id ?: throw LinkException(Failure.Invalid)

/** The same for an agent of a computer of before profiles in its Terminal, as it always was started there. */
internal suspend fun Computer.openEarlier(program: AgentProgram, session: Session?): Int =
    if (program.tab && session != null) AgentTab(session.id, session.workspaceFolder, program).attempt().open { answerTo(it) }
    else openWords(listOf(program.command), session)

/** What the computer answers. It counts too where the app is out of sight by then: a tab that was asked for is there, and who took it for
 * lost would ask for a second one. */
internal suspend fun Computer.answerTo(asked: Request): Reply = (bridge?.takeIf { interactive } ?: throw LinkException(Failure.Offline)).request(asked)

/** Waits, a moment at most, until a tab that was just opened can be seen as what it is: the computer has listed it, and where it opens
 * [asChat], what was said in it is here. In front before that it is an empty Terminal for a blink. */
internal suspend fun Computer.awaitOpened(id: Int, asChat: Boolean) {
    withTimeoutOrNull(1_500) {
        snapshotFlow { !interactive || id in sessions && (!asChat || id in sidebar.chats) }.first { it }
        val room = if (asChat && interactive) chat(id) else null
        if (room != null) {
            room.attach()
            snapshotFlow { !interactive || room.ready }.first { it }
        }
    }
}

/** Waits while the app is out of sight or its line to the computer is down, when no new tab is listed, or until [enough] is so. */
internal suspend fun Computer.awaitBack(enough: () -> Boolean) {
    snapshotFlow { interactive || enough() }.first { it }
}

/** Says [why] no tab opened where the sheet that asked for it was put away meanwhile: what the computer [answered], or that no answer came,
 * unless it is away, which is told elsewhere. Behind the lock nothing of the computers is told: it is once that opens. */
internal suspend fun Fleet.tellRefused(host: Computer, why: String, answered: Boolean) {
    if (!answered && !host.online) return
    snapshotFlow { locked }.first { !it }
    val words = EngineWords.of(host.app, host.app.resources.configuration.locales[0].language)?.say(why) ?: why
    notices.say(Notice(words, failed = true, tag = "new-tab-refused"))
}

/** Goes to the tab [open] gives, or tells why there is none. */
private fun Computer.newTab(asChat: Boolean, there: (Int) -> Unit = {}, open: suspend (Session?) -> Int) {
    val session = selectedSession
    val opening = beginOpening() ?: return
    scope.launch {
        try {
            val id = open(session)
            awaitOpened(id, asChat)
            selectOpened(id, opening)
            there(id)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            opening.finish()
            notice = error.projectMessage()
        }
    }
}
