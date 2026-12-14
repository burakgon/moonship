package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

/** A capture can outlive the web tab, connection or current terminal.
 * Local sharing still works, but remote actions require the original host. */
internal class PreviewTarget(val host: Computer) {
    val profile = host.profile
    private val link = host.connectionId
    private val account = host.accountKey
    private val source = host.selectedSession?.let(::Target)
    private val folder = source?.session?.facts?.folder
    val agent = VisualDestination.on(host)
    val upload get() = host.interactive && link == host.connectionId && account == host.accountKey &&
        profile.sameTarget(host.profile) && host.canUseFiles
    val terminal get() = source?.takeIf { upload && it.selected && it.session.facts.folder == folder }?.session
    val canInsert get() = terminal?.acceptsInput == true
}

internal class MediaReview(val file: Attachment, val summary: String, val note: String, val upload: Boolean)
internal class MediaReceipt(val reference: FileReference, val summary: String)

/** The confirm sheet owns a private snapshot. Share and Upload always
 * consume those same reviewed bytes, never the live page or mutable marks. */
internal sealed class PreviewPage(val destination: PreviewTarget) : TaskPanel(), PrivatePanel {
    var review by mutableStateOf<MediaReview?>(null)
        private set
    var receipt by mutableStateOf<MediaReceipt?>(null)
        private set
    var transferred by mutableLongStateOf(0L)
        private set
    val idle get() = !busy && review == null && receipt == null
    protected abstract suspend fun stage(context: Context, upload: Boolean): MediaReview

    fun prepare(upload: Boolean) {
        if (!idle || upload && !destination.upload) return
        transferred = 0L
        run(onError = { problem = R.string.media_create_failure }) {
            val result = try {
                stage(destination.host.app, upload)
            } catch (_: OutOfMemoryError) {
                throw LinkException(Failure.Overflow)
            }
            try {
                currentCoroutineContext().ensureActive()
                if (upload && !destination.upload) problem = R.string.target_changed
                else review = result
            } finally {
                if (review !== result) result.file.close()
            }
        }
    }

    fun share(context: Context, value: MediaReview) {
        if (review !== value || value.upload || busy) return
        run {
            value.file.export(context).use { document ->
                currentCoroutineContext().ensureActive()
                if (review === value) document.present(context, true, value.note)
            }
            releaseReview()
        }
    }

    fun upload(value: MediaReview) {
        if (review !== value || !value.upload || busy || !destination.upload) return
        transferred = 0L
        run(onError = {
            releaseReview()
            problem = R.string.media_uncertain
        }) {
            val name = value.file.upload(destination.host) { bytes ->
                scope.launch { if (review === value) transferred = bytes }
            }
            if (!destination.upload || review !== value) throw LinkException(Failure.Conflict)
            receipt = MediaReceipt(FileReference(name, value.file.name), value.summary)
            releaseReview()
        }
    }

    private fun releaseReview() {
        review?.file?.close()
        review = null
    }

    fun dismiss() {
        if (busy) return
        releaseReview()
        receipt = null
        problem = null
    }

    fun addToDraft(fleet: Fleet, value: MediaReceipt) {
        val agent = destination.agent
        if (value !== receipt || agent == null || !agent.valid || fleet.panel !== this) return
        try {
            agent.compose(fleet, value.summary, value.reference)
        } catch (error: LinkException) {
            problem = if (error.failure == Failure.Overflow) R.string.attach_long else R.string.target_changed
        }
    }

    fun paste(fleet: Fleet, value: MediaReceipt) {
        val terminal = destination.terminal ?: return
        if (value !== receipt || fleet.locked || fleet.panel !== this || !terminal.acceptsInput) return
        if (terminal.paste(value.reference.quoted + " ")) fleet.show(terminal.host, terminal.id)
        else problem = R.string.target_changed
    }

    override fun hide() {
        if (busy && review?.upload == true) problem = R.string.media_uncertain
        cancelTask()
        releaseReview()
        receipt = null
    }

    override fun close() {
        hide()
        super.close()
    }
}
