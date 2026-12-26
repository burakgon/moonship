package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.UpdateAbility
import com.bgnresearch.moonship.bridge.VersionReading
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withTimeoutOrNull

/** The versions of what is on a computer, of its agents and of its own Moonship, as it told them last. What was read stays while it is read again, and while the computer
 * is away. */
internal class VersionBook(private val host: Computer) {
    /** What it can do of this; none until it was asked. */
    var ability by mutableStateOf<UpdateAbility?>(null)
        private set
    /** By profile, and by [VersionReading.MOONSHIP]. */
    val readings = mutableStateMapOf<String, VersionReading>()
    /** All of it came once: until then there may be more than what is here. */
    var whole by mutableStateOf(false)
        private set
    /** It was asked last and did not answer. */
    var failed by mutableStateOf(false)
        private set
    /** When it was read last, by this phone's clock since its start; none where that is not true any more. */
    var readAt by mutableStateOf<Long?>(null)
        private set
    private var underWay by mutableIntStateOf(0)
    val reads get() = underWay > 0

    /** So many questions at once: for each of them the computer starts a program. */
    private val turns = Semaphore(3)
    private var going: Job? = null
    private var anew = false

    /** Reads all of it. Two that ask side by side ask once. [fresh]: also what the computer read itself in the last hour. It goes on where whoever asked is gone. */
    suspend fun read(fresh: Boolean = false) {
        going?.takeIf { it.isActive && (anew || !fresh) }?.let { return it.join() }
        going?.cancel()
        anew = fresh
        val job = host.scope.launch {
            underWay++
            try {
                failed = !fetch(fresh)
                if (!failed) {
                    whole = true
                    readAt = SystemClock.elapsedRealtime()
                }
            } finally {
                underWay--
            }
        }
        going = job
        job.join()
    }

    private suspend fun fetch(fresh: Boolean): Boolean = coroutineScope {
        // Its list says whether it has profiles at all: a computer of before them does not know the question.
        withTimeoutOrNull(LISTED) { snapshotFlow { host.projects.known || host.projects.legacy || !host.interactive }.first { it } }
        if (!host.interactive) return@coroutineScope false
        if (host.board.able) launch { host.said(Request.coreVersion())?.let { host.coreVersion = it.trim().take(32) } }
        if (host.agentProfiles == null) {
            ability = UpdateAbility()
            return@coroutineScope true
        }
        val told = host.said(Request.profiles()) ?: return@coroutineScope false
        AgentProfile.answer(told)?.let(host.projects::profilesRead)
        val can = UpdateAbility.answer(told) ?: return@coroutineScope false
        ability = can
        val names = buildList {
            if (can.moonship) add(VersionReading.MOONSHIP)
            if (can.versions) for (profile in host.agentProfiles.orEmpty()) add(profile.id)
        }
        readings.keys.retainAll(names.toSet())
        names.isEmpty() || names.map { name -> async { one(name, fresh) } }.awaitAll().any { it }
    }

    private suspend fun one(name: String, fresh: Boolean): Boolean = turns.withPermit {
        val reading = host.said(Request.versions(name, fresh))?.let(VersionReading::of) ?: return@withPermit false
        readings[name] = reading
        true
    }

    /** An update of these [names] is done, and [version] is what is there now: that is known at once, and then as the computer tells it. */
    fun brought(names: List<String>, version: String) {
        val here = names.filter { name -> readings[name]?.let { readings[name] = it.brought(version) } != null }
        host.scope.launch { for (name in here) one(name, fresh = true) }
    }

    /** Its Moonship is [version] now, which may know more than the one before: all of it is read anew. */
    fun renewed(version: String) {
        if (version.isNotEmpty()) host.coreVersion = version
        readings[VersionReading.MOONSHIP]?.let { readings[VersionReading.MOONSHIP] = it.brought(version) }
        readAt = null
    }

    fun clear() {
        going?.cancel()
        ability = null
        readings.clear()
        whole = false
        failed = false
        readAt = null
    }

    private companion object {
        /** So long the computer's list is waited for, in ms. */
        const val LISTED = 10_000L
    }
}

/** What is known of a version once an update brought [version]; none said where it did not say which. */
internal fun VersionReading.brought(version: String): VersionReading {
    val now = version.ifEmpty { newest }
    return copy(installed = now, state = if (newest.isNotEmpty() && olderThan(now, newest)) VersionReading.State.Behind else VersionReading.State.Current, said = "")
}
