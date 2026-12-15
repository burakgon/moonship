package com.bgnresearch.moonship.bridge

import org.json.JSONObject

enum class BotSchedule(val minutes: Int) { Manual(0), Hourly(60), Daily(1440), Weekly(10080) }
enum class BotStatus(val key: String) {
    Ready(""), Running("running"), Answered("answered"), Waiting("needs_input"),
    Failed("failed"), Cancelled("cancelled"), Stopping("stopping"),
}

data class BotProfile(val name: String, val agent: String, val instructions: String) {
    val valid get() = name.safeLabel(128) && agentName.matches(agent) &&
        instructions.isNotBlank() && instructions.botText(4096)

    override fun toString() = "BotProfile"
}

data class SavedBot(
    val id: String,
    val workspace: String,
    val profile: BotProfile,
    val schedule: BotSchedule,
    val next: Long,
    val terminal: Int?,
    val status: BotStatus,
    val turn: String?,
    val revision: String? = null,
) {
    val busy get() = status == BotStatus.Running || status == BotStatus.Stopping
    val editable get() = !busy && status != BotStatus.Waiting
    val canStop get() = turn != null && (status == BotStatus.Running || status == BotStatus.Waiting)
    internal val revisionArgument get() = if (revision == null) emptyArray() else arrayOf(revision)

    fun accepts(message: String) = !busy && (status != BotStatus.Waiting || message.isNotBlank()) &&
        message.botText(8192)

    override fun toString() = "SavedBot(status=$status, schedule=$schedule)"
}

data class BotMessage(val role: Role, val text: String) {
    enum class Role { User, Assistant }
    override fun toString() = "BotMessage(role=$role)"
}

internal fun JSONObject.history(): List<BotMessage> {
    val rows = getJSONArray("messages")
    verify(rows.length() <= 128, Failure.Overflow)
    var bytes = 0
    return List(rows.length()) { index ->
        with(rows.getJSONObject(index)) {
            val role = when (text("role")) {
                "user" -> BotMessage.Role.User
                "assistant" -> BotMessage.Role.Assistant
                else -> throw LinkException(Failure.Invalid)
            }
            val text = text("text")
            bytes += text.toByteArray().size
            verify(bytes <= 256 * 1024, Failure.Overflow)
            BotMessage(role, text)
        }
    }
}

private fun String.botText(limit: Int) = toByteArray().size <= limit &&
    none { it.isISOControl() && it != '\n' && it != '\t' }

internal fun JSONObject.availableAgents(): List<String> {
    val values = getJSONArray("agents")
    verify(values.length() <= 1024, Failure.Overflow)
    return List(values.length()) { i ->
        val value = values.get(i) as? String ?: throw LinkException(Failure.Invalid)
        value.also { verify(agentName.matches(it)) }
    }.distinct()
}

internal fun JSONObject.bots(workspaces: Set<String>): List<SavedBot> {
    val values = getJSONArray("bots")
    verify(values.length() <= 64, Failure.Overflow)
    val ids = mutableSetOf<String>()
    return List(values.length()) { index ->
        with(values.getJSONObject(index)) {
            val id = text("id")
            val workspace = text("workspace")
            verify(id.safeLabel() && ids.add(id) && workspace in workspaces)
            val profile = BotProfile(text("name"), text("agent"), text("instructions"))
            verify(profile.valid)
            val minutes = number("minutes")
            val schedule = BotSchedule.entries.firstOrNull { it.minutes.toLong() == minutes }
                ?: throw LinkException(Failure.Invalid)
            val next = number("next")
            verify(next in 0L..(Long.MAX_VALUE / 1000) && (next == 0L) == (minutes == 0L))
            val terminal = number("terminal")
            verify(terminal in 0..Int.MAX_VALUE.toLong())
            val status = BotStatus.entries.firstOrNull { it.key == text("status") }
                ?: throw LinkException(Failure.Invalid)
            val turn = if (has("turn")) text("turn").also { verify(it.safeLabel()) } else null
            val revision = if (has("revision")) text("revision").also { value ->
                verify(value.length in 1..128 && value.all { it.code in 32..126 })
            } else null
            SavedBot(id, workspace, profile, schedule, next, terminal.takeIf { it > 0 }?.toInt(), status, turn, revision)
        }
    }
}
