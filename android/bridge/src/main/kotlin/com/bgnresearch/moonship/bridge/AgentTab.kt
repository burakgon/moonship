package com.bgnresearch.moonship.bridge

import java.util.UUID

/** Starts a normal interactive CLI in a new terminal. The desktop resolves
 * the executable and verifies that the source process is still in folder. */
data class AgentTab(
    val parent: Int,
    val folder: String,
    val program: AgentProgram,
    val browser: Boolean = false,
    val questions: Boolean = false,
    val gitReview: Boolean = false,
) {
    val valid get() = parent > 0 && folder.startsWith('/') && folder.none(Char::isISOControl) &&
        folder.toByteArray().let { it.size <= 16_384 && it.decodeToString() == folder } &&
        !(questions && program == AgentProgram.OpenCode)

    fun attempt(): TabAttempt = TabAttempt(this, UUID.randomUUID().toString().replace("-", ""))
    override fun toString() = "AgentTab(parent=$parent, program=$program)"
}

/** One receipt belongs to one exact selection. The app never retries a
 * launch after reconnect. A second confirmation starts a separate attempt. */
class TabAttempt internal constructor(val tab: AgentTab, internal val key: String) {
    init { verify(tab.valid && key.length == 32 && key.all { it in 'a'..'f' || it in '0'..'9' }) }

    val request = Request.command(54, tab.parent) {
        string(tab.folder)
        string(tab.program.command)
        val flags = (if (tab.browser) 1 else 0) or
            (if (tab.questions) 2 else 0) or (if (tab.gitReview) 4 else 0)
        int(flags)
        string(key)
    }

    suspend fun open(send: suspend (Request) -> Reply): Int {
        val reply = try {
            send(request)
        } catch (e: LinkException) {
            if (e.detail == "malformed request") throw LinkException(Failure.Unsupported)
            throw e
        }
        val opened = (reply as? Reply.Opened)?.id ?: throw LinkException(Failure.Invalid)
        verify(opened > 0 && opened != tab.parent)
        return opened
    }
}
