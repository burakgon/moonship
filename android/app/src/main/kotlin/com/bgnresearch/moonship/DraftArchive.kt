package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.AgentAttempt
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.base64
import com.bgnresearch.moonship.bridge.fromBase64
import com.bgnresearch.moonship.bridge.sha256
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

internal enum class DraftKind { Command, NewAgent, Conversation }

internal data class DraftScope(val computer: String, val kind: DraftKind, val binding: String) {
    companion object {
        fun of(
            profile: Profile,
            terminal: Int,
            kind: DraftKind,
            shellMode: Mode = Mode.Shell,
            session: String = "",
        ): DraftScope? {
            val endpoint = profile.endpoint
            if (profile.own && endpoint.fingerprints.isEmpty() && profile.access == null && profile.link == null) return null
            val fields = mutableListOf(profile.id, profile.account, kind.name)
            if (profile.isBridge) {
                val identity = profile.greeting ?: return null
                if (terminal <= 0 || runCatching {
                        identity.installation.fromBase64().size == 16 && identity.keeper.fromBase64().size == 12
                    }.getOrDefault(false).not()
                ) return null
                fields += listOf(identity.installation, identity.keeper, terminal.toString())
            } else {
                if (kind != DraftKind.Command || !shellMode.multiplexer || !validSession(session) ||
                    endpoint.fingerprints.isEmpty()
                ) return null
                fields += listOf(shellMode.name, session) + endpoint.fingerprints.sorted()
            }
            return DraftScope(profile.id, kind, fields.joinToString("\u0000").encodeToByteArray().sha256().base64())
        }
    }
}

internal data class DraftBody(
    val text: String, val replyTo: String? = null, val attempt: AgentAttempt? = null, val start: Boolean = false,
    val after: String? = null,
    /** A command's: its field was open. */
    val open: Boolean = true,
    /** A command's: some of it was on its way to the program and may have arrived. */
    val sent: Boolean = false,
) {
    val fits get() = text.length <= LIMIT && text.toByteArray().let { it.size <= LIMIT && it.decodeToString() == text }
    override fun toString() = "DraftBody(redacted)"
    companion object { const val LIMIT = 64 * 1024 }
}

internal data class SavedDraft(
    val id: String,
    val launch: String,
    val owner: DraftScope,
    val date: Long,
    val body: DraftBody,
) {
    fun storage(): JSONObject {
        val row = JSONObject().put("id", id).put("launch", launch).put("computer", owner.computer)
            .put("kind", owner.kind.name).put("binding", owner.binding).put("date", date)
            .put("text", body.text).put("reply", body.replyTo).put("after", body.after)
        if (owner.kind == DraftKind.Command) row.put("open", body.open).put("sent", body.sent)
        val attempt = body.attempt?.takeIf { owner.kind != DraftKind.Command && it.message.body == body.text }
        if (attempt != null) {
            val message = attempt.message
            row.put("attempt", JSONObject()
                .put("parent", message.parent).put("target", message.target).put("program", message.program)
                .put("model", message.model).put("task", message.task).put("tab", message.tab)
                .put("start", body.start).put("reply", message.replyTo).put("after", message.after).put("key", attempt.key))
        }
        return row
    }

    override fun toString() = "SavedDraft(${owner.kind})"

    companion object {
        fun restored(row: JSONObject): SavedDraft {
            val kind = DraftKind.valueOf(row.getString("kind"))
            val owner = DraftScope(row.getString("computer"), kind, row.getString("binding"))
            val text = row.getString("text")
            val previous = row.optJSONObject("attempt")
            val attempt = previous?.let {
                require(kind != DraftKind.Command)
                // Old follow-ups lacked a receipt. Recover the text without restoring delivery authority.
                if (it.has("target") && !it.has("reply") && !it.has("after")) return@let null
                AgentAttempt(AgentMessage(
                    it.getInt("parent"), it.getString("program"), text, it.getBoolean("task"),
                    it.getString("model"), if (it.has("target")) it.getInt("target") else null,
                    it.optString("reply").ifEmpty { null }, it.getBoolean("tab"), it.optString("after").ifEmpty { null },
                ), it.getString("key"))
            }
            val value = DraftBody(text, row.optString("reply").ifEmpty { null }, attempt,
                previous?.optBoolean("start") == true, row.optString("after").ifEmpty { null },
                row.optBoolean("open", true), row.optBoolean("sent"))
            return SavedDraft(row.getString("id"), row.getString("launch"), owner, row.getLong("date"), value)
        }
    }
}

internal interface DraftStorage {
    suspend fun read(generation: String): String?
    suspend fun write(generation: String, text: String?)
    suspend fun erase(generation: String)
}

internal class DeviceDrafts(private val app: MoonshipApp) : DraftStorage {
    private fun vault(generation: String): Vault = Vault(app, UUID.fromString(generation))
    override suspend fun read(generation: String) = vault(generation).read("drafts")
    override suspend fun write(generation: String, text: String?) = vault(generation).write("drafts", text)
    override suspend fun erase(generation: String) = vault(generation).eraseDrafts()
}

/** Atomic changes are serialized for every activity in this process. A
 * pending write cannot recreate a forgotten computer or a disabled vault. */
internal class DraftArchive(
    private val storage: DraftStorage,
    initial: String? = null,
    private val now: () -> Long = System::currentTimeMillis,
) {
    val launch: String = UUID.randomUUID().toString()
    private val lock = Mutex()
    private var generation = initial
    private val revisions = mutableMapOf<String, Long>()
    private val forgotten = mutableSetOf<String>()

    suspend fun reset(next: String?) = lock.withLock {
        generation?.let { storage.erase(it) }
        generation = next
        revisions.clear()
        forgotten.clear()
    }

    private suspend fun read(token: String): List<SavedDraft> = withContext(Dispatchers.Default) {
        val value = storage.read(token) ?: return@withContext emptyList()
        require(value.toByteArray().size <= CAPACITY)
        val rows = JSONArray(value)
        require(rows.length() <= 32)
        List(rows.length()) { SavedDraft.restored(rows.getJSONObject(it)) }
    }

    private suspend fun write(token: String, rows: List<SavedDraft>) = withContext(Dispatchers.Default) {
        val json = if (rows.isEmpty()) null else JSONArray(rows.take(32).map(SavedDraft::storage)).toString()
        require(json == null || json.toByteArray().size <= CAPACITY)
        storage.write(token, json)
    }

    private fun fresh(item: SavedDraft) = item.date in (now() - LIFETIME)..(now() + 300_000L) &&
        item.body.text.isNotEmpty() && item.body.fits && item.owner.computer !in forgotten

    suspend fun recover(token: String, owner: DraftScope): List<SavedDraft> = lock.withLock {
        if (generation != token || owner.computer in forgotten) return@withLock emptyList()
        val rows = read(token)
        val kept = rows.filter(::fresh)
        if (kept.size != rows.size) write(token, kept)
        kept.filter { it.owner == owner && it.launch != launch }
    }

    suspend fun store(token: String, note: SavedDraft, revision: Long) = lock.withLock {
        if (generation != token || note.launch != launch || note.owner.computer in forgotten ||
            revision <= (revisions[note.id] ?: 0)
        ) return@withLock
        val remaining = read(token).filter { it.id != note.id && fresh(it) }
        write(token, if (fresh(note)) listOf(note) + remaining else remaining)
        revisions[note.id] = revision
    }

    suspend fun claim(
        token: String, previous: SavedDraft, id: String, revision: Long, apply: () -> Boolean = { true },
    ): Boolean = lock.withLock {
        if (generation != token || previous.launch == launch || previous.owner.computer in forgotten ||
            revision <= (revisions[id] ?: 0)
        ) return@withLock false
        val rows = read(token).filter(::fresh)
        if (previous !in rows || rows.any { it.id == id }) return@withLock false
        val current = previous.copy(id = id, launch = launch, date = now())
        write(token, listOf(current) + rows.filterNot { it.id == previous.id })
        if (!apply()) {
            write(token, rows)
            return@withLock false
        }
        revisions[previous.id] = Long.MAX_VALUE
        revisions[id] = revision
        true
    }

    suspend fun remove(token: String, item: SavedDraft) = lock.withLock {
        if (generation != token) return@withLock
        write(token, read(token).filter { it.id != item.id && fresh(it) })
        revisions[item.id] = Long.MAX_VALUE
    }

    suspend fun forget(computer: String) = lock.withLock {
        val token = generation ?: return@withLock
        forgotten += computer
        write(token, read(token).filter(::fresh))
    }

    companion object {
        const val LIFETIME = 7L * 86_400_000
        private const val CAPACITY = 8 * 1024 * 1024
    }
}
