package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.Unable
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** A conversation that goes on in its Terminal, while a chat has the agent's own program there show another one: back to before a message, that
 * undone, or a new one. The conversation has another name after it, by which this phone keeps what is written for it: all of that goes along. */
@Stable
internal class ChatThere(private val line: ChatLine, private val keep: ChatKeep, private val writing: ChatWriting, private val scope: CoroutineScope,
    /** For how long after it the computer may name the other conversation. */
    private val moment: Long = 3_000) {
    /** What the program is had to do now, by this phone or by anything else that shows the chat. */
    var going by mutableStateOf<String?>(null)
        private set
    /** The same, or it was a moment ago: a name the computer gives the conversation meanwhile is that of the one it goes on as. */
    var changes by mutableStateOf(false)
        private set
    /** The name an answer gave it. */
    private var next: String? = null
    /** What is asked here and not answered yet, however long the line is away: the chat is asked again with the next. */
    private var asking = 0
    private var ends: Job? = null

    init { writing.begins = ::asks }

    /** The chat told something new. */
    fun told() {
        val now = line.state?.going
        if (now != null || going != null) changing()
        going = now
    }

    /** The connection is gone, and with it whatever is known of what goes on. */
    fun lost() {
        if (going != null) changing()
        going = null
    }

    /** What was asked for came to be: [answer] names the conversation the Terminal shows. */
    fun answered(answer: JSONObject) {
        next = (answer.opt("session") as? String)?.ifEmpty { null } ?: return
        changing()
    }

    private fun changing() {
        changes = true
        ends?.cancel()
        ends = scope.launch {
            delay(moment)
            if (going == null) changes = false
        }
    }

    /** The computer names [chat] for the Terminal. True where this is the same conversation, gone on by a chat's word, and what is written here is
     * kept by that name from here on. So it is while this phone [waits] to hear of a going back it asked for. */
    fun goesOn(chat: String, waits: Boolean): Boolean = (changes || waits || asking > 0 || chat == next) && keep.goesOn(chat)

    /** The last going back is undone: the message is in the conversation again, and what it put into the field leaves that. */
    suspend fun undo() {
        asks { line.undo() }
        writing.unwound()
    }

    /** The conversation begins anew, at once: for a chat whose messages cannot begin one ([ChatRoom.beginsAnew]). */
    suspend fun begin() { asks { line.control("clear") } }

    private suspend fun asks(request: suspend () -> JSONObject): JSONObject {
        asking++
        return try { request().also(::answered) } finally { asking-- }
    }
}

/** What stands over the field while the program in the Terminal is had to do [going]. */
@StringRes
internal fun goingWords(going: String?): Int? = when (going) {
    "back" -> R.string.there_back
    "undo" -> R.string.there_undo
    "new" -> R.string.there_new
    else -> null
}

/** The agent's own program in its Terminal can be had to go back, also where a press only says why not. A chat with a program of its own says `rewind`. */
internal val ChatRoom.goesBackThere: Boolean get() = "back" in state?.can.orEmpty()

/** A press on Edit from Here: the question first, or why no message of the conversation can be gone back to. */
internal fun ChatRoom.askToGoBack(item: ChatItem) {
    problem = if (goesBackThere) state?.back?.why else null
    if (problem == null) rewinding = item
}

/** The button beside why something was not done. */
internal sealed interface ChatOffer {
    @get:StringRes val title: Int

    /** Shows the agent's own Terminal. */
    data object Terminal : ChatOffer { override val title get() = R.string.chat_show_terminal }
    /** Has what the agent needs of Moonship's put into this [file]. */
    data class SetUp(val file: String) : ChatOffer { override val title get() = R.string.there_set_up }
    /** Leads to where the Moonship of its computer is brought up to date. */
    data object Update : ChatOffer { override val title get() = R.string.updates_way }
}

/** What helps where [why] stands over the field, as the chat's program named it with those very words, in its state or with what it [refused] last. */
internal fun offerOf(why: String?, back: Unable?, refused: ChatRefusal?): ChatOffer? {
    if (why == null) return null
    val named = back?.takeIf { it.why == why }?.offer ?: refused?.takeIf { it.words == why }?.offer
    return when (named) {
        "terminal" -> ChatOffer.Terminal
        "set-up" -> back?.file?.let(ChatOffer::SetUp)
        else -> null
    }
}

internal val ChatRoom.offer: ChatOffer? get() = if (problem != null && problem == app(R.string.takeback_older)) ChatOffer.Update else offerOf(problem, state?.back, line.refusal)

/** A press on it. The page that Update… opens is the app's, not the chat's. */
internal fun ChatRoom.take(offer: ChatOffer, update: () -> Unit) {
    problem = null
    when (offer) {
        ChatOffer.Terminal -> showTerminal()
        is ChatOffer.SetUp -> settingUp = offer.file
        ChatOffer.Update -> update()
    }
}

/** The question before the agent in the Terminal is given the extension of Moonship's that it needs to go back there: which file it goes into, on
 * the computer the agent runs on. */
@Composable
internal fun SetUpQuestion(room: ChatRoom) {
    val file = room.settingUp ?: return
    val agent = room.agentName()
    AskBeside(t(R.string.there_set_up_title, agent), listOf(Answer(t(R.string.there_set_up_go), "set-up-go", danger = false, enabled = room.there) { room.setUp() }),
        { room.settingUp = null }, tag = "set-up", lines = listOf(t(R.string.there_set_up_file, agent) + "\n" + file, t(R.string.there_set_up_loads, agent)))
}
