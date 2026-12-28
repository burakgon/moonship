package com.bgnresearch.moonship

import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.CarryLook
import com.bgnresearch.moonship.bridge.ChatCarried
import com.bgnresearch.moonship.bridge.ChatCarry
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.carryOrder
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.SwitchRow
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tells
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Where all of a conversation can go on. */
internal sealed interface CarryTo {
    val profile: AgentProfile?
    /** Another account of the same agent, on the same computer. */
    data class Account(override val profile: AgentProfile) : CarryTo
    /** Another computer, under an account there; without one that computer chooses. */
    data class Place(val computer: Computer, override val profile: AgentProfile?) : CarryTo
}

/** The question before it goes, with what is chosen in it. */
@Stable
internal class CarryQuestion(val to: CarryTo, /** Its plan stopped it here. */ val stopped: Boolean) {
    /** It is told to go on there at once. */
    var go by mutableStateOf(stopped && to is CarryTo.Account)
    /** The files that may hold a key go along. */
    var along by mutableStateOf(false)
    var look by mutableStateOf<CarryLook?>(null)
    /** Why it cannot be told what would go along. */
    var unread by mutableStateOf<String?>(null)
    val ready get() = to is CarryTo.Account || look?.let { it.why == null } == true
}

/** What the line over the field offers. */
internal enum class CarryAct(val words: Int, val tag: String) {
    Stay(R.string.carry_keep, "carry-stay"), NotNow(R.string.carry_not_now, "carry-not-now"), Again(R.string.kit_try_again, "carry-again"),
    Choose(R.string.carry_choose, "carry-choose"), Open(R.string.waits_open, "carry-open"),
}

/** What the line over the field says: [words] with the place's name, then what the computer [said], and with it how much of it is [sent]. */
internal class CarrySays(val words: Int, val to: String, val acts: List<CarryAct> = emptyList(), val said: String = "", val sent: Double? = null)

/** On its way comes first: one that went on once can go on elsewhere after that. */
internal fun carrySays(carry: ChatCarry?, carried: ChatCarried?): CarrySays? = when {
    carry != null && !carry.computer -> CarrySays(R.string.carry_soon_as, carry.to)
    carry?.failed != null -> CarrySays(R.string.carry_failed, carry.to, listOf(CarryAct.Stay, CarryAct.Again), carry.failed.orEmpty())
    carry != null -> when (carry.at) {
        "asked" -> CarrySays(R.string.carry_asked, carry.to, listOf(CarryAct.NotNow, CarryAct.Choose), carry.why)
        "waits" -> CarrySays(R.string.carry_waits, carry.to, listOf(CarryAct.Stay))
        "sends" -> CarrySays(if (carry.part == null) R.string.carry_packs else R.string.carry_sends, carry.to, listOf(CarryAct.Stay), sent = carry.part)
        // It is there, and cannot be called back.
        "opens" -> CarrySays(R.string.carry_soon_on, carry.to)
        else -> CarrySays(R.string.carry_packs, carry.to, listOf(CarryAct.Stay))
    }
    carried != null -> CarrySays(if (carried.computer) R.string.carried_on else R.string.carried_as, carried.to, listOf(CarryAct.Open), carried.said)
    else -> null
}

/** Whether all of it can go on elsewhere at all. */
internal val ChatRoom.carries: Boolean get() = state?.can?.let { "account" in it || "computer" in it } == true
private val ChatRoom.onItsWay: Boolean get() = state?.carry?.let { it.failed == null && it.at != "asked" } == true

/** Whether all of it can go on under [profile]: another account of the same agent. */
internal fun ChatRoom.carriesTo(profile: AgentProfile): Boolean =
    state?.can?.contains("account") == true && profile.program.chatName == hello?.agent && profile.id != host.profileOf(this)?.id

private fun ChatRoom.accounts(): List<CarryTo.Account> = host.agentProfiles.orEmpty().filter { !it.hidden && carriesTo(it) }.map(CarryTo::Account)

/** The other computers, each once for every account of the agent there. */
private fun ChatRoom.places(fleet: Fleet): List<CarryTo.Place> = if (state?.can?.contains("computer") != true) emptyList()
    else fleet.saved.filter { it !== host && it.profile.isBridge }.flatMap { there ->
        val own = if (there.interactive) there.agentProfiles.orEmpty().filter { !it.hidden && it.program.chatName == hello?.agent } else emptyList()
        if (own.isEmpty()) listOf(CarryTo.Place(there, null)) else own.map { CarryTo.Place(there, it) }
    }

/** How the conversation of a chat goes on under another account of its agent, or on another computer, all of it; and what is said here once it has. */
@Stable
internal class ChatCarrying(private val room: ChatRoom) {
    private val host get() = room.host
    var question by mutableStateOf<CarryQuestion?>(null)
    /** The computers are shown to choose one of them. */
    var choosing by mutableStateOf(false)
    /** It is asked where a message is meant for; and what sends it after all. */
    var where by mutableStateOf(false)
        private set
    private var send: (() -> Unit)? = null
    /** Told to send here all the same, since it went on at that time. */
    private var stayed: ChatCarried? = null
    /** The press is on its way: a second one makes no second copy. */
    private var going by mutableStateOf(false)

    fun ask(to: CarryTo, stopped: Boolean = false) {
        if (going || room.early()) return
        choosing = false
        val asked = CarryQuestion(to, stopped)
        question = asked
        if (to is CarryTo.Place) host.scope.launch {
            try { asked.look = CarryLook.of(ProjectDirectory(host::answerTo).answer("carry-look", order(asked, to))) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (error: Exception) { asked.unread = said(error) }
        }
    }

    private fun order(asked: CarryQuestion, to: CarryTo.Place) = carryOrder("", room.terminal, to.computer.profile.name, to.profile?.id,
        if (asked.along) asked.look?.code?.keys.orEmpty() else emptyList(), asked.go)

    private fun said(error: Exception) = (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail ?: host.app.getString(error.projectMessage())

    fun begin(fleet: Fleet, asked: CarryQuestion) {
        if (going || question !== asked || !asked.ready || room.early()) return
        question = null
        going = true
        room.problem = null
        val moves = fleet.moves
        host.scope.launch {
            try {
                when (val to = asked.to) {
                    is CarryTo.Account -> {
                        val terminal = room.line.carry(to.profile.id, asked.go).optInt("terminal")
                        if (terminal > 0) comes(fleet, host, terminal, !room.follows) { stands(fleet, moves) }
                    }
                    is CarryTo.Place -> {
                        val key = UUID.randomUUID().toString().replace("-", "")
                        val order = order(asked, to)
                        try { ProjectDirectory(host::answerTo).answer("carry", key, order) }
                        catch (error: LinkException) {
                            if (error.failure == Failure.Remote || error.failure == Failure.Unsupported) throw error
                            // Whether it was heard is not known: under the same key it goes once.
                            host.awaitBack { false }
                            ProjectDirectory(host::answerTo).answer("carry", key, order)
                        }
                    }
                }
            } catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { room.problem = refusal.words }
            catch (error: Exception) { room.problem = said(error) }
            finally { going = false }
        }
    }

    /** Still in this chat, with nothing else done since. */
    private fun stands(fleet: Fleet, moves: Long) = fleet.moves == moves && fleet.inFront(host) && host.selected == room.terminal

    private suspend fun comes(fleet: Fleet, there: Computer, terminal: Int, chat: Boolean, waits: () -> Boolean) {
        there.scope.launch { there.projects.refresh() }
        there.awaitBack { terminal in there.sessions || !waits() }
        there.awaitOpened(terminal, chat)
        if (!waits()) return
        fleet.show(there)
        there.selectOpened(terminal)
    }

    /** Where it went on, by its conversation: its tab may be closed by now, and is opened again then. */
    fun open(fleet: Fleet) {
        val carried = room.state?.carried ?: return
        val agent = room.hello?.agent ?: return
        val there = if (carried.computer) host.near(carried.to) else host
        if (there == null) {
            room.problem = room.app(R.string.carry_no_way, visibleText(carried.to))
            return
        }
        if (going || !there.interactive) return
        going = true
        room.problem = null
        val moves = fleet.moves
        host.scope.launch {
            try {
                val chat = !room.follows
                val row = Conversation(agent, carried.session, "", "", 0, chat = true)
                comes(fleet, there, ProjectDirectory(there::answerTo).resume(row, chat).terminal, chat) { stands(fleet, moves) }
            } catch (cancelled: CancellationException) { throw cancelled }
            catch (error: Exception) { room.problem = said(error) }
            finally { going = false }
        }
    }

    fun act(act: CarryAct, fleet: Fleet) {
        val carry = room.state?.carry
        when (act) {
            CarryAct.Open -> open(fleet)
            CarryAct.Stay, CarryAct.NotNow -> press { room.line.stays() }
            CarryAct.Again -> if (carry?.again == true) press { room.line.carryAgain() } else anew(fleet, carry)
            CarryAct.Choose -> anew(fleet, carry)
        }
    }

    /** The question about the computer it was meant for, or a choice of those that there are. */
    private fun anew(fleet: Fleet, carry: ChatCarry?) {
        val all = room.places(fleet)
        val named = all.firstOrNull { it.computer.profile.name == carry?.to && it.computer.interactive }
        when {
            named != null -> ask(named)
            all.isEmpty() -> room.problem = room.app(R.string.carry_no_way, visibleText(carry?.to.orEmpty()))
            else -> choosing = true
        }
    }

    private fun press(request: suspend () -> Unit) {
        if (going || room.early()) return
        going = true
        host.scope.launch {
            try { request() }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { room.problem = refusal.words }
            catch (_: Exception) { room.problem = room.app(R.string.chat_not_sent) }
            finally { going = false }
        }
    }

    /** Whether it is asked first where a message is meant for, since this conversation went on elsewhere: once each time it does. What is written stays in the field
     * meanwhile; [send] sends it. What begins a new conversation is not asked. */
    fun asksWhere(send: () -> Unit): Boolean {
        val carried = room.state?.carried ?: return false
        if (carried == stayed || room.writing.anew) return false
        this.send = send
        where = true
        return true
    }

    /** The question goes as it is answered, before the answer is done. */
    fun leaves() { where = false }

    fun sendsHere() {
        stayed = room.state?.carried
        send?.invoke()
        send = null
    }
}

/** The rows of "…" that lead there: other accounts, then other computers. None while it is on its way. */
@Composable
internal fun carryRows(fleet: Fleet, room: ChatRoom): (MenuRows.() -> Unit)? {
    if (!room.carries || !room.there || room.onItsWay) return null
    val say = appWords()
    val accounts = room.accounts()
    val places = room.places(fleet)
    if (accounts.isEmpty() && places.isEmpty()) return null
    val busy = room.state?.working == true
    return {
        fun left(host: Computer, profile: AgentProfile?) = profile?.let { PlanWords.row(host.reading(it), say)?.first }
        fun note(to: CarryTo) = when (to) {
            is CarryTo.Account -> if (busy) t(R.string.carry_stopped) else left(room.host, to.profile)
            is CarryTo.Place -> if (to.computer.interactive) left(to.computer, to.profile) else t(R.string.not_connected)
        }
        fun can(to: CarryTo) = if (to is CarryTo.Place) to.computer.interactive else !busy
        fun name(to: CarryTo) = named(to, places) { id, values -> t(id, *values) }
        fun tag(to: CarryTo) = if (to is CarryTo.Place) "carry-${to.computer.id}-${to.profile?.id.orEmpty()}" else "carry-${to.profile?.id}"
        fun offers(all: List<CarryTo>, one: Int, several: Int, tag: String) {
            val only = all.singleOrNull()
            if (only != null) group { item(t(one, name(only)), G.ArrowRight, tag(only), note(only), enabled = can(only)) { room.carrying.ask(only) } }
            else if (all.isNotEmpty()) group { more(t(several), G.ArrowRight, tag) {
                group { for (to in all) item(t(R.string.carry_named, name(to)), null, tag(to), note(to), enabled = can(to)) { room.carrying.ask(to) } }
            } }
        }
        offers(accounts, R.string.carry_as, R.string.carry_as_which, "carry-as")
        offers(places, R.string.carry_on, R.string.carry_on_which, "carry-on")
    }
}

/** "Work"; "studio", or "studio as Work" where that computer has several accounts. */
private fun named(to: CarryTo, places: List<CarryTo.Place>, say: Words): String = when (to) {
    is CarryTo.Account -> visibleText(to.profile.account)
    is CarryTo.Place -> {
        val name = visibleText(to.computer.profile.name)
        val profile = to.profile
        if (profile == null || places.count { it.computer === to.computer } < 2) name else say(R.string.carry_there_as, arrayOf(name, visibleText(profile.account)))
    }
}

/** Over the field: that it is on its way, and then where it went on, with the way there. */
@Composable
internal fun CarryLine(room: ChatRoom, modifier: Modifier) {
    val fleet = LocalFleet.current
    val says = carrySays(room.state?.carry, room.state?.carried) ?: return
    val locale = LocalConfiguration.current.locales[0]
    val to = visibleText(says.to)
    val first = if (says.sent == null) t(says.words, to) else t(says.words, to, percent(says.sent, locale))
    val words = if (says.said.isBlank()) first else first + " " + saidSentences(says.said)
    val acts: @Composable () -> Unit = {
        for (act in says.acts) WaitAction(t(act.words), act.tag, quiet = act == CarryAct.Stay || act == CarryAct.NotNow, enabled = room.there) { room.carrying.act(act, fleet) }
    }
    val line: @Composable () -> Unit = {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AtFirstLine(Type.second, width = 18.dp) { Glyph(G.ArrowRight, tint = ink.muted, size = 16.dp.grown()) }
            Text(words, Modifier.tells(words), color = ink.text, style = Type.second)
        }
    }
    // Two answers beside a sentence leave it no room on a phone.
    if (says.acts.size > 1) Column(modifier.testTag("carry")) {
        line()
        Row(Modifier.fillMaxWidth(), Arrangement.End) { acts() }
    } else WordsAndEnd(Type.second, modifier.testTag("carry"), end = { acts() }) { line() }
}

/** What is asked: before it goes, which computer, and where a message is meant for. */
@Composable
internal fun CarryQuestions(room: ChatRoom) {
    val fleet = LocalFleet.current
    val carrying = room.carrying
    carrying.question?.let { CarrySheet(room, it, fleet) }
    if (carrying.choosing) Sheet(t(R.string.carry_on_which), { carrying.choosing = false }) {
        val places = room.places(fleet)
        val say = appWords()
        for (to in places) WordRow(t(R.string.carry_named, named(to, places, say)), "carry-to-${to.computer.id}-${to.profile?.id.orEmpty()}", to.computer.interactive) { carrying.ask(to) }
    }
    val carried = room.state?.carried
    if (carrying.where && carried != null) {
        val to = visibleText(carried.to)
        AskBeside(t(R.string.carry_here), listOf(Answer(t(R.string.carry_send_here), "carry-send-here", danger = false) { carrying.sendsHere() },
            Answer(t(R.string.carry_open_other), "carry-open-other", danger = false) { carrying.open(fleet) }), carrying::leaves, "carry-where", listOf(t(if (carried.computer) R.string.carry_here_on else R.string.carry_here_as, to)))
    }
}

@Composable
private fun CarrySheet(room: ChatRoom, asked: CarryQuestion, fleet: Fleet) {
    val to = asked.to
    val host = if (to is CarryTo.Place) to.computer else room.host
    val say = appWords()
    LaunchedEffect(asked) { host.readPlans() }
    val profile = to.profile
    val account = profile?.let { visibleText(it.account) }
    val title = when {
        to is CarryTo.Account -> t(R.string.carry_ask_as, account.orEmpty())
        else -> t(R.string.carry_ask_on, named(to, room.places(fleet), say))
    }
    val dismiss = { room.carrying.question = null }
    val look = asked.look
    val why = asked.unread ?: look?.why
    val keys = look?.code?.keys.orEmpty()
    Sheet(title, dismiss) {
        Column(Modifier.testTag("carry-ask"), Arrangement.spacedBy(Measure.gap)) {
            when {
                why != null -> NameText(saidSentences(why), color = ink.danger, style = Type.body)
                to is CarryTo.Place && look == null -> NameText(t(R.string.carry_looking), color = ink.muted, style = Type.body)
                else -> for (line in carryLines(room, asked, host, say)) NameText(line, color = ink.muted, style = Type.body)
            }
        }
        if (asked.ready) {
            if (keys.isNotEmpty()) SwitchRow(if (keys.size == 1) t(R.string.carry_along, visibleText(keys[0])) else pluralStringResource(R.plurals.carry_along_all, keys.size, keys.size),
                asked.along, tag = "carry-along") { asked.along = it }
            if (asked.stopped) SwitchRow(t(R.string.carry_go), asked.go, tag = "carry-go") { asked.go = it }
        }
        Column(verticalArrangement = Arrangement.spacedBy(Measure.gap)) {
            MainAnswer(t(R.string.continue_action), tag = "carry-continue", enabled = asked.ready && room.there) { room.carrying.begin(fleet, asked) }
            // A new chat that is told what was said, instead of all of it.
            if (to is CarryTo.Account && GoOn.Continue in room.ways) PlainAnswer(t(R.string.carry_summary), tag = "carry-summary", enabled = room.there) {
                dismiss()
                room.host.goOnFrom(room, null, GoOn.Continue, to.profile)
            }
            PlainAnswer(t(R.string.cancel), tag = "carry-cancel", onClick = dismiss)
        }
    }
}

/** What goes, where to, under which account, and what it costs: a sentence each. */
@Composable
private fun carryLines(room: ChatRoom, asked: CarryQuestion, host: Computer, say: Words): List<String> {
    val chat = room.state
    val locale = LocalConfiguration.current.locales[0]
    val context = LocalContext.current
    val look = asked.look
    val clock = planClock(host.clockNow)
    return buildList {
        if (look == null) add(t(R.string.carry_copy)) else {
            add(t(when {
                look.code == null -> R.string.carry_whole
                chat?.working == true -> R.string.carry_with_code_after
                else -> R.string.carry_with_code
            }))
            val code = look.code
            if (code == null) add(t(R.string.carry_no_code)) else {
                add(if (code.branch.isEmpty()) t(R.string.carry_code, visibleText(code.name)) else t(R.string.carry_code_on, visibleText(code.name), visibleText(code.branch)))
                if (code.commits > 0) add(pluralStringResource(R.plurals.carry_commits, code.commits, code.commits))
                if (code.changed > 0) add(pluralStringResource(R.plurals.carry_changed, code.changed, code.changed))
                if (look.folder.isNotEmpty()) add(t(if (look.made) R.string.carry_made else R.string.carry_there, visibleText(look.folder)))
            }
        }
        asked.to.profile?.let { profile ->
            val name = visibleText(profile.account)
            val reading = host.reading(profile)
            val until = host.usedUp(profile)
            when {
                reading?.problem == PlanReading.Problem.SignedOut -> add(t(R.string.carry_signed_out, name))
                until != null && until > 0 -> add(t(R.string.carry_used_until, name, ResetWords.at(until, clock.now * 1000, clock.zone, clock.locale, ending = false)))
                until != null -> add(t(R.string.carry_used_up, name))
                else -> PlanWords.row(reading, say)?.let { add(t(R.string.carry_plan, name, it.first)) }
            }
        }
        val used = chat?.used?.takeIf { it > 0 }?.let { shortCount(it, locale) }
        if (asked.to is CarryTo.Account) add(if (used == null) t(R.string.carry_reads_all) else t(R.string.carry_reads, used))
        else if (used != null) add(t(R.string.carry_reads_there, used))
        if (look != null && look.size >= MUCH) add(t(R.string.carry_size, Formatter.formatShortFileSize(context, look.size)))
        val behind = look?.behind.orEmpty()
        if (behind.isNotEmpty()) {
            val names = behind.take(2).joinToString(", ") { visibleText(it) }
            add(if (behind.size > 2) t(R.string.carry_behind_more, names, behind.size - 2) else t(R.string.carry_behind, names))
        } else if (look == null && (chat?.background ?: 0) > 0) add(t(R.string.carry_behind_any))
        val keys = look?.code?.keys.orEmpty()
        if (keys.size == 1) add(t(R.string.carry_key, visibleText(keys[0])))
        else if (keys.isNotEmpty()) add(t(R.string.carry_keys, keys.take(3).joinToString(", ") { visibleText(it) } + if (keys.size > 3) " …" else ""))
    }
}

/** From so many bytes on it is said how much is sent. */
private const val MUCH = 20_000_000L
