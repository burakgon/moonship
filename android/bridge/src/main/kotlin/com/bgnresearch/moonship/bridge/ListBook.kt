package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** One entry of the bell's list (0.29), kept by the Core of the computer where it happened: what finished, asks, failed,
 * a pull request's checks or a scheduled task. */
data class Notice(
    val number: Long,
    /** done, asks, failed, limit (a plan's stop: "Claude Code reached its 5-hour limit"), checks, tasks, and since 0.31
     * renewed (a limit that ran out renewed) and resets (a banked reset about to end); another word of a later version is kept
     * as it came. */
    val kind: String,
    val title: String,
    val body: String,
    /** The workspace and the Terminal a press goes to: "" and 0 for none. */
    val workspace: String,
    val terminal: Int,
    /** A web page a press opens, http or https; "" for none. */
    val link: String,
    /** Who it is from where no workspace names it: "From Terminal 4". */
    val about: String,
    /** When, in seconds since 1970 by its computer's clock. */
    val at: Long,
    val read: Boolean,
)

/** The bell's list as `moonship list notifications` answers it: newest first, how many are unread, and the revision that
 * changes with it (the Sidebar's tail tells the same revision, so a phone asks again only when it moved). */
data class Notices(val unread: Int, val revision: Long, val list: List<Notice>) {
    companion object {
        /** None where the answer is not a list of version 1; an entry that does not read is left out, the rest stand. */
        fun of(text: String): Notices? {
            val json = try {
                boundedJson(text.encodeToByteArray(), 4 * MIB) as? JSONObject
            } catch (_: Exception) {
                null
            } ?: return null
            if (json.whole("version") != 1L) return null
            val rows = json.opt("notifications") as? JSONArray ?: return null
            val list = (0 until minOf(rows.length(), 500)).mapNotNull { at ->
                val row = rows.opt(at) as? JSONObject ?: return@mapNotNull null
                val number = row.whole("number") ?: return@mapNotNull null
                val title = (row.opt("title") as? String)?.takeIf { it.isNotBlank() } ?: return@mapNotNull null
                Notice(
                    number, (row.opt("kind") as? String).orEmpty().take(32), title.take(200), (row.opt("body") as? String).orEmpty().take(1000),
                    (row.opt("workspace") as? String).orEmpty().take(64), row.whole("terminal")?.takeIf { it in 1..Int.MAX_VALUE.toLong() }?.toInt() ?: 0,
                    (row.opt("link") as? String).orEmpty().takeIf { it.startsWith("https://") || it.startsWith("http://") }.orEmpty().take(2000),
                    (row.opt("about") as? String).orEmpty().take(200), row.whole("at") ?: 0, row.opt("read") == true,
                )
            }
            return Notices(json.whole("unread")?.toInt()?.coerceIn(0, 1_000_000) ?: list.count { !it.read }, json.whole("revision") ?: 0, list)
        }
    }
}

/** What a person asked of the list was refused, in the Core's words: "It asks you. Answer it, or snooze it." */
class ListRefusal(val words: String) : Exception(words)

/** The list's requests (`Request::List`, tag 130, 0.29): put a row away or bring it back, mute it, read the bell. Only for a
 * computer whose Sidebar tells the list ([Sidebar.list]): an older Core does not know the tag. */
class ListBook(private val wire: suspend (Request) -> Reply) {
    /** What the Core refuses comes over a Bridge as its failure: here it is an answer like another. */
    private suspend fun send(request: Request): Reply = try { wire(request) } catch (refused: LinkException) {
        if (refused.failure == Failure.Remote) Reply.Failed(refused.detail.orEmpty()) else throw refused
    }

    /** Whether the computer takes the kinds this phone knows (0.31); a Core before them refuses the longer words once, and
     * is asked without them from then on. */
    var namesKinds = true
        private set

    /** Asks with `kinds` and the words this phone knows, and again without where a Core of before 0.31 refuses them. */
    private suspend fun withKinds(vararg words: String): Reply {
        if (namesKinds) {
            val reply = send(Request.list(*words, "kinds", KINDS))
            if (reply !is Reply.Failed || !reply.reason.startsWith("moonship list rows")) return reply
            namesKinds = false
        }
        return send(Request.list(*words))
    }

    /** `{"done":true}` where it was done, false where there was nothing to do; the Core's words where it refused. */
    private suspend fun act(vararg words: String): Boolean = when (val reply = send(Request.list(*words))) {
        is Reply.Text -> try {
            (boundedJson(reply.text.encodeToByteArray(), MIB) as? JSONObject)?.opt("done") == true
        } catch (_: Exception) {
            false
        }
        is Reply.Failed -> throw ListRefusal(reply.reason.take(400))
        else -> throw LinkException(Failure.Invalid)
    }

    suspend fun done(row: ListRow) = act("done", row.word)
    /** Until [until], in seconds since 1970 by this phone's clock: said as seconds from now, so another computer's clock
     * does not move it. */
    suspend fun snooze(row: ListRow, seconds: Long) = act("snooze", row.word, "+" + seconds.coerceIn(60, 365L * 24 * 3600))
    suspend fun archive(workspace: String) = act("archive", workspace)
    /** Back into the list: not done, awake, or out of the archive. */
    suspend fun restore(row: ListRow) = act("restore", row.word)
    suspend fun mute(row: ListRow, on: Boolean) = act("mute", row.word, if (on) "on" else "off")
    /** The conversation at rest in [terminal] waits as an answer nobody read does, until somebody looks at it (0.51). */
    suspend fun unseen(terminal: Int) = act("unseen", terminal.toString())
    suspend fun read(number: Long) = act("read", number.toString())
    suspend fun unread(number: Long) = act("unread", number.toString())
    suspend fun readAll(): Boolean = when (val reply = withKinds("read", "all")) {
        is Reply.Text -> try {
            (boundedJson(reply.text.encodeToByteArray(), MIB) as? JSONObject)?.opt("done") == true
        } catch (_: Exception) {
            false
        }
        is Reply.Failed -> throw ListRefusal(reply.reason.take(400))
        else -> throw LinkException(Failure.Invalid)
    }

    /** The list, with its own unread count of every kind this phone names: the Sidebar's counts the six of before 0.31. */
    suspend fun notices(): Notices? = when (val reply = withKinds("notifications")) {
        is Reply.Text -> Notices.of(reply.text)
        is Reply.Failed -> throw ListRefusal(reply.reason.take(400))
        else -> throw LinkException(Failure.Invalid)
    }
}

/** The kinds of notification this phone knows and shows (0.31), as `kinds` names them. */
const val KINDS = "done,asks,failed,checks,tasks,limit,renewed,resets"

/** A whole number of at least 0, or none. */
private fun JSONObject.whole(key: String): Long? = (opt(key) as? Number)?.let { n ->
    if (n is Int || n is Long) n.toLong().takeIf { it >= 0 } else null
}
