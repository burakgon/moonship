package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Neighbour
import com.bgnresearch.moonship.bridge.NetworkAnswer
import com.bgnresearch.moonship.bridge.PhoneCard
import com.bgnresearch.moonship.bridge.PhoneWish
import com.bgnresearch.moonship.bridge.network
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** What follows from the number that came with a computer's list of projects. */
internal enum class Due { Nothing, Older, Ask }

/** What is due once the list of projects of a computer came with this [number], or without one, on the connection [link]. The last question was for the connection and the number
 * [asked], and [fails] while nobody answered it; the last answer had [revision]. A computer that is reached over another one ([own] is false) has such a number as well, but
 * no way to be asked on: whatever its list says, it is left alone. */
internal fun due(own: Boolean, number: Long?, link: Long, asked: Pair<Long, Long>?, fails: Boolean, revision: Long?): Due = when {
    !own -> Due.Nothing
    number == null -> Due.Older
    asked?.first == link && !fails && (asked.second == number || revision == number) -> Due.Nothing
    else -> Due.Ask
}

/** What a computer says of this phone and of the other computers it is connected with. It is asked once on every connection, by which it knows whose connection that is,
 * and again whenever its list of projects comes with another number. Nothing asks by the clock. One that is itself reached over another computer is not asked. */
internal class Neighbourhood(private val host: Computer) {
    /** Its last answer. It stays while the computer is away. */
    var answer by mutableStateOf<NetworkAnswer?>(null)
        private set

    /** Its Moonship knows nothing of phones yet. Only its list of projects says that, never a question that failed. */
    var older by mutableStateOf(false)
        private set

    /** What a person pressed and what is on its way: the computers of these names, all of them, or that the computer is to know this phone again. */
    var coming by mutableStateOf<Set<String>>(emptySet())
        private set
    var comingAll by mutableStateOf(false)
        private set
    var joining by mutableStateOf(false)
        private set

    /** This phone was removed there and could still sign in. */
    val forgot get() = answer?.let { it.known == null } == true

    /** Whoever puts in order what came: the answer, what the computer was told with the question, and the name that it was told this phone has. */
    var onHeard: (NetworkAnswer, List<PhoneWish>, String) -> Unit = { _, _, _ -> }

    /** The connection and the number for which it was asked last. */
    private var asked: Pair<Long, Long>? = null
    private var looking: Job? = null
    /** It did not answer, and is asked again after a while. */
    private var pausing = false
    private var turns = 0
    private var taken = 0

    /** Its list of projects came, with the number of what changed last about phones, or without one where its Moonship is older. */
    fun listed(number: Long?) {
        if (!host.interactive) return
        val link = host.connectionId
        val due = due(host.link?.through == null, number, link, asked, pausing, answer?.revision)
        if (due == Due.Nothing) return
        older = due == Due.Older
        if (number == null) {
            looking?.cancel()
            host.known()
            return
        }
        asked = link to number
        look()
    }

    /** What it has yet to be told it hears now, where it is here; else with the first question of its next connection. */
    fun pass() {
        if (host.carries && answer != null && waits().isNotEmpty()) look()
    }

    private fun waits() = host.app.told(host.id).wishes(host.app.phone.given, host.app.phone.own)

    /** Asks until it answers, for as long as this connection lasts. */
    private fun look() {
        val link = host.connectionId
        looking?.cancel()
        pausing = false
        looking = host.scope.launch {
            var pause = 1_000L
            while (isActive && host.connectionId == link) {
                try {
                    if (host.interactive) {
                        tell()
                        break
                    }
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    // It knows of phones: whatever went wrong passes.
                }
                pausing = true
                delay(pause)
                pausing = false
                pause = minOf(pause * 2, 60_000)
            }
        }
    }

    /** Asks the computer, with what a person changed. What it answers is how things are from then on. */
    suspend fun tell(wishes: List<PhoneWish> = emptyList()): NetworkAnswer {
        val link = host.link?.takeIf { host.interactive && it.through == null } ?: throw LinkException(Failure.Offline)
        val connection = host.connectionId
        val turn = ++turns
        val card = host.app.phone.card()
        // It does nothing for a phone that it does not know: that comes first.
        val all = (wishes + waits()).distinct().sortedBy { it != PhoneWish.Join }
        val heard = link.ask(card, all)
        if (host.connectionId != connection) throw LinkException(Failure.Offline)
        // What was asked later may have been answered before.
        if (turn > taken) {
            taken = turn
            answer = heard
            onHeard(heard, all, card.name)
            if (heard.known != null) host.known()
        }
        return heard
    }

    /** It can be told now that this phone goes. */
    val hears get() = host.carries && asked?.first == host.connectionId

    /** Says that a person removed this computer here, over the connection that still stands. What else it would have been told is of no use to it any more. */
    fun goodbye(): (suspend () -> Unit)? {
        val link = host.link?.takeIf { hears } ?: return null
        looking?.cancel()
        val phone = host.app.phone
        return { link.ask(phone.card(), listOf(PhoneWish.Forget)) }
    }

    /** The same for something that a person sees on its way until it is done. */
    suspend fun press(wishes: List<PhoneWish>): NetworkAnswer {
        val names = wishes.filterIsInstance<PhoneWish.Use>().flatMap { it.computers }.toSet()
        val all = PhoneWish.UseAll in wishes
        val join = PhoneWish.Join in wishes
        coming += names
        if (all) comingAll = true
        if (join) joining = true
        try {
            return tell(wishes)
        } finally {
            coming -= names
            if (all) comingAll = false
            if (join) joining = false
        }
    }
}

private suspend fun Connected.ask(phone: PhoneCard, wishes: List<PhoneWish>): NetworkAnswer =
    direct?.network(phone, wishes) ?: (login?.ssh ?: throw LinkException(Failure.Offline)).network(phone, wishes)
