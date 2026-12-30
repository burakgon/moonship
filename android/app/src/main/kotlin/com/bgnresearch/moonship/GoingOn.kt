package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.bridge.PlanStop
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.Type

// What keeps an agent from going on though it asks nothing: its plan ran out (0.29, `going_on.rs`), which is no failure and never said as one,
// or it is not signed in on its computer. It stands over the field, with what can be done.

/** What keeps the agent from going on, where none of its own notes says so with a way on. */
internal enum class Hindrance {
    /** It is not signed in on its computer. */
    SignIn,
    /** Its plan stopped the last turn, and nothing happened since. */
    Plan,
    /** The limit of a chat that tells no more of it than until when it lasts. */
    Limit,
}

/** Of what a [chat] tells the first that keeps it from going on, at [now] by its computer's clock in ms. [noted] says of an action whether a
 * note in the conversation offers it. One that goes on in its agent's own program tells of its plan as any other does (0.51); before that only that it is to go on at the reset. */
internal fun hindranceOf(chat: ChatState, now: Long, noted: (String) -> Boolean): Hindrance? = when {
    chat.signin && !noted("signin") && !noted(Helps.SIGN_IN) && !noted(Helps.SIGN_IN_HERE) -> Hindrance.SignIn
    chat.planStop != null && !chat.working -> Hindrance.Plan
    "move" !in chat.can && chat.planStop == null && (chat.limitUntil ?: 0) > now && !noted("continue-at-reset") -> Hindrance.Limit
    else -> null
}

internal val ChatRoom.hindrance: Hindrance?
    get() = state?.let { chat ->
        hindranceOf(chat, host.clockNow * 1_000) { action -> items.any { it.kind == "note" && offers(it).any { one -> one.optString("id") == action } } }
    }

/** What can be done about a plan's stop. */
internal enum class GoingWay(val tag: String) {
    /** Another agent goes on with the work. */
    Carry("chat-going-carry"),
    /** It does not go on by itself after all. */
    Off("chat-going-off"),
    /** It goes on by itself once its plan starts anew. */
    At("chat-going-at"),
    Now("chat-going-now"),
}

/** The ways on from a plan's [stop] at [now], the quiet one first and the blue one last. [goes] where the chat can go on by itself at the
 * reset, [carries] where another agent can take over. */
internal fun goingWays(stop: PlanStop, now: Long, goes: Boolean, carries: Boolean): List<GoingWay> {
    val carry = listOf(GoingWay.Carry).filter { carries }
    return when (stop.caseAt(now)) {
        PlanStop.Case.UsedUp -> carry + (if (goes && stop.until > now) GoingWay.At else GoingWay.Now)
        PlanStop.Case.GoesOn -> listOf(GoingWay.Off, GoingWay.Now)
        PlanStop.Case.Anew -> listOf(GoingWay.Now)
        // Whether it would go on could not be known: once its time has passed it can be told to.
        PlanStop.Case.WillNotTerminal, PlanStop.Case.WillNotConversation -> if (stop.until in 1..now) carry + GoingWay.Now else carry
        PlanStop.Case.Passed -> carry
    }
}

/** Says a time that [host] tells, in seconds since 1970 by its own clock, by this phone's clock and in its words, and with the ending it is
 * read with where it stands in a sentence. */
@Composable
internal fun timesOf(host: Computer): (Long, Boolean) -> String {
    val clock = planClock(0)
    return { at, ending -> ResetWords.at(at - (host.clockOffset ?: 0), System.currentTimeMillis(), clock.zone, clock.locale, ending) }
}

/** Its plan ran out: that it is used up and when it renews, or why it does not go on, and the ways on. While one types it is [folded] to
 * its first line. */
@Composable
internal fun GoingOn(room: ChatRoom, folded: Boolean, modifier: Modifier, unfold: () -> Unit) {
    val chat = room.state ?: return
    val stop = chat.planStop ?: return
    val host = room.host
    val profile = host.profileOf(room)
    val instead = profile?.let(host::startsInstead)?.takeIf { !it.hidden && host.canChat(it.program) }
    val now = clockOf(host, 15_000) / 1_000
    val case = stop.caseAt(now)
    val times = timesOf(host)
    // Going on with another agent starts from this conversation, which not every chat can hand over.
    val others = remember(room, host.agentProfiles, chat.can) { room.others() }
    val ways = goingWays(stop, now, "go-on" in chat.can, others.isNotEmpty())
    // Whose plan it is: the profile's, else its agent's.
    val again = chat.tries?.takeIf { case == PlanStop.Case.GoesOn && stop.until > 0 }
    val whole = if (again != null) t(R.string.going_tries, times(stop.until, false), again.first, again.second) else planTitle(stop, now, profile?.name?.ifEmpty { null } ?: profile?.title?.ifEmpty { null } ?: room.hello?.name?.ifEmpty { null }) { times(it, false) }
    // Why it does not go on is a sentence: in the plane's head as long as that holds it.
    val brief = (case.willNot || case == PlanStop.Case.Passed) && (folded || whole.length > LONG_TITLE)
    // Which of its limits it is; and whose, for two profiles of one agent have a plan each.
    val whose = listOfNotNull(profile?.name?.ifEmpty { null }, said(stop.limit).takeIf { stop.limit != PlanStop.called(null) }).takeIf { case == PlanStop.Case.UsedUp || case == PlanStop.Case.GoesOn }
        ?.joinToString(" · ")?.ifEmpty { null }
    // Until then there is nothing to do here: its row can leave the list for so long.
    val until = stop.until - (host.clockOffset ?: 0)
    val later = stop.until > now && host.board.able && host.putOf(room.terminal, now - (host.clockOffset ?: 0)) == null
    // What stands under a finger now is not what stood there a moment ago: a press that was meant for that does nothing.
    val stood = remember(ways, folded) { SystemClock.elapsedRealtime() }
    fun go(way: GoingWay) {
        if (tooSoon(SystemClock.elapsedRealtime() - stood)) return
        when (way) {
            GoingWay.Carry -> if (instead == null) room.continuing = true else if (room.carriesTo(instead)) room.carrying.ask(CarryTo.Account(instead), stopped = true) else host.goOnFrom(room, null, GoOn.Continue, instead, room.app(R.string.going_go_on_words))
            GoingWay.Off -> room.goOn("off")
            GoingWay.At -> room.goOn("reset")
            GoingWay.Now -> room.asks.goOnNow()
        }
    }
    AskPlane(Status.Limit, if (brief) planLine(stop, now) { times(it, false) } else whole, modifier, if (folded) "card-folded" else "going-on",
        trailing = if (case == PlanStop.Case.UsedUp && stop.until > now) t(R.string.card_renews, times(stop.until, true)) else null, folded = folded, unfold = unfold,
        answers = if (ways.isEmpty()) null else ({
            val words = ways.map { way ->
                when (way) {
                    GoingWay.Carry -> if (instead == null) t(R.string.card_continue_with) else t(if (room.carriesTo(instead)) R.string.carry_as else R.string.going_continue_with, instead.beside(profile))
                    GoingWay.Off -> t(R.string.card_dont_go_on)
                    GoingWay.At -> t(R.string.card_go_on_at, times(stop.until, true))
                    GoingWay.Now -> t(R.string.card_go_on_now)
                }
            }
            val busy = ways.last() == GoingWay.Now && room.asks.goesOn
            if (ways.size > 1) AnswerPair(words[0], words[1], { go(ways[0]) }, { go(ways[1]) }, busy = busy, plainTag = ways[0].tag, mainTag = ways[1].tag)
            else MainAnswer(words[0], tag = ways[0].tag, busy = busy) { go(ways[0]) }
            if (later) times(stop.until, false).let { words ->
                StandingAnswer(t(R.string.going_snooze, words), "chat-going-snooze", true) {
                    if (!tooSoon(SystemClock.elapsedRealtime() - stood)) host.board.snoozeUntil(host.rowOf(room.terminal), until, words)
                }
            }
        }), content = when {
            brief -> ({ NameText(whole) })
            whose != null -> ({ NameText(whose, color = ink.muted, style = Type.second) })
            else -> null
        })
}

/** It is not signed in: its own sign-in goes on in the chat (0.57). With a program from before that is done in its Terminal. */
@Composable
internal fun NotSignedIn(room: ChatRoom, modifier: Modifier) =
    NetLine(Net.NeedsYou, room.signsSay(null)?.let { saidSentences(it) } ?: t(R.string.chat_signin, asker(room)), modifier, "chat-signin",
        t(if (room.state?.signs != null) R.string.session_sign_in else R.string.card_sign_in), onAction = room::signIn)

/** The limit of an older chat: until when. */
@Composable
internal fun LimitReached(room: ChatRoom, folded: Boolean, modifier: Modifier, unfold: () -> Unit) {
    val chat = room.state ?: return
    AskPlane(Status.Limit, t(R.string.chat_limit, said(PlanStop.called(chat.limitName)), timesOf(room.host)((chat.limitUntil ?: 0) / 1_000, false)), modifier,
        if (folded) "card-folded" else "chat-limit", folded = folded, unfold = unfold)
}
