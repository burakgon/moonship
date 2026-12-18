package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.ModelCatalog
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

/** The app's words by their resource, filled in: `context.getString` on the phone, the XML of `res/values` in a test. */
internal typealias Words = (Int, Array<out Any>) -> String

/** The inks a plan's reading is said in. */
internal enum class PlanInk { Second, Waiting, Failed, Third }

/** A plan's reading in words: at the end of a profile's row, and window by window on its options. */
internal object PlanWords {
    /** "Week", "Fable week", "5 hours", "Month", or another kind's scope, else "Plan". */
    fun name(window: PlanWindow, words: Words): String {
        val scope = window.scope
        fun say(alone: Int, of: Int) = if (scope.isEmpty()) words(alone, emptyArray()) else words(of, arrayOf(scope))
        return when (window.kind) {
            PlanWindow.Kind.Week -> say(R.string.plan_week, R.string.plan_week_of)
            PlanWindow.Kind.FiveHours -> say(R.string.plan_five_hours, R.string.plan_five_hours_of)
            PlanWindow.Kind.Month -> say(R.string.plan_month, R.string.plan_month_of)
            PlanWindow.Kind.Other -> scope.ifEmpty { words(R.string.plan_other, emptyArray()) }
        }
    }

    /** 25 or more left: the second ink; less, the waiting ink; nothing left, the failed ink. */
    fun ink(window: PlanWindow) = when {
        window.usedUp -> PlanInk.Failed
        window.left < 25 -> PlanInk.Waiting
        else -> PlanInk.Second
    }

    /** What a profile's row says of its plan: nothing where there is no reading, or one with another problem than being
     * signed out. */
    fun row(reading: PlanReading?, words: Words): Pair<String, PlanInk>? {
        if (reading == null) return null
        if (reading.problem == PlanReading.Problem.SignedOut) return words(R.string.plan_signed_out, emptyArray()) to PlanInk.Third
        val window = reading.shown ?: return null
        return words(window, words)
    }

    /** A window in the row's words: "Week 24% left", "Week used up". */
    fun words(window: PlanWindow, words: Words): Pair<String, PlanInk> {
        val name = name(window, words)
        if (window.usedUp) return words(R.string.plan_used_up, arrayOf(name)) to PlanInk.Failed
        return words(R.string.plan_left, arrayOf<Any>(name, window.left)) to ink(window)
    }

    /** The end of a window's line on the options: what is left, and when it starts anew where the computer names that. */
    fun left(window: PlanWindow, words: Words, resets: (Long) -> String): String {
        val time = window.resets?.let(resets)
        return when {
            window.usedUp && time == null -> words(R.string.plan_gone, emptyArray())
            window.usedUp -> words(R.string.plan_gone_resets, arrayOf(time!!))
            time == null -> words(R.string.plan_left_alone, arrayOf<Any>(window.left))
            else -> words(R.string.plan_left_resets, arrayOf<Any>(window.left, time))
        }
    }
}

/** When a window starts anew, in the phone's zone and words: today's as the time alone, this week's with its day, a later one
 * as its date. In Turkish with the ending the time or the month is read with, `Cmt 00:00'da`, where [ending]: a limit's row
 * says the time alone. */
internal object ResetWords {
    fun at(seconds: Long, nowMillis: Long, zone: TimeZone, locale: Locale, hours24: Boolean, ending: Boolean = true): String {
        val turkish = locale.language == "tr"
        val then = Calendar.getInstance(zone, locale).apply { timeInMillis = seconds * 1000 }
        val today = Calendar.getInstance(zone, locale).apply { timeInMillis = nowMillis }
        fun day(calendar: Calendar) = TimeUnit.MILLISECONDS.toDays(
            calendar.timeInMillis + calendar.get(Calendar.ZONE_OFFSET) + calendar.get(Calendar.DST_OFFSET))
        val days = day(then) - day(today)
        val time = if (hours24) "HH:mm" else "h:mm a"
        val pattern = when {
            days <= 0 -> time
            days <= 6 -> "EEE $time"
            turkish -> "d MMMM"
            else -> "d MMM"
        }
        val words = SimpleDateFormat(pattern, locale).apply { timeZone = zone }.format(Date(seconds * 1000))
        if (!turkish || !ending) return words
        val end = if (days > 6) MONTHS[then.get(Calendar.MONTH)]
            else read(then.get(Calendar.MINUTE).takeIf { it != 0 } ?: then.get(Calendar.HOUR_OF_DAY))
        return "$words'$end"
    }

    private val MONTHS = listOf("ta", "ta", "ta", "da", "ta", "da", "da", "ta", "de", "de", "da", "ta")

    /** The locative ending of a number as it is read, 0 to 59. */
    private fun read(number: Int): String {
        val units = listOf("", "de", "de", "te", "te", "te", "da", "de", "de", "da")
        val tens = listOf("da", "da", "de", "da", "ta", "de")
        return if (number % 10 != 0) units[number % 10] else tens[minOf(number / 10, 5)]
    }
}

/** The efforts as the window's card names them. */
internal fun effortName(level: String) = if (level == "xhigh") "XHigh" else level.replaceFirstChar { it.uppercase() }

/** What a start of an agent sends its computer: the words of `open`. */
internal object AgentStarts {
    /** The word a profile is started with: `chat:antigravity@work` as a chat, else `agent:agy@work`. */
    fun program(profile: AgentProfile, chat: Boolean): String {
        if (!chat) return "agent:" + profile.id
        val slug = profile.slug
        return "chat:" + profile.program.chatName + if (slug.isEmpty()) "" else "@$slug"
    }

    /** A press on a profile's row: as set up, a chat where the control says so and that agent can be one there. */
    fun press(profile: AgentProfile, chat: Boolean, canChat: Boolean) = listOf(program(profile, chat && canChat))

    /** An agent of a computer of before profiles, started as it always was. */
    fun earlier(agent: AgentProgram, chat: Boolean, canChat: Boolean) = listOf(if (chat && canChat) agent.chat else agent.command)

    /** The model and effort the options begin at: the profile's own; an effort without a model is forgotten where the agent
     * has models. */
    fun own(profile: AgentProfile, models: Boolean) = ModelPick(profile.model, if (profile.model.isEmpty() && models) "" else profile.effort)

    /** What a start says of the model and effort: nothing where the person changed neither; both, or the model alone where
     * the effort is Default; the effort alone only for an agent without models; and back to the agent's own choice
     * (`--model ""`) where the profile names a model. */
    fun choice(profile: AgentProfile, chosen: ModelPick, models: Boolean): List<String> = when {
        chosen == own(profile, models) -> emptyList()
        chosen.id.isNotEmpty() -> listOf("--model", chosen.id) + if (chosen.effort.isEmpty()) emptyList() else listOf("--effort", chosen.effort)
        profile.model.isNotEmpty() -> listOf("--model", "")
        !models && chosen.effort.isNotEmpty() -> listOf("--effort", chosen.effort)
        else -> emptyList()
    }

    /** A chat with another agent than Claude Code takes no arguments. */
    fun takesArguments(profile: AgentProfile, chat: Boolean) = !chat || profile.program == AgentProgram.Claude

    /** Start from the options: the profile, what was changed of the model and effort, and the arguments as typed. */
    fun options(profile: AgentProfile, chat: Boolean, chosen: ModelPick, models: Boolean, arguments: String): List<String> {
        val line = arguments.trim()
        return listOf(program(profile, chat)) + choice(profile, chosen, models) +
            if (line.isEmpty() || !takesArguments(profile, chat)) emptyList() else listOf("--arguments", line)
    }

    /** The model, and the effort that goes with it, once the person chose [id]: the effort chosen where that model has it,
     * else Default. Antigravity names each level of a model as a model of its own, so one level is always said there: the
     * model's own, else its first (as the window's options do). */
    fun pick(models: List<AgentModel>, chosen: ModelPick, id: String, agent: AgentProgram? = null): ModelPick {
        val model = models.firstOrNull { it.id == id } ?: return ModelPick(id)
        if (agent != AgentProgram.Antigravity || model.efforts.isEmpty() || chosen.effort in model.efforts)
            return ModelPick(id, chosen.effort).validate(models)
        return ModelPick(id, model.standard.takeIf { it in model.efforts } ?: model.efforts.first())
    }

    /** Whether the Effort menu begins with Default: not for a model of Antigravity's that has levels. */
    fun effortDefault(agent: AgentProgram, model: AgentModel?) = agent != AgentProgram.Antigravity || model?.efforts.isNullOrEmpty()

    /** What a profile starts with, `Haiku 5.5 · Low`: the model's id as it is until [models] names it, so that nothing
     * changes place when that list comes; nothing where it names no model. */
    fun startsWith(profile: AgentProfile, models: List<AgentModel>?): String {
        if (profile.model.isEmpty()) return ""
        val model = models?.firstOrNull { it.id == profile.model }?.title ?: profile.model
        return (listOf(model) + listOfNotNull(profile.effort.takeIf { it.isNotEmpty() }?.let(::effortName))).joinToString(" · ")
    }

    /** Whether a profile's row has a second line: where its plan is asked, or it names a model. */
    fun secondLine(profile: AgentProfile) = profile.program in PLANNED || profile.model.isNotEmpty()
}

/** The profiles "+" offers: of the agents installed there, in the computer's order; none from a computer of before them. */
internal val Computer.agentProfiles: List<AgentProfile>? get() = if (profile.isBridge) projects.listing.profiles else null

/** Whether an agent can be a chat on this computer. */
internal fun Computer.canChat(program: AgentProgram) = program.chatName in projects.listing.chatAgents

/** The agents of a computer of before profiles, as today's "+" had them. */
internal val Computer.installedAgents: List<AgentProgram>
    get() = (projects.listing.agents + projects.listing.taskAgents).ifEmpty { programs }.distinct().mapNotNull(AgentProgram::named)

/** Whether "+" may start an agent there as a chat at all. */
internal val Computer.chatsFromPlus: Boolean
    get() = agentProfiles?.any { canChat(it.program) } ?: installedAgents.any(::canChat)

/** Asks the computer's profiles anew: a file changed by hand is seen. Nothing where it is a computer of before them. */
internal suspend fun Computer.readProfiles() {
    if (agentProfiles == null) return
    val text = said(Request.profiles()) ?: return
    AgentProfile.answer(text)?.let(projects::profilesRead)
}

/** Asks what the plan of each profile has left, once for profiles that are one reading, each on a channel of its own:
 * [fresh], or a reading of the last five minutes. Ends when the last is answered. Pi and OpenCode are told at once that they
 * tell none. Asked only while the computer is connected. */
internal suspend fun Computer.readPlans(fresh: Boolean = false) = coroutineScope {
    if (!interactive) return@coroutineScope
    for (id in agentProfiles.orEmpty().map { it.usageOf }.distinct()) launch { readPlan(id, fresh) }
}

/** The plan of one reading, by the id of its first profile. While it is asked, [Computer.askingPlans] holds it; a reading
 * that cannot be had leaves the last one standing. */
internal suspend fun Computer.readPlan(id: String, fresh: Boolean = false) {
    if (!fresh && askingPlans.containsKey(id)) return
    askingPlans[id] = (askingPlans[id] ?: 0) + 1
    try {
        val reading = said(Request.usage(id, fresh))?.let(PlanReading::of) ?: return
        plans[id] = PlanReading.kept(plans[id], reading)
    } finally {
        val left = (askingPlans[id] ?: 1) - 1
        if (left > 0) askingPlans[id] = left else askingPlans.remove(id)
    }
}

/** What a profile's plan had left when last read: the reading it is one with. */
internal fun Computer.reading(profile: AgentProfile) = plans[profile.usageOf]

/** What a profile's row shows of its plan now. */
internal fun Computer.planLeft(profile: AgentProfile, words: Words) =
    PlanLeft.of(reading(profile), profile.program, askingPlans.containsKey(profile.usageOf), words)

/** The computer's clock now, in seconds since 1970; this phone's where the computer has not told its own. */
internal val Computer.clockNow: Long get() = System.currentTimeMillis() / 1000 + (clockOffset ?: 0L)

private val PLANNED = setOf(AgentProgram.Claude, AgentProgram.Codex, AgentProgram.Antigravity)

/** The models of an agent, asked once a connection. */
internal suspend fun Computer.readModels(program: AgentProgram) {
    if (modelsOf != connectionId) {
        modelLists.clear()
        modelsOf = connectionId
    }
    if (program.command in modelLists) return
    val text = said(Request.models(program.command)) ?: return
    if (modelsOf == connectionId) modelLists[program.command] = ModelCatalog.parse(text).models
}

/** The words of a request answered with text; none where it failed, as an earlier computer's does. */
private suspend fun Computer.said(request: Request): String? = try {
    (request(request) as? Reply.Text)?.text
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (_: Exception) {
    null
}

/** What a profile starts with, as the models list calls them: nothing where it names no model, or until the list is here. */
internal fun Computer.startsWith(profile: AgentProfile) = AgentStarts.startsWith(profile, modelLists[profile.agent])

/** The title of each profile a Terminal was started through, where the Sidebar names one: as the list has it, else the
 * id's name part. */
internal fun profileTitles(named: Map<Int, String>, profiles: List<AgentProfile>?): Map<Int, String> = named.mapNotNull { (id, profile) ->
    val title = profiles?.firstOrNull { it.id == profile }?.title ?: profile.substringAfter('@', "")
    title.takeIf { it.isNotEmpty() }?.let { id to it }
}.toMap()
