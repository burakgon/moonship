package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONObject

/** A workspace's pull request on the phone (part `pr`, 0.29): `pull-page` reads it, `pull-log` a failed check's log,
 * `pull-ask` what goes to the agent, `pull-do` reruns, resolves a thread and merges, `pull-watch` opens or closes the eye. [of]: whose it is, the
 * workspace's own or that of one of its repositories, by its id. [link]: where it is on GitHub, as far as whatever led here knew. */
internal class PullPage(val host: Computer, val ws: WorkspaceInfo, private val number: Long? = null, val of: String = ws.id, private val link: String = "") : TaskPanel() {
    private var shows by mutableStateOf<JSONObject?>(null)
    /** As GitHub told it last. What it says of how it stands is said in Changes and in the list too. */
    var pull: JSONObject?
        get() = shows
        private set(told) {
            shows = told
            told?.whole("number")?.let { host.ships.saw(of, it, told.text("state")) }
        }
    var read by mutableStateOf(false)
        private set
    var untold by mutableStateOf("")
        private set
    var outside by mutableStateOf(0L)
        private set
    var words by mutableStateOf<String?>(null)
    /** What was done, in the quiet ink: "The checks run again.", "Handed to the agent." */
    var told by mutableStateOf<String?>(null)
        private set
    /** Whether the computer tells the agent of failed checks and new comments by itself; null from a computer that cannot. */
    var watch by mutableStateOf<Boolean?>(null)
        private set
    /** The eye as it was just turned, until the page is read again. */
    var watching by mutableStateOf<Boolean?>(null)
        private set
    val logs = mutableStateMapOf<String, JSONObject>()
    var merging by mutableStateOf(false)
    /** 0.31: the tab shown (conversation, files, checks, commits), and what `pull-more` tells (files, commits, the reader's). */
    var tab by mutableStateOf("conversation")
    var more by mutableStateOf<JSONObject?>(null)
        private set
    /** `pull-more` is asked and not answered yet. */
    var readingMore by mutableStateOf(false)
        private set
    /** Why `pull-more` was not had: an older computer's words. */
    var moreWords by mutableStateOf<String?>(null)
        private set
    var hideViewed by mutableStateOf(false)
    /** What is typed under each thread, and for the whole request; kept while the page is. */
    val replies = mutableStateMapOf<String, String>()
    var comment by mutableStateOf("")
    /** The sheet open over the page: review (with its kind), request, edit, close, or a line of a file. */
    var asking by mutableStateOf<String?>(null)
    var linePath by mutableStateOf<String?>(null)
    override val subject get() = subject(host, of, number)
    override val unsent get() = comment.isNotBlank() || replies.values.any { it.isNotBlank() }
    private val api = ProjectDirectory(host::request)
    private val id get() = of
    val shown get() = pull?.whole("number")?.takeIf { it > 0 }
    /** What is known of it without its page: what the computer noted, else what led here. */
    val known: PullNote? get() = host.board.pull(id)?.takeIf { number == null || it.number == number }
        ?: number?.let { PullNote(it, "", "", conflict = false, link = link, of = id) }

    /** It by its number, after the name of its repository where the workspace has several: "web #12". */
    val called: String? get() = shown?.let { number -> listOfNotNull(ws.called(of), "#$number").joinToString(" ") }

    /** The open ones that go with it, from a branch of the same name in another repository of the workspace. */
    val beside: List<Repositories.Request> get() =
        pull?.text("branch", 200)?.takeIf { it.isNotEmpty() }?.let { host.ships.repositories(ws.id)?.requests(of, it) }.orEmpty()

    /** Goes to one that goes with it; back, where this page was opened from there. */
    fun go(fleet: Fleet, to: Repositories.Request) {
        val pages = fleet.pages(fleet.tab)
        val before = pages.getOrNull(pages.indexOf(this) - 1) as? PullPage
        if (before != null && before.host === host && before.of == to.id && (before.shown ?: before.number) == to.number) fleet.back()
        else fleet.open(PullPage(host, ws, to.number, to.id))
    }

    fun load() = act { refresh() }

    private suspend fun refresh() {
        take(api.answer(*listOfNotNull("pull-page", id, (shown ?: number)?.toString()).toTypedArray()))
        readMore()
    }

    /** The files with what the reader viewed, the commits and the reader's own: asked after the page, quietly. */
    fun readMore() {
        val n = shown ?: return
        scope.launch {
            readingMore = true
            try {
                more = api.answer("pull-more", id, n.toString())
                moreWords = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                moreWords = host.wordsOf(error)
            } finally {
                readingMore = false
            }
        }
    }

    private suspend fun doing(vararg words: String) {
        val n = shown ?: return
        pull = api.answer("pull-do", id, n.toString(), *words).optJSONObject("pull") ?: pull
    }

    /** An answer under a thread, sent; the field empties. */
    fun reply(thread: String, text: String) = act {
        if (thread.isEmpty() || text.isBlank()) return@act
        doing("reply", thread, text)
        replies.remove(thread)
    }

    /** A comment on the whole request. */
    fun comment(text: String) = act {
        if (text.isBlank()) return@act
        doing("comment", text)
        comment = ""
    }

    /** Review: approve, comment or request-changes, with the line comments added before it. */
    fun review(kind: String, text: String) = act {
        doing("review", kind, text)
        asking = null
        readMore()
    }

    fun request(login: String) = act {
        if (login.isBlank()) return@act
        doing("request", login.trim().removePrefix("@"))
        asking = null
    }

    fun ready(on: Boolean) = act { doing(if (on) "ready" else "draft") }

    fun close(on: Boolean) = act {
        doing(if (on) "close" else "reopen")
        asking = null
    }

    fun edit(title: String, body: String) = act {
        doing("edit", title, body)
        asking = null
    }

    fun viewed(path: String, on: Boolean) = act {
        doing("viewed", path, if (on) "on" else "off")
        readMore()
    }

    /** A comment on a line of a file: into the review to come ([add]), or alone at once. */
    fun line(path: String, line: Long, add: Boolean, text: String) = act {
        if (text.isBlank() || line <= 0) return@act
        doing("line", path, line.toString(), "right", if (add) "add" else "now", text)
        linePath = null
        readMore()
    }

    /** What a `pull-page` answer says, shown; also for the pictures, which give it a page as a computer tells one. */
    @androidx.annotation.VisibleForTesting
    internal fun take(answer: JSONObject) {
        words = null
        pull = answer.optJSONObject("pull")
        untold = answer.text("untold", 1000)
        outside = answer.whole("outside")
        watch = answer.opt("watch") as? Boolean
        read = true
    }

    private fun act(work: suspend () -> Unit) = run({ words = host.wordsOf(it); read = true }) { words = null; told = null; work() }

    fun rerun(failed: Boolean) = act {
        val n = shown ?: return@act
        pull = api.answer("pull-do", id, n.toString(), "rerun", if (failed) "failed" else "all").optJSONObject("pull") ?: pull
        told = host.app.getString(R.string.pull_rerun_done)
    }

    /** Marks a review thread answered on GitHub. */
    fun resolve(thread: String) = act {
        val n = shown ?: return@act
        if (thread.isEmpty()) return@act
        pull = api.answer("pull-do", id, n.toString(), "resolve", thread).optJSONObject("pull") ?: pull
    }

    /** Opens or closes the eye: the computer then tells the workspace's agent of failed checks, new comments and a conflict
     * by itself, once for each change. */
    fun watch(on: Boolean) = act {
        watching = on
        try {
            api.answer("pull-watch", id, if (on) "on" else "off")
            refresh()
        } finally {
            watching = null
        }
    }

    fun merge(method: String) = act {
        val page = pull ?: return@act
        val n = shown ?: return@act
        merging = false
        pull = api.answer("pull-do", id, n.toString(), "merge", method, page.text("head")).optJSONObject("pull") ?: pull
    }

    fun log(job: String) {
        if (job in logs) return
        scope.launch {
            try {
                logs[job] = api.answer("pull-log", id, job)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                logs[job] = JSONObject().put("error", host.wordsOf(error))
            }
        }
    }

    fun hand(fleet: Fleet, vararg what: String) = act {
        val n = shown ?: return@act
        val text = api.answer("pull-ask", id, n.toString(), *what).text("text", 200_000)
        // A computer that put it into the agent's field itself says no text.
        if (text.isBlank()) told = host.app.getString(R.string.pull_handed) else handToAgent(fleet, host, ws, text)
    }

    companion object {
        fun subject(host: Computer, of: String, number: Long?) = listOf("pull", host, of, number)
    }
}
