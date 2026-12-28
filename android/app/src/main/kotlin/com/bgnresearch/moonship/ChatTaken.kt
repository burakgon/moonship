package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.tells
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What is done with the messages that wait and with those that were not sent: each once, however quickly a finger comes twice. One that was just taken out or
 * dismissed can be brought back for a minute, or until the next message goes (0.48). Of a long one that waits, whether it was opened to be read where it stands. */
@Stable
internal class ChatTaken(private val line: ChatLine, private val writing: ChatWriting, private val scope: CoroutineScope, private val clock: () -> Long) {
    /** One that went; what one [press] took goes back by one Undo. */
    class One(val message: ChatItem?, val press: Int, val place: Int, val held: Boolean,
        /** It comes back into the field, where it cannot wait as it did. */
        val field: Boolean, val dismissed: Boolean,
        /** It waited here for the connection, and does so again as it was. */
        val outgoing: Outgoing? = null) {
        val name get() = message?.let(::nameOf) ?: outgoing?.let { one -> nameOf(one.text, one.files.map { it.name } + one.kept.map { it.optString("name") }) }
    }

    private val gone = mutableStateListOf<One>()
    /** What Undo brings back now: all that the last press took. */
    val last: List<One> get() = gone.maxOfOrNull { it.press }?.let { press -> gone.filter { it.press == press } }.orEmpty()
    private var presses = 0

    /** What is asked about a message and not answered yet, and whether it leaves by that. */
    private val asked = mutableStateMapOf<String, Boolean>()
    fun asks(message: ChatItem) = message.id in asked

    private val open = mutableStateMapOf<String, Boolean>()
    fun opened(id: String) = id in open
    fun open(id: String, opens: Boolean) { if (opens) open[id] = true else open.remove(id) }

    private var queue = emptyList<String>()
    private var moved = Long.MIN_VALUE / 2
    private var pressed = Long.MIN_VALUE / 2
    /** Whether a touch on one that waits is meant for it. Just after others wait than before, the one under the finger may have come there meanwhile. */
    fun meant() = !tooSoon(clock() - moved)
    /** The same for what stands under a message that was not sent: the one before it may have gone by the press before. */
    private fun once() = !tooSoon(clock() - pressed) && run { pressed = clock(); true }

    /** The chat told something new. */
    fun told() {
        val now = line.state?.queue.orEmpty()
        if (queue.isNotEmpty() && now != queue) moved = clock()
        queue = now
        // One that went is closed when it is there again.
        if (open.isNotEmpty()) open.keys.retainAll(now.toSet())
    }

    /** The next message goes, or the conversation is another one: nothing is brought back any more. */
    fun forget() {
        for (one in gone) one.outgoing?.let(writing::let)
        gone.clear()
    }

    /** Whether the chat takes one that was not sent out again, and puts another in its place. */
    val again get() = line.state?.can?.contains("instead") == true

    /** Bumps with each message that is to go now: whoever sends one sees it go, as one they write. */
    var sends by mutableIntStateOf(0)
        private set

    fun now(messages: List<ChatItem>) {
        if (messages.size == 1 && !asks(messages[0])) sends++
        for (message in messages) if (!asks(message)) ask(message, false, { line.now(message.id) })
    }

    /** Don't Send, on one or on all that wait. */
    fun takeOut(messages: List<ChatItem>) {
        val state = line.state ?: return
        val held = state.stands != null
        val helper = state.json.optBoolean("helper")
        val waits = if (held) again && !helper else helper || "move" in state.can
        val press = ++presses
        for (message in messages) if (asked[message.id] != true) {
            val place = state.queue.indexOf(message.id).takeIf { it >= 0 } ?: state.queue.size
            // Another's words are never sent again as if they were the person's.
            leaves(message, One(message, press, place, held, field = !waits || sender(message) != null, dismissed = false))
        }
    }

    /** One that was not sent goes from the chat. */
    fun dismiss(message: ChatItem) {
        if (once() && !asks(message)) leaves(message, One(message, ++presses, 0, held = false, field = true, dismissed = true))
    }

    /** One that waits here for the connection is taken back. Where the chat may have it all the same it is not said that it was not sent. */
    fun takeBack(outgoing: Outgoing) {
        if (!once() || !writing.waitsHere(outgoing)) return
        writing.problem = null
        went(One(null, ++presses, 0, held = false, field = false, dismissed = writing.takeBack(outgoing), outgoing))
    }

    /** The words and the files of one that was not sent go into the field, before what is written there: at once, for the chat may let go of it over a line that
     * breaks before that is heard here. Refused, they stay, and another press finds them there. */
    fun edit(message: ChatItem) {
        if (!once() || asks(message)) return
        writing.before(message.text, message.onComputer(), unlessThere = true)
        ask(message, true, { line.drop(message.id) })
    }

    /** One that was not sent, or that may have arrived, goes once more, with the same files: in its place, where the chat has that. */
    fun sendAgain(message: ChatItem) {
        if (!again) return writing.say(message.text, now = line.state?.working != true, kept = message.onComputer(), once = message.id)
        if (once() && !asks(message)) writing.say(message.text, now = true, kept = message.onComputer(), once = message.id, instead = message.id)
    }

    private fun leaves(message: ChatItem, one: One) = ask(message, true, { line.drop(message.id) }) { went(one) }

    private fun went(one: One) {
        gone += one
        scope.launch {
            delay(MINUTE)
            if (gone.remove(one)) one.outgoing?.let(writing::let)
        }
    }

    private fun ask(message: ChatItem, leaves: Boolean, request: suspend () -> Unit, done: () -> Unit = {}) {
        asked[message.id] = leaves
        writing.problem = null
        scope.launch {
            try {
                request()
                done()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refused: ChatRefusal) {
                writing.problem = refused.words
            } catch (_: Exception) {
            } finally {
                asked.remove(message.id)
            }
        }
    }

    /** What the last press took is where it was again: at its place among those that wait, held as it was, or in the field. */
    fun undo() {
        // A second touch is for this Undo, too, and not for what went before it.
        if (!once()) return
        // A message to an older program lets go of all that is held by now.
        val field = line.state?.stands != null && !again
        val back = last.sortedBy { it.place }
        gone -= back.toSet()
        for (one in back) if (one.outgoing != null) writing.again(one.outgoing)
            else if (one.message != null && !one.field && !field) writing.waitAgain(one.message.text, one.message.onComputer(), one.place, one.held)
        for (one in back.asReversed()) if (one.message != null && (one.field || field)) writing.before(one.message.text, one.message.onComputer())
    }

    private companion object {
        const val MINUTE = 60_000L
    }
}

/** Which message it was, by its first words, without a quote it begins with; where it has none by its first file. None for a quote alone. */
internal fun nameOf(message: ChatItem): String? = nameOf(message.text, message.objects("files").map { it.optString("name") })

internal fun nameOf(text: String, files: List<String>): String? {
    val words = text.lineSequence().map { it.trim() }.dropWhile { it.isEmpty() || it.startsWith('>') }.firstOrNull() ?: files.firstOrNull { it.isNotEmpty() } ?: return null
    return if (words.codePointCount(0, words.length) <= LETTERS) words else words.substring(0, words.offsetByCodePoints(0, LETTERS)).trimEnd() + "…"
}

private const val LETTERS = 40

/** What was just taken out of those that wait, or dismissed, with the way back. */
@Composable
internal fun TakenLine(room: ChatRoom, modifier: Modifier) {
    val last = room.taken.last
    val one = last.firstOrNull() ?: return
    val name = remember(one) { one.name }
    val words = when {
        last.size > 1 -> pluralStringResource(R.plurals.taken_all, last.size, last.size)
        name == null -> t(if (one.dismissed) R.string.dismissed_quote else R.string.taken_quote)
        else -> t(if (one.dismissed) R.string.dismissed_one else R.string.taken_one, name)
    }
    Row(modifier.fillMaxWidth().testTag("chat-taken"), Arrangement.spacedBy(Measure.gap), Alignment.CenterVertically) {
        NameText(words, Modifier.weight(1f).padding(start = 4.dp).tells(words), color = ink.muted, style = Type.second)
        WaitAction(t(R.string.undo), "chat-taken-undo") { room.taken.undo() }
    }
}
