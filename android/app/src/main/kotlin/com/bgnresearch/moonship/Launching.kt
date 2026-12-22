package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.launch

/** An agent of a computer of before profiles in a Terminal, as it always was started there. */
internal fun Computer.launch(program: AgentProgram) = newTab { session ->
    if (program.tab) AgentTab(session.id, session.workspaceFolder, program).attempt().open(::request)
    else openWords(listOf(program.command), session)
}

/** A new tab of the workspace in front whose program is [words], as the computer knows them: `chat:claude` for a chat,
 * `agent:claude@work` for a profile in a Terminal. */
internal fun Computer.launchWords(words: List<String>) = newTab { session -> openWords(words, session) }

/** Opens [words] in the workspace of [session]: one of its tabs where the computer lists the workspace, else in its folder. */
internal suspend fun Computer.openWords(words: List<String>, session: Session): Int {
    val workspace = projects.listing.workspace(session.id)?.takeIf { it.id.isNotEmpty() }
    val reply = request(workspace?.let { Request.workspaceProgram(it.id, words, it.folder) }
        ?: Request.open(words, session.workspaceFolder))
    return (reply as? Reply.Opened)?.id ?: throw LinkException(Failure.Invalid)
}

/** Goes to the tab [open] gives, or tells why there is none. */
private fun Computer.newTab(open: suspend (Session) -> Int) {
    val session = selectedSession ?: return
    val opening = beginOpening() ?: return
    scope.launch {
        try {
            selectOpened(open(session), opening)
        } catch (error: Exception) {
            opening.finish()
            notice = error.projectMessage()
        }
    }
}
