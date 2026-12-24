package com.bgnresearch.moonship.bridge

enum class AgentProgram(val command: String, val label: String) {
    Claude("claude", "Claude Code"), Codex("codex", "Codex"), OpenCode("opencode", "OpenCode"), Pi("pi", "Pi"),
    Antigravity("agy", "Antigravity");

    val hook get() = this == Claude || this == Codex
    /** Its name in a computer's `chatAgents`, and as a chat to start: `chat:claude`. */
    val chatName get() = if (this == Antigravity) "antigravity" else command
    val chat get() = "chat:$chatName"
    /** A computer opens it by [AgentTab]. Antigravity it opens as it does any program, by its name. */
    val tab get() = this != Antigravity
    internal fun accepts(id: String) = when (this) {
        OpenCode -> OPEN_CODE.matches(id)
        Antigravity -> false
        else -> UUID.matches(id)
    }
    internal fun resume(id: String): List<String> {
        verify(accepts(id))
        val argument = when (this) {
            Claude -> "--resume"
            Codex -> "resume"
            OpenCode, Pi, Antigravity -> "--session"
        }
        return listOf(command, argument, id)
    }

    companion object {
        fun named(command: String) = entries.firstOrNull { it.command == command }
        /** The agent that a computer calls [chat] among its chats, where it is one of these. */
        fun chatting(chat: String) = entries.firstOrNull { it.chatName == chat }
        /** What people call the agent of that name: also one that is a chat there alone. */
        fun called(chat: String) = chatting(chat)?.label ?: CHATS[chat] ?: chat
        /** The agent in a tab: by what it tells of itself, as Claude Code does with a longer name, or else by what the tab was opened to run. */
        fun told(app: String, program: String): AgentProgram? {
            val name = if (app == "claude-code") "claude" else app
            return entries.firstOrNull { it.command == name || it.chatName == name } ?: named(program.substringAfterLast('/'))
        }
        /** The one in a tab by the name a computer has for it among its chats: also one that opens as a chat alone, where a person started it by its command. */
        fun running(app: String, program: String): String? = told(app, program)?.chatName ?: listOf(app, program.substringAfterLast('/')).firstOrNull { it in CHATS }
        /** Those that are a chat alone, by a computer's names for them. */
        internal val CHATS = mapOf("gemini" to "Gemini CLI", "qwen" to "Qwen Code", "auggie" to "Auggie", "kimi" to "Kimi", "cline" to "Cline", "droid" to "Droid")
        private val OPEN_CODE = Regex("ses_[0-9a-f]{12}[a-zA-Z0-9]{14}")
        private val UUID = Regex("[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}")
    }
}

internal fun ByteArray.utf8Strict(): String = try {
    decodeToString(throwOnInvalidSequence = true)
} catch (_: java.nio.charset.CharacterCodingException) {
    throw LinkException(Failure.Invalid)
}
