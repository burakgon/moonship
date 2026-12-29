package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.ModelCatalog
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import com.bgnresearch.moonship.bridge.ProjectListing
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

/** The app's words by their resource, filled in: `context.getString` on the phone, the XML of `res/values` in a test. Of words that are
 * said by how many there are ("plurals") the first value is the number. */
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

/** How Moonship writes a time of day, as the window and the computer's own sentences do: 14:26, whatever hours the phone
 * itself is set to show, so that a screen has one clock (the list's row and the bell's entry beside it). */
internal const val CLOCK = "HH:mm"

/** A moment's time of day by [CLOCK], in [zone]: the phone's own unless another is named. */
internal fun timeOfDay(millis: Long, zone: TimeZone = TimeZone.getDefault()): String =
    SimpleDateFormat(CLOCK, Locale.ROOT).apply { timeZone = zone }.format(Date(millis))

/** When a window starts anew, in the phone's zone and words: today's as the time alone, this week's with its day, a later one
 * as its date. In Turkish with the ending the time or the month is read with, `Cmt 00:00'da`, where [ending]: a limit's row
 * says the time alone. The time is by [CLOCK]. */
internal object ResetWords {
    fun at(seconds: Long, nowMillis: Long, zone: TimeZone, locale: Locale, ending: Boolean = true): String {
        val turkish = locale.language == "tr"
        val then = Calendar.getInstance(zone, locale).apply { timeInMillis = seconds * 1000 }
        val today = Calendar.getInstance(zone, locale).apply { timeInMillis = nowMillis }
        fun day(calendar: Calendar) = TimeUnit.MILLISECONDS.toDays(
            calendar.timeInMillis + calendar.get(Calendar.ZONE_OFFSET) + calendar.get(Calendar.DST_OFFSET))
        val days = day(then) - day(today)
        val time = CLOCK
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

    /** A press on a profile's row: as set up, a chat where this phone opens agents as chats and that one can be one there. */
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

    /** Start where it is asked first: the profile, and what was changed of the model and effort. Arguments are the
     * profile's: a start says none of its own (0.27). */
    fun options(profile: AgentProfile, chat: Boolean, chosen: ModelPick, models: Boolean): List<String> =
        listOf(program(profile, chat)) + choice(profile, chosen, models)

    /** The same where [instead] starts in the place of [profile], whose plan is used up. What was [chosen] of the model and effort goes along
     * where both are of one agent; and it is a chat where its own agent can be one. */
    fun options(profile: AgentProfile, instead: AgentProfile?, chat: Boolean, chosen: ModelPick?, canChat: (AgentProgram) -> Boolean,
        models: (AgentProfile) -> Boolean): List<String> {
        val starts = instead ?: profile
        val has = models(starts)
        return options(starts, chat && canChat(starts.program), chosen?.takeIf { starts.program == profile.program } ?: own(starts, has), has)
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
}

/** The model and effort a start of a profile can name, as 0.25's options offered them: Default first, then the agent's list
 * and a model it does not have; the efforts of the model chosen, with Default where the agent has one. */
internal class ProfileChoices(val profile: AgentProfile, private val list: List<AgentModel>?, private val default: String) {
    private val models get() = list.orEmpty()
    /** Whether the agent has models to choose: until its list is here, it is taken to have. */
    val hasModels get() = list?.isNotEmpty() ?: true
    /** No Model row for an agent with no models to choose and a profile that names none. */
    val showsModel get() = hasModels || profile.model.isNotEmpty()

    fun modelItems(chosen: ModelPick): List<MenuChoice> {
        val items = mutableListOf(MenuChoice("", default))
        items += models.map { MenuChoice(it.id, it.title) }
        for (id in listOf(profile.model, chosen.id)) if (id.isNotEmpty() && items.none { it.id == id }) items += MenuChoice(id, id)
        return items
    }

    fun effortItems(chosen: ModelPick): List<MenuChoice> {
        val model = models.firstOrNull { it.id == chosen.id }?.takeIf { it.efforts.isNotEmpty() } ?: return emptyList()
        val none = if (AgentStarts.effortDefault(profile.program, model)) listOf(MenuChoice("", default)) else emptyList()
        return none + model.efforts.map { MenuChoice(it, effortName(it)) }
    }

    fun modelValue(chosen: ModelPick) = if (chosen.id.isEmpty()) default else models.firstOrNull { it.id == chosen.id }?.title ?: chosen.id
    fun effortValue(chosen: ModelPick) = if (chosen.effort.isEmpty()) default else effortName(chosen.effort)

    /** Another model: the effort that goes with it by 0.25's rule. */
    fun choosing(id: String, chosen: ModelPick) = AgentStarts.pick(models, chosen, id, profile.program)
}

/** One choice of a menu: what it is, and what it says. */
internal data class MenuChoice(val id: String, val title: String,
    /** Why it cannot be chosen now. */
    val why: String? = null)

/** What a form opens with where nothing was chosen in it: the default agent of the project, else of the computer, else the first that is
 * offered; and so the default place. A computer of before tells no default: there it is what the project was last started with, where that
 * profile is still there, else what the computer last started at all; none where it does not say that either. */
internal data class LastStarted(
    /** A profile's id; "" for a Terminal only. */
    val profile: String? = null,
    /** Where its new work goes; from a computer of before, where the project's last new workspace was made. */
    val place: LastStart.Place? = null,
) {
    companion object {
        /** [root] is the project's folder. */
        fun of(listing: ProjectListing, root: String?): LastStarted {
            val profiles = listing.profiles ?: return LastStarted()
            val own = root?.let { listing.workspaces.firstOrNull { row -> row.folder == it && row.lastStart != null }?.lastStart }
            val all = listing.lastStart
            val profile = if (all?.always != null) {
                val offered = profiles.filter { !it.hidden }
                listOfNotNull(own?.always, all.always).firstOrNull { id -> id.isEmpty() || offered.any { it.id == id } } ?: offered.firstOrNull()?.id
            } else listOfNotNull(own?.profile, all?.profile).firstOrNull { id -> id.isEmpty() || profiles.any { it.id == id } }
            return LastStarted(profile, if (all?.place == null) own?.place else own?.alwaysPlace ?: all.place)
        }
    }
}

/** What a start in [folder]'s project opens with, by what the computer tells of its defaults and its starts. */
internal fun Computer.lastStarted(folder: String?): LastStarted {
    val listing = projects.listing
    val root = folder?.let { listing.workspaces.firstOrNull { row -> row.folder == it }?.root ?: it }
    return LastStarted.of(listing, root)
}

/** The profiles "+" offers: of the agents installed there, in the computer's order; none from a computer of before them. */
internal val Computer.agentProfiles: List<AgentProfile>? get() = if (profile.isBridge) projects.listing.profiles else null

/** Whether an agent can be a chat on this computer. */
internal fun Computer.canChat(program: AgentProgram) = program.chatName in projects.listing.chatAgents

/** The agents of a computer of before profiles, as today's "+" had them. */
internal val Computer.installedAgents: List<AgentProgram>
    get() = (projects.listing.agents + projects.listing.taskAgents).ifEmpty { programs }.distinct().mapNotNull(AgentProgram::named)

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

/** Which account a chat answers with, "Claude Code · Work", and what is left of its plan, "5 hours 62% left · Week 40% left": in the two menus of a chat. The
 * agent as it is installed has no name, and says who is signed in, "Claude Code · kim@example.com" (0.55). */
internal data class ChatAccount(val profile: AgentProfile, val left: String?, /** Little is left of it. */ val low: Boolean, val who: String = "") {
    val title get() = if (profile.account.isEmpty() && who.isNotEmpty()) "${profile.title} · ${visibleText(who)}" else profile.title
}

internal fun Computer.accountOf(room: ChatRoom, words: Words): ChatAccount? {
    val id = ChatStart.account(sidebar.profiles[room.terminal], ChatStart.agent(facts[room.terminal], room.hello?.agent))
    val profile = agentProfiles?.firstOrNull { it.id == id } ?: return null
    val reading = reading(profile)
    val windows = reading?.windows.orEmpty()
    return ChatAccount(profile, if (reading?.problem != null || windows.isEmpty()) PlanWords.row(reading, words)?.first else windows.joinToString(" · ") { PlanWords.words(it, words).first },
        low = reading?.shown?.let { it.usedUp || it.left < 25 } == true, who = reading?.who.orEmpty())
}

/** What a profile's row shows of its plan now. */
internal fun Computer.planLeft(profile: AgentProfile, words: Words) =
    PlanLeft.of(reading(profile), profile.program, askingPlans.containsKey(profile.usageOf), words)

/** The computer's clock now, in seconds since 1970; this phone's where the computer has not told its own. */
internal val Computer.clockNow: Long get() = System.currentTimeMillis() / 1000 + (clockOffset ?: 0L)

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
internal suspend fun Computer.said(request: Request): String? = try {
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
