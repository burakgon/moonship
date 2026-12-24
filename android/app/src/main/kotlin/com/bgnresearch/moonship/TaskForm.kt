package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.TASK_LIMIT
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import org.json.JSONObject

/** What a form lacks before its computer can take it. */
internal enum class TaskLack { Name, Words, Shorter, Conversation, Project, Day }

/** Whether the runs of a task for [folder] work in it itself, without a branch and a copy of their own. A [task] that is there goes on where it worked, whatever was
 * cloned into the folder since: its computer tells that of it. A new one, or one that is given that folder now, does so where the project there holds no Git repository. */
internal fun worksInFolder(folder: String, project: WorkspaceInfo?, task: JSONObject?): Boolean {
    val place = task?.optJSONObject("place")
    if (place?.text("kind") == "new" && place.text("folder") == folder) return task.optBoolean("notInGit")
    return project != null && !project.hasGit
}

/** What the form of a scheduled task holds (0.30), as the window's form has it (`crates/moonship/src/app/tasks_page.rs`), and
 * the words of `tasks add` and `tasks edit` made of it. A task's files are not here: a phone names no file of a computer,
 * so a task made here has none and one changed here keeps its own. */
internal data class TaskFields(
    val name: String = "",
    val words: String = "",
    /** One conversation that each run adds a message to; else a new workspace of [project] each run, or its folder itself
     * where that is not in Git. */
    val talk: Boolean = false,
    /** The project's folder on its computer. */
    val project: String = "",
    /** The branch each workspace starts from; empty for the project's usual one. */
    val branch: String = "",
    /** The conversation's agent as the computer names it (`claude`, `codex`, `antigravity`), its id and its title. */
    val agent: String = "",
    val conversation: String = "",
    val title: String = "",
    /** The profile its workspace starts as a chat, with a model and an effort of the agent's list; empty for the profile's
     * own. */
    val profile: String = "claude",
    val model: String = "",
    val effort: String = "",
    /** What the agent may do unattended: plan, ask, edits, auto or full. */
    val may: String = "ask",
    /** One of [KINDS], with the parts that kind reads. */
    val kind: String = "weekdays",
    /** `2026-12-20`, on the computer's clock. */
    val date: String = "",
    /** `09:00`. */
    val at: String = "09:00",
    /** Every so many hours, or minutes where [hours] is false. */
    val every: Int = 1,
    val hours: Boolean = true,
    /** The days of the week, bit 0 Sunday to bit 6 Saturday. */
    val days: Int = 0b0111110,
    /** The day of the month, 1 to 31. */
    val day: Int = 1,
    val cron: String = "0 9 * * 1-5",
    /** A command run before each run; empty for none. */
    val check: String = "",
    /** Minutes, 0 for none. */
    val limit: Int = 30,
    /** skip, queue or stop. */
    val overlap: String = "skip",
    val catchUp: Boolean = false,
) {
    /** Its name as the computer keeps it: without the space around it, and no longer than that holds. */
    val kept: String get() = name.trim().let { if (it.codePointCount(0, it.length) > NAME) it.substring(0, it.offsetByCodePoints(0, NAME)) else it }

    /** The schedule as the computer reads it, as the window's form writes it, and the computer after it: whole hours in hours, so that
     * the same schedule is the same line. */
    fun line(): String {
        val at = at.trim()
        return when (kind) {
            "once" -> "once ${date.trim()} $at"
            "every" -> if (!hours && every > 0 && every % 60 == 0) "every ${every / 60}h" else "every $every${if (hours) "h" else "m"}"
            "weekdays" -> "weekdays $at"
            "weekly" -> "weekly ${(0..6).filter { days and (1 shl it) != 0 }.joinToString(",") { DAY_WORDS[it] }} $at"
            "monthly" -> "monthly $day $at"
            "cron" -> "cron ${cron.trim()}"
            else -> "daily $at"
        }
    }

    /** The first of what it lacks: a name, words within the computer's limit, a place to run in and, in a week, a day. */
    val lack: TaskLack? get() = when {
        name.isBlank() -> TaskLack.Name
        words.isBlank() -> TaskLack.Words
        words.encodeToByteArray().size > TASK_LIMIT -> TaskLack.Shorter
        talk && (agent.isEmpty() || conversation.isEmpty()) -> TaskLack.Conversation
        !talk && project.isEmpty() -> TaskLack.Project
        kind == "weekly" && days == 0 -> TaskLack.Day
        else -> null
    }

    /** `tasks add`: everything the form says, as the window sends it. */
    fun add(): List<String> = buildList {
        addAll(listOf("tasks", "add", kept, "--words", words, "--when", line()))
        if (talk) addAll(listOf("--conversation", agent, conversation))
        else {
            addAll(listOf("--project", project))
            if (branch.isNotBlank()) addAll(listOf("--branch", branch.trim()))
            addAll(listOf("--profile", profile))
            if (model.isNotEmpty()) {
                addAll(listOf("--model", model))
                if (effort.isNotEmpty()) addAll(listOf("--effort", effort))
            }
            addAll(listOf("--may", may))
        }
        addAll(listOf("--limit", limit.toString(), "--overlap", overlap))
        if (check.isBlank()) add("--no-check") else addAll(listOf("--check", check.trim()))
        add(if (catchUp) "--catch-up" else "--no-catch-up")
    }

    /** `tasks edit` of task [id]: only what changed since [seen], the task as the form was opened on it, with [stamp], what
     * the computer said of it then, first, so that a change made elsewhere meanwhile is refused and not written over. Its files
     * stay as they are. */
    fun edit(id: String, stamp: String, seen: TaskFields): List<String> = buildList {
        addAll(listOf("tasks", "edit", id))
        if (stamp.isNotEmpty()) addAll(listOf("--edited", stamp))
        if (kept != seen.kept) addAll(listOf("--name", kept))
        if (words != seen.words) addAll(listOf("--words", words))
        if (line() != seen.line()) addAll(listOf("--when", line()))
        if (talk) {
            // In a conversation it runs with what that conversation has: the computer takes its profile and leaves the rest.
            if (!seen.talk || agent != seen.agent || conversation != seen.conversation) addAll(listOf("--conversation", agent, conversation))
        } else {
            if (seen.talk || project != seen.project) addAll(listOf("--project", project))
            // A project changed alone keeps the branch the task had; one from a conversation had none.
            val kept = if (seen.talk) "" else seen.branch.trim()
            if (branch.trim() != kept) addAll(listOf("--branch", branch.trim()))
            if (profile != seen.profile) addAll(listOf("--profile", profile))
            if (model != seen.model) addAll(listOf("--model", model))
            if (effort != seen.effort) addAll(listOf("--effort", effort))
            if (may != seen.may) addAll(listOf("--may", may))
        }
        if (check.trim() != seen.check.trim()) {
            if (check.isBlank()) add("--no-check") else addAll(listOf("--check", check.trim()))
        }
        if (limit != seen.limit) addAll(listOf("--limit", limit.toString()))
        if (overlap != seen.overlap) addAll(listOf("--overlap", overlap))
        if (catchUp != seen.catchUp) add(if (catchUp) "--catch-up" else "--no-catch-up")
    }

    /** Anything to send since [seen]. */
    fun changedSince(seen: TaskFields) = edit("", "", seen).size > 3

    /** What the person changed since [before], laid over [now], the task as it is after a change made elsewhere: what they
     * wrote and chose stays, and the rest is as the computer has it now. */
    fun over(before: TaskFields, now: TaskFields): TaskFields {
        var out = now
        if (kept != before.kept) out = out.copy(name = name)
        if (words != before.words) out = out.copy(words = words)
        if (line() != before.line()) out = out.copy(kind = kind, date = date, at = at, every = every, hours = hours, days = days, day = day, cron = cron)
        if (talk != before.talk || project != before.project || branch.trim() != before.branch.trim() || agent != before.agent ||
            conversation != before.conversation) out = out.copy(talk = talk, project = project, branch = branch, agent = agent,
            conversation = conversation, title = title)
        if (profile != before.profile || model != before.model || effort != before.effort) out = out.copy(profile = profile, model = model, effort = effort)
        if (may != before.may) out = out.copy(may = may)
        if (check.trim() != before.check.trim()) out = out.copy(check = check)
        if (limit != before.limit) out = out.copy(limit = limit)
        if (overlap != before.overlap) out = out.copy(overlap = overlap)
        if (catchUp != before.catchUp) out = out.copy(catchUp = catchUp)
        return out
    }

    /** The form as a phone keeps it until it has gone. */
    fun json(): JSONObject = JSONObject().put("name", name).put("words", words).put("talk", talk).put("project", project).put("branch", branch).put("agent", agent)
        .put("conversation", conversation).put("title", title).put("profile", profile).put("model", model).put("effort", effort).put("may", may).put("kind", kind)
        .put("date", date).put("at", at).put("every", every).put("hours", hours).put("days", days).put("day", day).put("cron", cron).put("check", check)
        .put("limit", limit).put("overlap", overlap).put("catchUp", catchUp)

    companion object {
        /** As many characters of a name the computer keeps. */
        private const val NAME = 100
        val KINDS = listOf("once", "every", "daily", "weekdays", "weekly", "monthly", "cron")
        val DAY_WORDS = listOf("sun", "mon", "tue", "wed", "thu", "fri", "sat")
        /** What may be chosen, from the least to the most. */
        val MAYS = listOf("plan", "ask", "edits", "auto", "full")
        val OVERLAPS = listOf("skip", "queue", "stop")
        /** The limits the window's form offers, in minutes; 0 is none. */
        val LIMITS = listOf(0, 10, 30, 60, 120, 240, 480, 1440)

        fun restored(row: JSONObject): TaskFields {
            val plain = TaskFields()
            return TaskFields(row.optString("name"), row.optString("words"), row.optBoolean("talk"), row.optString("project"), row.optString("branch"),
                row.optString("agent"), row.optString("conversation"), row.optString("title"), row.optString("profile", plain.profile), row.optString("model"),
                row.optString("effort"), row.optString("may", plain.may), row.optString("kind", plain.kind), row.optString("date"), row.optString("at", plain.at),
                row.optInt("every", plain.every), row.optBoolean("hours", plain.hours), row.optInt("days", plain.days), row.optInt("day", plain.day),
                row.optString("cron", plain.cron), row.optString("check"), row.optInt("limit", plain.limit), row.optString("overlap", plain.overlap),
                row.optBoolean("catchUp"))
        }

        /** The form of a task as its computer told it (`tasks list`); [today] where it runs other than once. */
        fun of(task: JSONObject, today: String): TaskFields {
            val place = task.optJSONObject("place") ?: JSONObject()
            val shape = task.optJSONObject("shape") ?: JSONObject()
            val talk = place.text("kind") == "conversation"
            val every = shape.text("every", 12)
            val count = every.dropLast(1).toIntOrNull()?.takeIf { it in 0..999_999 }
            val plain = TaskFields()
            return TaskFields(
                name = task.text("name", 200), words = task.text("words", 20_000), talk = talk,
                project = if (talk) "" else place.text("folder", 4096), branch = if (talk) "" else place.text("branch", 300),
                agent = if (talk) place.text("agent", 32) else "", conversation = if (talk) place.text("id", 512) else "",
                title = if (talk) place.text("title", 200) else "",
                profile = task.text("profile", 256), model = task.text("model", 200), effort = task.text("effort", 40),
                may = task.text("may", 8).takeIf { it in MAYS } ?: "ask",
                kind = shape.text("kind", 12).takeIf { it in KINDS } ?: "daily",
                date = shape.text("date", 10).ifEmpty { today }, at = shape.text("at", 5).ifEmpty { plain.at },
                every = count ?: plain.every, hours = count == null || every.endsWith('h'),
                days = (shape.opt("days") as? Number)?.toInt()?.and(0x7f) ?: plain.days,
                day = (shape.opt("day") as? Number)?.toInt()?.coerceIn(1, 31) ?: plain.day,
                cron = shape.text("cron", 200).ifEmpty { plain.cron },
                check = task.text("check", 2000),
                limit = (task.opt("limit") as? Number)?.toInt()?.takeIf { it in 0..1440 } ?: plain.limit,
                overlap = task.text("overlap", 8).takeIf { it in OVERLAPS } ?: plain.overlap,
                catchUp = task.opt("catchUp") == true,
            )
        }
    }
}

/** Why a task that may do [may] cannot run with [profile] as it is set up, as the window's form says it under the choices
 * (`tasks::barred_by`): an argument of its chat Moonship cannot vouch for, or a variable that may let it do more. None for
 * Full Access. Read again by the computer at each run; this is what the form says before. */
internal fun taskBarred(profile: AgentProfile, may: String): String? {
    if (may == "full") return null
    val task = when (may) {
        "plan" -> "a task that only plans"
        "ask" -> "a task that asks first"
        "edits" -> "a task that only accepts edits"
        else -> "a task on Auto"
    }
    val program = AgentProgram.named(profile.agent) ?: return null
    val words = argumentWords(profile.arguments)
    val what = if (words == null) "arguments it cannot read" else unvouched(program, chatWords(program, words))
    if (what != null) return "This profile starts its agent with $what, which Moonship cannot vouch for in $task: choose Full Access or another profile."
    val wide = profile.variables.filter(::wideningVariable)
    return if (wide.isEmpty()) null
        else "This profile gives its agent ${wide.joinToString(", ")}, which Moonship cannot vouch for in $task: choose Full Access or another profile."
}

/** A line of arguments in words, as the computer's settings split one (`settings::words`): spaces between them, quotes and a
 * backslash as a shell reads them; none where a quote is left open. A `~` stays as written. */
internal fun argumentWords(line: String): List<String>? {
    val words = mutableListOf<String>()
    var word: StringBuilder? = null
    fun open(): StringBuilder = word ?: StringBuilder().also { word = it }
    var at = 0
    while (at < line.length) {
        when (val c = line[at++]) {
            ' ', '\t' -> {
                word?.let { words += it.toString() }
                word = null
            }
            '\'' -> {
                val into = open()
                while (true) {
                    if (at >= line.length) return null
                    val next = line[at++]
                    if (next == '\'') break
                    into.append(next)
                }
            }
            '"' -> {
                val into = open()
                while (true) {
                    if (at >= line.length) return null
                    when (val next = line[at++]) {
                        '"' -> break
                        '\\' -> {
                            if (at >= line.length) return null
                            val escaped = line[at++]
                            if (escaped == '$' || escaped == '`' || escaped == '"' || escaped == '\\') into.append(escaped) else into.append('\\').append(escaped)
                        }
                        else -> into.append(next)
                    }
                }
            }
            '\\' -> {
                if (at >= line.length) return null
                open().append(line[at++])
            }
            else -> open().append(c)
        }
    }
    word?.let { words += it.toString() }
    return words
}

private val CLAUDE_OWN = setOf(
    "-p", "--print", "--input-format", "--output-format", "--json-schema", "--verbose", "--include-partial-messages",
    "--replay-user-messages", "--permission-prompt-tool", "--permission-mode", "--thinking-display", "--resume", "-r",
    "--continue", "-c", "--session-id", "--fork-session", "--no-session-persistence", "--model", "--effort", "--from-pr",
    "--teleport", "--remote", "--help", "-h", "--version", "-v",
)
private val PI_OWN = setOf(
    "--mode", "--print", "-p", "--continue", "-c", "--resume", "-r", "--session", "--session-id", "--fork", "--no-session",
    "--model", "--provider", "--thinking", "--export", "--list-models", "--help", "-h", "--version", "-v", "--name", "-n",
)

/** Of the words a profile adds, those its chat passes on (`profiles::chat_words`): Claude Code and Pi take every option
 * with what follows it but those the chat sets itself; Codex's, Antigravity's and OpenCode's chats take none. */
internal fun chatWords(agent: AgentProgram, words: List<String>): List<String> {
    val own = when (agent) {
        AgentProgram.Claude -> CLAUDE_OWN
        AgentProgram.Pi -> PI_OWN
        else -> return emptyList()
    }
    val kept = mutableListOf<String>()
    var keep = false
    for (word in words.takeWhile { it != "--" }) {
        if (word.startsWith('-')) keep = word.substringBefore('=') !in own
        if (keep) kept += word
    }
    return kept
}

private enum class Takes { None, One, All, Maybe }

private val CLAUDE_KNOWN = mapOf(
    "--model" to Takes.One, "--fallback-model" to Takes.One, "--append-system-prompt" to Takes.One, "--system-prompt" to Takes.One,
    "--append-system-prompt-file" to Takes.One, "--system-prompt-file" to Takes.One, "--disallowedTools" to Takes.All,
    "--disallowed-tools" to Takes.All, "--max-turns" to Takes.One, "--max-budget-usd" to Takes.One,
    "--strict-mcp-config" to Takes.None, "--verbose" to Takes.None, "--debug" to Takes.Maybe, "--effort" to Takes.One,
)

/** Of the words its chat starts an agent with, the first not known to leave what it may do as its mode says. */
private fun unvouched(agent: AgentProgram, words: List<String>): String? {
    val known = if (agent == AgentProgram.Claude) CLAUDE_KNOWN else emptyMap()
    var at = 0
    while (at < words.size) {
        val word = words[at++]
        val takes = known[word.substringBefore('=')]?.takeIf { word.startsWith("--") } ?: return word.take(60)
        fun option(next: String) = next.startsWith('-')
        when {
            '=' in word || takes == Takes.None -> {}
            takes == Takes.One -> at++
            takes == Takes.Maybe -> if (at < words.size && !option(words[at])) at++
            else -> while (at < words.size && !option(words[at])) at++
        }
    }
    return null
}

private val WIDENING = listOf("PERMISSION", "DANGEROUS", "SKIP", "BYPASS", "YOLO", "ALLOW", "SANDBOX", "APPROVAL", "TRUST", "SETTINGS",
    "MCP", "PLUGIN", "ADD_DIR", "DIRECTORIES")

/** A variable that may let its agent do more, by its name alone. */
internal fun wideningVariable(name: String): Boolean {
    val upper = buildString { for (c in name) append(if (c in 'a'..'z') c - 32 else c) }
    return WIDENING.any { it in upper }
}

private val RUN_MOMENT = Regex("""(Today|Tomorrow|Yesterday|On (.+)) at (\d{1,2}):(\d{2})(?: \(.*\))?""")
private val ENGLISH_DAYS = listOf("Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday")
private val ENGLISH_MONTHS = listOf("January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
    "November", "December")

/** When a run the computer told in its words comes ("Tomorrow at 09:00 (in 17 hours)", "On Monday 22 December at 09:00"), in
 * seconds since 1970, read on its clock [zone] seconds from UTC at [now], so that the phone can say it in its own language;
 * none where the words are of no such shape. */
internal fun runAt(words: String, zone: Int, now: Long): Long? {
    val found = RUN_MOMENT.matchEntire(words) ?: return null
    val offset = java.time.ZoneOffset.ofTotalSeconds(zone.coerceIn(-18 * 3600, 18 * 3600))
    val today = java.time.LocalDateTime.ofEpochSecond(now.coerceIn(0, 1L shl 40), 0, offset).toLocalDate()
    val hour = found.groupValues[3].toInt()
    val minute = found.groupValues[4].toInt()
    if (hour > 23 || minute > 59) return null
    val date = when (found.groupValues[1]) {
        "Today" -> today
        "Tomorrow" -> today.plusDays(1)
        "Yesterday" -> today.minusDays(1)
        else -> dayOf(found.groupValues[2], today) ?: return null
    }
    return date.atTime(hour, minute).toEpochSecond(offset)
}

/** "Monday" within the week to come, "Monday 22 December" of this year, "22 December 2027". */
private fun dayOf(words: String, today: java.time.LocalDate): java.time.LocalDate? {
    val parts = words.split(' ')
    fun date(year: Int, month: String, day: String): java.time.LocalDate? {
        val m = ENGLISH_MONTHS.indexOf(month) + 1
        val d = day.toIntOrNull() ?: return null
        if (m == 0) return null
        return try { java.time.LocalDate.of(year, m, d) } catch (_: java.time.DateTimeException) { null }
    }
    return when (parts.size) {
        1 -> {
            val weekday = ENGLISH_DAYS.indexOf(parts[0]).takeIf { it >= 0 } ?: return null
            (2L..6L).map { today.plusDays(it) }.firstOrNull { it.dayOfWeek.value % 7 == weekday }
        }
        3 -> if (parts[0] in ENGLISH_DAYS) date(today.year, parts[2], parts[1])
            else date(parts[2].toIntOrNull()?.takeIf { it in 1..9999 } ?: return null, parts[1], parts[0])
        else -> null
    }
}
