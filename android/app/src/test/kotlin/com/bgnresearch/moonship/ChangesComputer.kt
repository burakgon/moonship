package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.bridge.Shipping
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject

/** A key as a computer gives one, for whatever it is. */
internal val KEY = "ab".repeat(32)

/** What a computer says of a workspace: a branch with a remote where nothing waits, and what [fields] say of it instead. */
internal fun told(fields: String = ""): String {
    val answer = JSONObject("""{"version":1,"workspace":"w","branch":"topic","head":"${"a".repeat(40)}","base":"main","files":0,"added":0,"removed":0,
        "linesComplete":true,"ahead":0,"published":false,"remote":"origin","target":"topic","repo":"team/shop","refresh":false,"checked":false,"next":"none",
        "reason":"","step":"none"}""")
    val more = JSONObject("{$fields}")
    for (name in more.keys()) answer.put(name, more.get(name))
    return answer.toString()
}

/** The same as the app reads it. */
internal fun ship(fields: String = ""): ShipStatus = read(told(fields))

/** The same from a Moonship of before the steps, which says only what is [next]. */
internal fun shipBefore(next: String, fields: String = ""): ShipStatus = read(JSONObject(told(fields)).put("next", next).apply { remove("step") }.toString())

private fun read(answer: String): ShipStatus = runBlocking { requireNotNull(Shipping { Reply.Text(answer) }.status("w")) }

/** A changed file as the computer lists it. */
internal fun changed(path: String, staged: Boolean = false, unstaged: Boolean = !staged, status: String = "M", from: String = "") =
    """{"path":"$path","from":"$from","status":"$status","staged":$staged,"unstaged":$unstaged,"added":3,"removed":1}"""

/** A commit as the computer lists it; [pushed] is none where it does not say. */
internal fun own(subject: String, pushed: Boolean?) =
    """{"key":"${subject.encodeToByteArray().joinToString("") { "%02x".format(it) }.padEnd(64, '0')}","subject":"$subject","time":1797000000${if (pushed == null) "" else ""","pushed":$pushed"""}}"""

/** The branch's own commits. */
internal fun commits(vararg rows: String, more: Boolean = false) = """"commits":{"key":"$KEY","list":[${rows.joinToString(",")}],"more":$more,"added":0,"removed":0}"""

/** A computer with one workspace, unless it lists other [rows]. It answers what Changes asks of it with [answers], by the first word of what is asked;
 * none holds the answer back until [release], and what is no object is why it refused. */
internal open class ChangesComputer(override val scope: CoroutineScope, val answers: MutableMap<String, (List<String>) -> String?>, private val words: WorkWords) :
    ChangesDesk {
    private class Look {
        val there = CompletableDeferred<Unit>()
        var job: Job? = null
    }
    private val ships = mutableStateMapOf<String, ShipStatus>()
    private val looks = HashMap<String, Look>()
    private val books = HashMap<String, ChangesBook>()
    private var gate = CompletableDeferred<Unit>()
    private val failures = mutableStateMapOf<String, Say>()
    private val asked = ArrayList<List<String>>()
    val item = WorkspaceInfo("w", "shop", "/shop", "draw-less", "/shop/draw-less", "topic", listOf(1), git = true, deletable = true)
    protected open val rows get() = listOf(item)
    var working by mutableStateOf(false)

    /** What this phone was told to keep last. */
    var kept: String? = null
        private set
    override var ready by mutableStateOf(true)
    override val computer = "Office"
    val book get() = book("w")

    override suspend fun request(command: Request): Reply {
        val words = spoken(command)
        asked += words
        while (true) {
            val answer = (answers[words.first()] ?: throw LinkException(Failure.Remote, "Unknown Projects command."))(words)
            if (answer == null) {
                gate.await()
                continue
            }
            if (!answer.startsWith('{')) throw LinkException(Failure.Remote, answer)
            return Reply.Text(answer)
        }
    }

    /** Answers what was held back. */
    fun release() {
        gate.complete(Unit)
        gate = CompletableDeferred()
    }

    /** What was asked with [word], in order. */
    fun asked(word: String) = asked.filter { it.first() == word }

    override fun row(workspace: String) = rows.holding(workspace)
    override fun book(workspace: String) = books.getOrPut(workspace) { ChangesBook(this, workspace, wordsOf(workspace)) }
    protected open fun wordsOf(workspace: String) = words
    override fun several(workspace: String): Repositories? = null
    override fun ship(workspace: String) = ships[workspace]
    override fun failure(workspace: String) = failures[workspace]
    override fun asksGitHub(workspace: String) = false
    override fun list() {}
    override fun look(workspace: String, github: Boolean, again: Boolean) {
        val before = looks[workspace]
        if (before != null && !again || !ready) return
        val next = Look().also { looks[workspace] = it }
        before?.job?.cancel()
        next.job = scope.launch {
            val api = Shipping(::request)
            try {
                val local = requireNotNull(api.status(workspace))
                tell(local, workspace)
                next.there.complete(Unit)
                if (github && local.refresh) tell(requireNotNull(api.status(workspace, refresh = true)), workspace)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failures[workspace] = words(error)
                several(workspace)?.missed(workspace)
            } finally {
                next.there.complete(Unit)
                if (looks[workspace] === next) looks.remove(workspace)
            }
        }
    }
    override fun retry(workspace: String) {
        look(workspace, github = false, again = true)
        if (workspace in looks) failures.remove(workspace)
    }
    override suspend fun looked(workspace: String) {
        while (true) (looks[workspace]?.takeUnless { it.there.isCompleted } ?: return).there.await()
    }
    override fun lose(workspace: String) {
        looks[workspace]?.job?.cancel()
        if (ships[workspace]?.git != false) tell(ShipStatus.gone(workspace), workspace)
    }
    override fun works(workspace: WorkspaceInfo) = working
    override fun words(error: Exception) = Say.theirs((error as? LinkException)?.detail ?: error.toString())
    override fun keep(words: WorkWords) {
        kept = words.json()?.toString()
    }

    /** The [workspace] is as [ship] says from now on. */
    fun tell(ship: ShipStatus, workspace: String = "w") {
        failures.remove(workspace)
        ships[workspace] = ship
        books[workspace]?.told()
        several(workspace)?.read(workspace, ship)
    }

    /** Has the page read what is there. */
    suspend fun read() {
        book.refresh()
        book.settled()
    }

    /** Waits until it is [so]. */
    suspend fun until(so: () -> Boolean) = withTimeout(5_000) {
        while (!so()) {
            Snapshot.sendApplyNotifications()
            delay(5)
        }
    }

    /** Waits until what the book was asked is done. */
    suspend fun done() = until { book.step == null }

    /** Lets what follows a change by itself follow. */
    suspend fun follow() {
        Snapshot.sendApplyNotifications()
        delay(30)
    }
}

/** What stands in a request, word by word. */
internal fun spoken(request: Request): List<String> {
    val frame = ByteBuffer.wrap(Request::class.java.getDeclaredField("frame").apply { isAccessible = true }.get(request) as ByteArray).order(ByteOrder.LITTLE_ENDIAN)
    frame.position(5)
    return List(frame.getInt()) { ByteArray(frame.getInt()).also { word -> frame.get(word) }.decodeToString() }
}

/** What a computer's changes do with these [answers]. What the book keeps going ends with the [test]. */
internal fun withChanges(vararg answers: Pair<String, (List<String>) -> String?>, words: WorkWords = WorkWords(), test: suspend ChangesComputer.() -> Unit) = runBlocking<Unit> {
    val job = Job(coroutineContext[Job])
    try {
        ChangesComputer(CoroutineScope(coroutineContext + job), mutableMapOf(*answers), words).apply { book }.test()
    } finally {
        job.cancel()
    }
}
