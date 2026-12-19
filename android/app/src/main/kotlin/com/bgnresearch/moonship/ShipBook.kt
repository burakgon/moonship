package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.bridge.Shipping
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** What comes next for each workspace of one computer, as its last `ship`
 * answer said. The old answer stays until a new one is there; an answer for
 * another connection is dropped. Nothing reads while nobody looks. */
internal class ShipBook(private val host: Computer) {
    val answers = mutableStateMapOf<String, ShipStatus>()
    /** False once this computer said it has no `ship` (before 0.17). */
    var supported by mutableStateOf<Boolean?>(null)
        private set
    private val reading = mutableMapOf<String, Int>()
    private val checkedAt = mutableMapOf<String, Long>()
    private var serial = 0

    fun clear() {
        answers.clear()
        reading.clear()
        checkedAt.clear()
        supported = null
    }

    fun pull(workspace: String) = answers[workspace]?.pr

    /** For tests: act as a computer before 0.17, which has no `ship`. */
    @androidx.annotation.VisibleForTesting
    internal fun older() {
        answers.clear()
        reading.clear()
        supported = false
    }

    /** GitHub only when asked, and not more than once a minute unless an action was taken. */
    fun read(workspace: String, github: Boolean = false, force: Boolean = false) {
        if (workspace.isEmpty() || supported == false || !host.interactive || !host.profile.isBridge) return
        val bridge = host.bridge ?: return
        if (reading[workspace] != null && !force) return
        val ticket = ++serial
        reading[workspace] = ticket
        host.scope.launch {
            try {
                val api = Shipping(host::request)
                val local = api.status(workspace)
                // A read that began before a commit or push must not answer after it.
                if (host.bridge !== bridge || reading[workspace] != ticket) return@launch
                if (local == null) {
                    supported = false
                    return@launch
                }
                supported = true
                val before = answers[workspace]
                // What GitHub said stays while Git tells the same: same tip, files and commits.
                val same = before != null && before.checked && before.head == local.head && before.branch == local.branch &&
                    before.files == local.files && before.ahead == local.ahead && before.published == local.published
                // What only Git tells (0.29: the step, a merge that waits, the remote's commits) is always the newest.
                answers[workspace] = if (same) before!!.copy(added = local.added, removed = local.removed,
                    changes = local.changes, commits = local.commits, step = local.step, why = local.why, behind = local.behind,
                    baseNew = local.baseNew, baseFrom = local.baseFrom, rewritten = local.rewritten, paused = local.paused) else local
                val now = android.os.SystemClock.elapsedRealtime()
                val stale = now - (checkedAt[workspace] ?: Long.MIN_VALUE / 2) > 60_000
                if (local.refresh && (force || github && stale || before?.checked == true && !same)) {
                    checkedAt[workspace] = now
                    val remote = api.status(workspace, refresh = true)
                    if (host.bridge === bridge && remote != null && reading[workspace] == ticket) answers[workspace] = remote
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // The last answer stays; Changes shows the reason when it reads again.
            } finally {
                if (reading[workspace] == ticket) reading.remove(workspace)
            }
        }
    }
}
