package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import java.util.Locale
import org.json.JSONObject

/** What ran in a finished turn and how it ended, as its computer read it off the turn's steps (`ran`): the words of the button under the answer, and the rows
 * of What Ran, which that button opens. A turn that tells nothing has none, as every turn of an older computer: that is not "No tests ran". Of a word this app
 * does not know it says less, never that something passed. */
internal class ChatRan private constructor(private val turn: ChatItem, private val ran: JSONObject, private val words: Words, private val locale: Locale) {
    /** The sign before what is said. Red and amber are on it alone: the words beside it keep the ink of any other. */
    enum class Sign {
        Passed, Failed,
        /** It says nothing of the files as they are now: they changed after it, or it met no test. */
        Before,
        Running,
        /** It did not come to an end, or never ran. */
        Unfinished,
        Unknown,
        Commands, Pictures, Recording,
        /** What a person allowed, and what they did not. */
        Allowed, Refused,
    }

    private fun say(id: Int, vararg values: Any) = words(id, values)

    /** What it speaks of, as a sentence begins with it. */
    private val subject = when (ran.word("about")) {
        "tests" -> R.string.ran_tests
        "build" -> R.string.ran_build
        "types" -> R.string.ran_types
        "lint" -> R.string.ran_lint
        "format" -> R.string.ran_format
        "checks" -> R.string.ran_checks
        else -> null
    }?.let { say(it) }

    /** The same as a name alone, for what passed. */
    private val name = when (ran.word("about")) {
        "types" -> say(R.string.ran_types_short)
        "format" -> say(R.string.ran_format_short)
        else -> subject
    }

    /** What the button under the answer says. */
    data class Line(
        val sign: Sign, val words: String,
        /** Where there is no room for those. */
        val short: String = words,
        /** Something is wrong with it, or not known: whole, on a line of its own. */
        val alone: Boolean = false,
    )

    val line: Line = said() ?: Line(Sign.Commands, say(R.string.ran_title))

    /** None where a word of it is not known, or misses what it needs. */
    private fun said(): Line? {
        val n = ran.count("n")
        val tests = ran.word("about") == "tests"
        return when (ran.word("line")) {
            "failed" -> {
                val of = ran.count("of")
                if (subject == null) null
                else alone(Sign.Failed, if (tests && n != null && of != null) say(R.string.ran_failed_of, outOf(n), of) else say(R.string.ran_failed, subject))
            }
            "stale" -> when (ran.word("was")) {
                "failed" -> R.string.ran_failed_before
                "passed" -> R.string.ran_passed_before
                else -> null
            }?.let { was -> subject?.let { alone(Sign.Before, say(was, it)) } }
            "running" -> subject?.let { Line(Sign.Running, say(R.string.ran_running, it), say(R.string.ran_running_short, it)) }
            "then" -> ran.plain("then")?.let { then -> subject?.let { alone(Sign.Before, say(R.string.ran_then, it, then)) } }
            "none" -> Line(Sign.Before, say(R.string.ran_none), say(R.string.ran_none_short))
            "unfinished" -> subject?.let { alone(Sign.Unfinished, say(R.string.ran_unfinished, it)) }
            "unknown" -> subject?.let { alone(Sign.Unknown, say(R.string.ran_unknown, it)) }
            "passed" -> when {
                subject == null || name == null -> null
                tests && n != null -> Line(Sign.Passed, say(R.plurals.ran_passed_tests, n), say(R.plurals.ran_passed_tests_short, n))
                else -> Line(Sign.Passed, say(R.string.ran_passed, subject), name)
            }
            "untested" -> Line(Sign.Unfinished, say(R.string.ran_untested), say(R.string.ran_untested_short))
            "commands" -> n?.let { Line(Sign.Commands, say(R.plurals.ran_commands_ran, it), say(R.plurals.ran_commands, it)) }
            "pictures" -> seen()
            "answers" -> answered()
            else -> null
        }
    }

    private fun alone(sign: Sign, words: String) = Line(sign, words, alone = true)

    /** "3 pictures, 1 recording"; short, the first of them. */
    private fun seen(): Line? {
        val all = listOf(R.plurals.ran_pictures to (ran.count("pictures") ?: 0), R.plurals.ran_recordings to ran.optJSONArray("clips").objects().size)
            .filter { it.second > 0 }.map { (id, n) -> say(id, n) }
        return if (all.isEmpty()) null else Line(Sign.Pictures, all.joinToString(", "), all.first())
    }

    private fun answered(): Line? {
        val yes = ran.count("allowed") ?: 0
        val no = ran.count("refused") ?: 0
        return Line(Sign.Allowed, when {
            yes > 0 && no > 0 -> say(R.string.ran_allowed_and_not, yes, no)
            yes > 0 -> say(R.string.ran_allowed, yes)
            no > 0 -> say(R.string.ran_not_allowed, no)
            else -> return null
        })
    }

    /** A run of tests, a build or a check, and how it ended. */
    data class Run(
        /** Its step and its command: one step may hold several. */
        val id: String,
        val step: String,
        /** Its command; of one in one of several repositories without the `cd` that leads there. */
        val what: String,
        val sign: Sign,
        /** "96 passed · 8 s". */
        val ended: String,
        /** Since when it runs, by its computer's clock, where it still does. */
        val began: Long?,
        /** What more there is to know of it, in sentences. */
        val more: String,
        /** The command as it was typed. */
        val typed: String = what,
        /** The repository it was in, where the work has several. */
        val place: Place? = null,
    ) {
        /** "in web", in Turkish "web"; and as it stands [after] the command, in Turkish "· web". */
        data class Place(val words: String, val after: String)

        /** How it ended, or for how long it runs by [now], in milliseconds of its computer's clock; nothing from a beginning that is not believable. */
        fun ended(now: Long, words: Words): String {
            val time = began?.let { now - it }?.takeIf { it in 0 until 24 * 3_600_000L }?.let { lasted(it, words) }
            return if (time == null) ended else "$ended · $time"
        }
    }

    val runs: List<Run> by lazy(LazyThreadSafetyMode.NONE) {
        val same = HashMap<String, Int>()
        ran.optJSONArray("runs").objects().map { told ->
            val id = told.word("step").orEmpty() + " " + told.word("what").orEmpty()
            val again = same.merge(id, 1, Int::plus)
            run(told, if (again == 1) id else "$id $again")
        }
    }

    private fun run(told: JSONObject, id: String): Run {
        val how = told.word("how")
        val stale = told.opt("stale") == true
        val passed = told.count("passed")
        val (sign, ended) = when (how) {
            "passed" -> {
                val skipped = told.count("skipped") ?: 0
                (if (stale || told.word("then") != null) Sign.Before else Sign.Passed) to when {
                    passed == null -> say(R.string.ran_end_passed)
                    skipped > 0 -> say(R.string.ran_end_skipped, passed, skipped)
                    else -> say(R.string.ran_end_passed_some, passed)
                }
            }
            "failed" -> {
                val failed = told.count("failed") ?: 0
                val exit = (told.opt("exit") as? Number)?.toLong() ?: 0
                (if (stale) Sign.Before else Sign.Failed) to when {
                    failed > 0 && passed != null -> say(R.string.ran_end_failed_of, failed, passed)
                    failed > 0 -> say(R.string.ran_end_failed_some, failed)
                    exit != 0L -> say(R.string.chat_exit, exit)
                    else -> say(R.string.chat_failed)
                }
            }
            "none" -> Sign.Before to say(R.string.ran_none)
            "running" -> Sign.Running to say(R.string.ran_end_running)
            "unfinished" -> Sign.Unfinished to say(R.string.ran_end_unfinished)
            "refused" -> Sign.Unfinished to say(R.string.ran_end_refused)
            else -> Sign.Unknown to say(R.string.ran_end_unknown)
        }
        val time = told.number("ms")?.takeIf { how in setOf("passed", "failed", "none") }?.let { lasted(it, words) }
        val typed = told.plain("what").orEmpty()
        val run = Run(id, told.word("step").orEmpty(), typed, sign, if (time == null) ended else "$ended · $time",
            told.number("began").takeIf { sign == Sign.Running }, more(told, how))
        // Of one in none of several repositories nothing is told but how it was typed; and that stands where one is not told whole.
        val at = told.optJSONObject("at")
        val name = at?.plain("name")?.let(turn::short) ?: return run
        return run.copy(what = at.plain("what") ?: return run, place = Run.Place(say(R.string.ran_in, name), say(R.string.ran_in_after, name)))
    }

    /** What hides how a run ended, what came after it, which of several it was and whose. */
    private fun more(told: JSONObject, how: String?): String = buildList {
        when (told.word("why")) {
            "piped" -> add(told.plain("hid")?.let { say(R.string.ran_piped, through(it)) } ?: say(R.string.ran_piped_other))
            "joined" -> add(say(R.string.ran_joined))
            "untold" -> add(say(R.string.ran_untold))
        }
        if (told.opt("stale") == true) add(say(R.string.ran_stale))
        told.plain("then")?.let { add(say(R.string.ran_after, it)) }
        told.count("times")?.let { if (how == "passed" && it >= 2) add(say(R.string.ran_times, nth(it))) }
        if (told.word("in") != null) add(say(R.string.ran_inside))
    }.joinToString(" ")

    /** One of What Ran, from top to bottom. */
    sealed interface Row {
        val key: String

        /** Nothing tested what was changed. */
        data class Untested(val words: String) : Row { override val key get() = "untested" }
        data class Ran(val run: Run) : Row { override val key get() = "run-" + run.id }
        /** Those with no row of their own, and how many of them failed: they are in the turn. */
        data class Rest(override val key: String, val words: String, val failed: String? = null) : Row
        data class Pictures(val all: List<ChatPicture>) : Row { override val key get() = "pictures" }
        /** A recording on the computer: its name and how large it is, and where. */
        data class Clip(override val key: String, val words: String, val path: String) : Row
        /** [why] its agent had asked, where the card is here. */
        data class Answer(override val key: String, val sign: Sign, val words: String, val who: String?, val why: String? = null) : Row
        data class Note(override val key: String, val words: String) : Row
    }

    /** The rows. [items] are those of the conversation, for the pictures of the turn's steps and the cards that were answered; [me] is this phone as it signs an
     * answer, and [there] says where that is; [said] are an agent's fixed words in the phone's language, and [size] says how large a file is. */
    fun rows(items: List<ChatItem>, me: String, there: String, said: (String) -> String, size: (Long) -> String): List<Row> = buildList {
        if (ran.word("line") == "untested") add(Row.Untested(say(R.string.ran_no_tests)))
        runs.mapTo(this, Row::Ran)
        ran.count("more")?.let { if (it > 0) add(Row.Rest("more", say(R.string.ran_more, it))) }
        ran.count("others")?.let { others ->
            val failed = ran.count("othersFailed") ?: 0
            if (others > 0) add(Row.Rest("others", say(if (runs.isEmpty()) R.plurals.ran_commands else R.plurals.ran_others, others),
                if (failed > 0) say(R.string.ran_others_failed, outOf(failed)) else null))
        }
        if ((ran.count("pictures") ?: 0) > 0) {
            val all = items.filter { it.kind == "step" && it.turn == turn.id }.flatMap(ChatPicture::of)
            if (all.isNotEmpty()) add(Row.Pictures(all))
        }
        ran.optJSONArray("clips").objects().forEachIndexed { at, clip ->
            val path = clip.plain("path") ?: return@forEachIndexed
            val name = path.trimEnd('/').substringAfterLast('/').ifEmpty { path }
            add(Row.Clip("clip-$at", clip.number("bytes")?.let { name + " · " + size(it) } ?: name, path))
        }
        ran.optJSONArray("answers").objects().forEachIndexed { at, told ->
            val who = told.word("by")?.ifEmpty { null }?.let { if (it == me) say(R.string.chat_you, there) else it }
            val (sign, words) = answer(told, items, said)
            val why = items.firstOrNull { it.kind == "ask" && it.id == told.word("ask") }?.let { AskedFor.stays(it.json) }
            add(Row.Answer("answer-$at", sign, words, who, why?.let { visible(it.lines().joinToString("\n", transform = said), breaks = false) }))
        }
        when (turn.json.word("access")) {
            "auto" -> R.string.access_auto
            "full" -> R.string.access_full
            else -> null
        }?.let { add(Row.Note("access", say(R.string.ran_access, say(it)))) }
        if (ran.opt("unseen") == true) add(Row.Note("unseen", say(R.string.ran_unseen)))
    }

    /** What a person allowed or not. */
    private fun answer(told: JSONObject, items: List<ChatItem>, said: (String) -> String): Pair<Sign, String> {
        val what = told.plain("what").orEmpty()
        return when (told.word("said")) {
            "yes" -> Sign.Allowed to say(R.string.ran_yes, what)
            // The answer's own words say what it stands for.
            "always" -> Sign.Allowed to said(what)
            "no" -> {
                // One in words of its own, as "Never allow e.com", is said in them, where its card is here; the others in those of the conversation.
                val card = items.firstOrNull { it.kind == "ask" && it.id == told.word("ask") }
                val chosen = card?.json?.optJSONObject("answer")?.word("choice")
                val no = card?.objects("choices")?.firstOrNull { chosen != null && it.word("id") == chosen }
                val name = no?.plain("name")?.takeUnless { it.startsWith("Don’t Allow") }
                Sign.Refused to when {
                    name == null -> say(R.string.ran_no, what)
                    no.opt("standing") == true -> said(name)
                    else -> said(name) + ": " + what
                }
            }
            else -> Sign.Unknown to say(R.string.chat_answered) + " " + what
        }
    }

    private val turkish get() = locale.language == "tr"

    /** How many it was of more: "1", and in Turkish with the ending that says so, as the number is read: "1’i", "3’ü", "40’ı". */
    internal fun outOf(number: Int): String {
        val told = String.format(locale, "%,d", number)
        if (!turkish) return told
        return told + "’" + when {
            number == 0 -> "ı"
            number % 10 != 0 -> listOf("", "i", "si", "ü", "ü", "i", "sı", "si", "i", "u")[number % 10]
            number % 100 != 0 -> listOf("", "u", "si", "u", "ı", "si", "ı", "i", "i", "ı")[number / 10 % 10]
            number % 1_000 != 0 -> "ü"
            number % 1_000_000 != 0 -> "i"
            else -> "u"
        }
    }

    /** What an output went through, in Turkish with the ending that says so, as its name is read: "tail’den", "cat’ten". */
    internal fun through(name: String): String {
        val read = when (name) { "head" -> "hed"; "cat" -> "ket"; else -> name }
        return if (turkish) name + "’" + BranchWords.ending(read) else name
    }

    /** "3rd", in Turkish "3.". */
    internal fun nth(number: Int): String = "$number" + when {
        turkish -> "."
        number % 100 in 11..13 -> "th"
        else -> listOf("th", "st", "nd", "rd").getOrElse(number % 10) { "th" }
    }

    companion object {
        /** Whether a turn tells anything of what ran in it. */
        fun told(turn: ChatItem): Boolean = !turn.json.optJSONObject("ran")?.word("line").isNullOrEmpty()

        fun of(turn: ChatItem, words: Words, locale: Locale): ChatRan? =
            if (told(turn)) ChatRan(turn, turn.json.getJSONObject("ran"), words, locale) else null

        /** "1 m 12 s", "2 m", "48 s", which no line parts; none under a second. */
        private fun lasted(ms: Long, words: Words): String? {
            fun say(id: Int, vararg values: Any) = words(id, values).replace(' ', '\u00A0')
            val seconds = ms / 1_000
            val (minutes, rest) = (seconds / 60).toInt() to (seconds % 60).toInt()
            return when {
                seconds < 1 -> null
                minutes == 0 -> say(R.string.chat_seconds, rest)
                minutes >= 60 -> say(R.string.chat_hours, minutes / 60, minutes % 60)
                rest == 0 -> say(R.string.task_took_minutes, minutes)
                else -> say(R.string.chat_minutes, minutes, rest)
            }
        }

        private fun JSONObject.word(name: String): String? = opt(name) as? String

        /** A number that can be one of how many or how long. */
        private fun JSONObject.number(name: String): Long? =
            (opt(name) as? Number)?.toDouble()?.takeIf { it >= 0 && it < Long.MAX_VALUE.toDouble() }?.toLong()

        /** How many of something is told, where it is. */
        private fun JSONObject.count(name: String): Int? = number(name)?.takeIf { it <= Int.MAX_VALUE }?.toInt()

        /** A command, a name or a path as it was told, on one line and with nothing hidden in it; none where there is none. */
        private fun JSONObject.plain(name: String): String? = word(name)?.replace('\n', ' ')?.let { visible(it, breaks = false) }?.ifEmpty { null }
    }
}

/** What has to be open so that every command of [turn] is in sight: the turn, the folded lines of its work that hold one, and the sub-agents that ran some.
 * The rest stays as it is. */
internal fun commandsOf(turn: String, items: List<ChatItem>, opened: Map<String, Boolean>, shows: Shows): Set<String> {
    val steps = items.filter { it.kind == "step" }.associateBy { it.id }
    val open = linkedSetOf(turn)
    /** The lines of the turn's own that hold a command. */
    val tops = HashSet<String>()
    for (command in steps.values) if (command.turn == turn && command.json.optString("verb") == "run") {
        var top = command
        val inside = LinkedHashSet<String>()
        while (true) {
            val over = top.within?.let(steps::get)?.takeIf { inside.add(it.id) } ?: break
            top = over
        }
        open += inside
        tops += top.id
    }
    if (shows.said) tops.mapTo(open, ::stripKey)
    // The lines of a run first, and then those of sub-agents in it.
    else while (true) if (!open.addAll(chatRows(items, opened + open.associateWith { true }, working = false, shows).mapNotNull { it.folds(tops) })) break
    return open
}
