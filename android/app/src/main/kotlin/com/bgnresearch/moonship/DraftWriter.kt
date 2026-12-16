package com.bgnresearch.moonship

import androidx.compose.runtime.*
import java.util.UUID
import kotlinx.coroutines.*

/** The generation is a nonsecret identifier. Its independent Keystore key
 * and protected record are both retired when recovery is disabled. */
internal class DraftCenter(app: MoonshipApp, val scope: CoroutineScope) {
    private val preferences = app.settings.file
    var generation by mutableStateOf(preferences.getString("draft-generation", null))
        private set
    var busy by mutableStateOf(false)
        private set
    var problem by mutableStateOf(false)
        private set
    val archive = DraftArchive(DeviceDrafts(app), generation)
    val enabled get() = generation != null
    val pending = mutableSetOf<DraftWriter>()

    // A draft waits where it was written: recovery is always on since 0.17.
    init { if (generation == null) configure(true) }

    // KTX edit(commit = true) discards the boolean required to confirm recovery is enabled.
    @android.annotation.SuppressLint("UseKtx")
    fun configure(enabled: Boolean) {
        if (busy) return
        busy = true
        problem = false
        val next = if (enabled) UUID.randomUUID().toString() else null
        generation = null
        pending.toList().forEach { it.drop() }
        scope.launch {
            try {
                archive.reset(next)
                check(withContext(Dispatchers.IO) {
                    preferences.edit().putString("draft-generation", next).commit()
                })
                generation = next
            } catch (_: Exception) {
                problem = true
            } finally { busy = false }
        }
    }

    fun forget(id: String) {
        pending.filter { it.owner()?.computer == id }.forEach { it.drop() }
        scope.launch {
            try { archive.forget(id) } catch (_: Exception) { problem = true }
        }
    }

    fun flush() { pending.toList().forEach { it.flush() } }
}

internal class DraftWriter(val center: DraftCenter, val owner: () -> DraftScope?) {
    private data class Change(
        val token: String, val note: SavedDraft, val revision: Long, val overflow: Boolean,
    )

    private var id: String? = null
    private var serial = 0L
    private var pending: Change? = null
    private var wake: Job? = null
    var problem by mutableStateOf<Int?>(null)
        private set

    private fun prepare(body: DraftBody): Change? {
        val generation = center.generation ?: return null
        if (body.text.isEmpty() && id == null) return null
        val binding = owner() ?: return null
        val key = id ?: UUID.randomUUID().toString().also { id = it }
        val overflow = !body.fits
        val saved = SavedDraft(key, center.archive.launch, binding, System.currentTimeMillis(),
            if (overflow) DraftBody("") else body)
        return Change(generation, saved, ++serial, overflow)
    }

    fun schedule(body: DraftBody, immediate: Boolean = false) {
        val next = prepare(body) ?: return
        drop()
        pending = next
        center.pending += this
        if (immediate || body.text.isEmpty()) flush()
        else wake = center.scope.launch {
            delay(325)
            flush()
        }
    }

    fun drop() {
        wake?.cancel()
        wake = null
        pending = null
        center.pending -= this
    }

    private suspend fun persist(item: Change) {
        try {
            center.archive.store(item.token, item.note, item.revision)
            if (serial == item.revision) problem = if (item.overflow) R.string.draft_oversize else null
        } catch (_: Exception) {
            if (serial == item.revision) problem = R.string.draft_failed
        }
    }

    fun flush() {
        val change = pending ?: return
        drop()
        center.scope.launch { persist(change) }
    }

    suspend fun beforeSend(body: DraftBody) {
        val change = prepare(body) ?: return
        drop()
        withContext(NonCancellable) { persist(change) }
    }

    suspend fun claim(generation: String, item: SavedDraft, apply: (DraftBody) -> Boolean): Boolean {
        if (generation != center.generation || item.owner != owner()) return false
        val next = UUID.randomUUID().toString()
        val version = ++serial
        return withContext(NonCancellable) {
            center.archive.claim(generation, item, next, version) valid@{
                if (generation != center.generation || owner() != item.owner || serial != version) return@valid false
                val before = id
                drop()
                id = next
                apply(item.body).also { if (!it) id = before }
            }
        }
    }
}
