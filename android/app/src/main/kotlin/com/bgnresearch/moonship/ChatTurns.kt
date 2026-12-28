package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The finished turns of a chat that were told folded (0.48): what is out of sight in one is not here. One that a person opens stands as it did until all of it
 * is, which is asked for one turn after the other, the newest first; after a moment it says that it is on its way, and where it did not come, that. What one was
 * opened for [comes] only then. */
internal class ChatTurns(private val line: ChatLine, private val scope: CoroutineScope, private val opened: MutableMap<String, Boolean>, private val comes: (String) -> Unit = {}) {
    enum class Rest { Coming, Failed }

    /** Those that stand folded until all of them is here, each with the number of its steps, 0 where nobody told it. */
    var left by mutableStateOf(emptyMap<String, Int>())
        private set
    /** What is said of those that were opened. */
    var rests by mutableStateOf(emptyMap<String, Rest>())
        private set
    /** Opened without the older part of them, of which nobody told: they ran as the conversation came here. */
    private val cut = HashSet<String>()
    /** Open before they were told so: they stay it, and their rest comes into them. */
    private val stood = HashSet<String>()
    /** What is done with one once all of it is here. */
    private val sights = HashMap<String, () -> Unit>()
    /** The one that is asked for, and whether that takes long enough to say so. */
    private var asks: String? = null
    private var slow = false

    private fun opens(turn: String) = opened[turn] == true
    private fun lacks(turn: String) = line.item(turn)?.let(line::lacks) == true

    /** A press on the line of one: it opens once all of it is here, or folds. */
    fun press(turn: String) {
        if (!opens(turn) && turn !in line.left && lacks(turn)) cut += turn
        opened[turn] = !opens(turn)
        complete()
    }

    /** The same of those that are one: all of them open, or fold. What followed a message in them goes with that. */
    fun press(turns: List<String>, open: Boolean) {
        for (turn in turns) {
            if (open && turn !in line.left && lacks(turn)) cut += turn
            opened[turn] = open
            for (part in line.item(turn)?.json?.optJSONArray("parts").objects() + line.item(turn)?.json?.optJSONObject("whole")?.optJSONArray("parts").objects()) opened.remove(wentKey(part.optString("from")))
        }
        complete()
    }

    /** What followed a [message] in them opens, once all of it is here, or folds. */
    fun part(message: String, turns: List<String>, open: Boolean) {
        val away = turns.filter { it in line.left || lacks(it) }
        if (away.isEmpty() || !open) { opened[wentKey(message)] = open; return }
        scope.launch {
            for (turn in away) bring(turn)
            opened[wentKey(message)] = true
        }
    }

    /** All of one, though nobody opened it. */
    suspend fun bring(turn: String) = try {
        line.wholeTurn(turn)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
    }

    /** Its rest is asked for again. */
    fun again(turn: String) {
        rests = rests - turn
        complete()
    }

    /** Opens one and then does [sight]: at once where all of it is here. */
    fun open(turn: String, sight: () -> Unit) {
        if (!lacks(turn)) return sight()
        sights[turn] = sight
        if (opens(turn)) again(turn) else press(turn)
    }

    /** Whether what is called [id] has no place in the chat yet: it is from before the part that is here, and at most a step that is counted until its page comes. */
    fun far(id: String) = line.more && begun(line.items, line.more, line.floor).none { it.id == id }

    private var reaches: Job? = null
    /** What was asked for is on its way here, and the chat goes there then. */
    var goes by mutableStateOf(false)
        private set

    /** Asks for older items until what is called [id], or the [turn] it is in, has its place, then for all of that turn, and does [sight]: for no more than [most] pages of them. */
    fun reach(id: String, turn: String? = null, most: Int = Int.MAX_VALUE, sight: () -> Unit) {
        stays()
        goes = true
        reaches = scope.launch {
            val came = try {
                var pages = 0
                while (far(turn ?: id) && pages++ < most) line.older(200)
                if (turn != null && lacks(turn)) line.wholeTurn(turn)
                !far(turn ?: id)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                false
            }
            goes = false
            if (came) sight()
        }
    }

    /** Whoever goes on by themself meanwhile is taken nowhere any more. */
    fun stays() {
        reaches?.cancel()
        reaches = null
        goes = false
    }

    /** The conversation told something; [before]: what was held until then. */
    fun told(before: List<ChatItem>) {
        for (turn in line.left.keys) if (turn !in left && opens(turn) && before.any { it.id == turn }) stood += turn
        complete()
    }

    /** Asks for the rest of the newest of those that are to stand open. */
    fun complete() {
        rests = rests.filterKeys(::opens)
        sights.keys.retainAll(::opens)
        cut.retainAll { opens(it) && lacks(it) }
        stood.retainAll { opens(it) && it in line.left }
        val still = cut.associateWith { 0 } + line.left.filterKeys { it !in stood }
        left.keys.firstOrNull { it !in still && opens(it) }?.let(comes)
        left = still
        if (line.ready) for (turn in sights.keys.filterNot(::lacks)) sights.remove(turn)?.invoke()
        asks?.let {
            if (slow && opens(it) && it !in rests) rests = rests + (it to Rest.Coming)
            return
        }
        if (!line.ready) return
        val turn = opened.keys.filter(::opens).mapNotNull(line::item).filter { it.kind == "turn" && rests[it.id] != Rest.Failed && line.lacks(it) }.maxByOrNull { it.at }?.id ?: return
        asks = turn
        slow = false
        scope.launch {
            val late = launch {
                delay(SLOW)
                slow = true
                complete()
            }
            val came = try {
                line.wholeTurn(turn)
                true
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                false
            }
            late.cancel()
            asks = null
            rests = if (came) rests - turn else rests + (turn to Rest.Failed)
            complete()
        }
    }

    companion object { const val SLOW = 300L }
}
