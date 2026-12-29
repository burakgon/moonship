package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatLine
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.json.JSONObject

/** What is written in chats, kept for as long as a test goes on: what the phone has of it while the app is not there. */
internal class KeptWords : ChatStore {
    val held = HashMap<String, String>()
    override fun get(name: String) = held[name]
    override fun set(name: String, value: String?) { if (value.isNullOrEmpty()) held.remove(name) else held[name] = value }
    override fun names(prefix: String) = held.keys.filter { it.startsWith(prefix) }
}

/** The phone's side of a chat, put together as [ChatRoom] does: what is written there, and what the agent asks. Another one with the same
 * [store] is the app after it was ended and opened again. */
internal class ChatPhone(scope: CoroutineScope, files: File, val store: KeptWords = KeptWords(), follows: Boolean = false) {
    private val keep = ChatKeep(store, "ada", "9f", files, "first run")
    /** How much later it is than the clock of this machine says. */
    var later = 0L
    private val clock = { System.nanoTime() / 1_000_000 + later }
    val line = ChatLine(1, "test", "Ada's phone", meant = "9f".takeIf { follows })
    /** Why requests that were neither a message nor an answer did not go. */
    val refused = ArrayList<String>()
    /** The agent's own commands, or null until it told them. */
    var commands: List<JSONObject>? = listOf(JSONObject().put("name", "/bench"))
    val writing: ChatWriting = ChatWriting(line, keep, "Ada's phone", follows, scope, { asks.taking }, { asks.written(it) }, { Slash.agents(it, commands) },
        { away, why -> val card = away.card; if (card != null) asks.answered(card, why, away.request.optString("words")) else if (why != null) refused += why }, { "It was not sent." }, clock,
        pause = PAUSE, lull = LULL)
    val asks: ChatAsking = ChatAsking(line, keep, writing, scope, { "It was not sent." }, clock)
    /** What is said here instead of typed, as [ear] hears it. */
    val talk = Talk(writing.field, scope, clock, asks::speaks).also { asks.talk = it }
    val ear = MadeUpEar()
    /** What is done with those that wait and those that were not sent. */
    val taken = ChatTaken(line, writing, scope, clock)
    /** The files its answers name in plain words. */
    val linked = ChatLinked(line, scope)
    /** What the program in its Terminal is had to show. */
    val there = ChatThere(line, keep, writing, scope, LULL)
    /** What the agent has not processed, and Stop, which brings it back. */
    val unread = ChatUnread(line, writing, scope)
    val stops = ChatStop(line, scope, unread)
    private val back = ChatBack(line, scope, { there.answered(it); writing.rewound(it.optString("text"), emptyList()) }) { refused += it }
    fun goesBack(message: String) = back.go(message, files = false)
    /** The computer names [chat] for the Terminal: whether this one goes on with it. */
    fun goesOn(chat: String) = there.goesOn(chat, back.waits).also { if (it) line.meant = chat }

    init {
        writing.resume()
        writing.onSaid = taken::forget
        line.onChange = { change ->
            taken.told()
            asks.told(change)
            there.told()
            if (change.ready) {
                unread.ready()
                stops.ready()
                back.ready()
            }
            // Nothing that is told of a conversation that is over brings back what it asked.
            if (line.state?.phase == "ended") asks.end()
        }
        line.onEnd = {
            asks.rest()
            there.lost()
            stops.lost()
            back.lost()
        }
    }

    val words get() = writing.draft
    fun item(id: String) = line.item(id)!!
    /** Return, or the round button: what was written for the card over the field goes at once, and so does anything where none stands there. */
    fun sends() { if (!asks.waits(::sends)) asks.send(now = writing.instead != null || asks.card == null) }
    /** The no of the approval in sight is pressed. */
    fun refuses() = asks.deny(asks.card!!.item, "deny")
    /** The person presses the microphone. */
    fun talks() = talk.start(ear, "en-US")

    companion object {
        const val PAUSE = 60L
        const val LULL = 400L
    }
}

/** A chat in a test: its [program], and the phones that open it. */
internal class ChatCase(val scope: CoroutineScope, val program: ChatProgram, private val files: File) {
    fun phone(store: KeptWords = KeptWords(), follows: Boolean = false) = ChatPhone(scope, files, store, follows).also { program.connect(it.line) }
    /** Everything under way has come through, and no pause is still running. */
    suspend fun settled() = after(ChatPhone.PAUSE * 3)
    suspend fun soon() = after(ChatPhone.PAUSE / 6)
    /** On a busy computer the time can be over before what was asked has had its turn: so all that waits for one has it first. */
    private suspend fun after(time: Long) {
        delay(time)
        repeat(20) { yield() }
    }
}

/** Plays a chat whose program [can] do these. Nothing that was begun in it goes on afterwards. */
internal fun played(files: File, vararg can: String = arrayOf("queue", "steer", "move", "draft", "rewind"), block: suspend ChatCase.() -> Unit) = runBlocking<Unit> {
    val job = Job(coroutineContext[Job])
    val scope = CoroutineScope(coroutineContext + job)
    ChatCase(scope, ChatProgram(scope, *can), files).block()
    job.cancelChildren()
    job.complete()
}
