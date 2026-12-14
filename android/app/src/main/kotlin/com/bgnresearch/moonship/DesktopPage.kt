package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.SystemClock
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.*
import com.bgnresearch.moonship.bridge.ChromiumAction.Page as Command
import java.lang.ref.WeakReference
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

internal class DesktopReport(
    val kind: ChromiumReport? = null, val body: String = "", val nodes: List<ChromiumNode> = emptyList(),
) {
    var query by mutableStateOf("")
    var editing by mutableStateOf<ChromiumNode?>(null)
    var text by mutableStateOf("")
    var reviewing by mutableStateOf(false)

    fun select(node: ChromiumNode?) {
        text = ""
        reviewing = false
        editing = node
    }

    companion object {
        fun format(text: String): String {
            val value = if (text.length > 128 * 1024) text else try {
                when (text.firstOrNull()) {
                    '[' -> JSONArray(text).toString(2)
                    '{' -> JSONObject(text).toString(2)
                    else -> text
                }
            } catch (_: JSONException) { text }
            val limit = 128 * 1024
            return if (value.length > limit) value.take(limit) + "\n…" else value
        }
    }
}

/** The temporary browser Helper has one owner. Losing the source, the
 * verified login or the visible tool invalidates every reviewed action. */
internal class DesktopPage(val source: Session) : TaskPanel(), PrivatePanel {
    private val target = Target(source)
    val host = target.host
    private val account = host.accountKey
    private val profile = host.profile
    private val bridge = host.bridge
    private var generation = 0L
    private var keeper: Job? = null
    private var timer: Job? = null
    private var preview = WeakReference<Panel>(null)
    private var browser by mutableStateOf<DesktopBrowser?>(null)
    val available get() = target.selected && host.canUseSSH && profile.sameTarget(host.profile) &&
        host.accountKey == account && host.bridge === bridge && bridge?.active == true && !source.ended
    val connected get() = browser?.connected == true
    val helper get() = browser?.helper
    var rows by mutableStateOf<List<ChromiumPage>>(emptyList())
        private set
    var selected by mutableStateOf<ChromiumPage?>(null)
        private set
    var photo by mutableStateOf<Bitmap?>(null)
        private set
    var full by mutableStateOf(false)
        private set
    var immersive by mutableStateOf(false)
    var menu by mutableStateOf(false)
    var detail by mutableStateOf<DesktopReport?>(null)
    var confirmRecording by mutableStateOf(false)
    var confirmLeave by mutableStateOf(false)
    var recording by mutableStateOf(false)
        private set
    var seconds by mutableIntStateOf(0)
        private set
    val enabled get() = available && connected && !busy
    private var recorded: ChromiumPage? = null

    init {
        scope.launch {
            snapshotFlow { available }.first { !it }
            hide()
        }
    }

    fun connect() {
        val link = bridge ?: return
        if (!available || browser != null || busy) return
        val token = ++generation
        run(onError = { error ->
            if (token == generation) problem = when (error.failure()) {
                Failure.Unsupported, Failure.Channel -> R.string.desktop_unavailable
                Failure.Keeper -> R.string.desktop_owner
                else -> error.failure().message()
            }
        }) {
            val ssh = host.service()
            val session = DesktopBrowser.connect(ssh, link, target.id, { host.bind(target.link, it) }) {
                generation == token && available
            }
            try {
                val pages = session.list()
                currentCoroutineContext().ensureActive()
                if (!session.connected) throw LinkException(Failure.Offline)
                rows = pages
                browser = session
                keeper = scope.launch {
                    while (session === browser) {
                        delay(40_000)
                        try { session.keepAlive() }
                        catch (cancelled: CancellationException) { throw cancelled }
                        catch (_: Exception) {
                            if (session === browser) { hide(); problem = R.string.desktop_closed }
                            break
                        }
                    }
                }
            } finally {
                if (browser !== session) session.close()
            }
        }
    }

    private fun execute(clear: Boolean = false, operation: suspend (DesktopBrowser) -> Unit) {
        val session = browser ?: return
        if (!enabled) return
        menu = false
        run(onError = { error ->
            if (clear) { photo = null; immersive = false }
            if (browser === session && !session.connected) hide()
            problem = when (error.failure()) {
                Failure.Conflict -> R.string.desktop_changed
                Failure.Remote -> R.string.desktop_failed
                else -> error.failure().message()
            }
        }) {
            operation(session)
        }
    }

    fun tabs() {
        if (recording) return
        execute { session ->
            detail = null
            selected = null
            photo = null
            immersive = false
            rows = session.list()
        }
    }

    private suspend fun refresh(
        session: DesktopBrowser, page: ChromiumPage, entire: Boolean, after: Long? = null,
    ) {
        if (after != null) delay((after + 48 - SystemClock.elapsedRealtime()).coerceAtLeast(0))
        rows = session.list()
        val latest = rows.singleOrNull { it.id == page.id }
        selected = latest
        if (latest == null) {
            stopTimer()
            throw LinkException(Failure.Conflict)
        }
        val bitmap = RemotePicture.decode(session.capture(latest, entire))
        currentCoroutineContext().ensureActive()
        if (!session.connected || browser !== session) throw LinkException(Failure.Offline)
        photo = bitmap
        full = entire
    }

    fun show(page: ChromiumPage, entire: Boolean = false) {
        if (rows.none { it === page } || recording && page.id != recorded?.id) return
        execute(clear = true) { session ->
            if (page !== selected) { photo = null; immersive = false }
            selected = page
            refresh(session, page, entire)
        }
    }

    fun inspect(kind: ChromiumReport?) {
        val page = selected ?: return
        if (photo == null) return
        execute { session ->
            detail = if (kind == null) DesktopReport(nodes = session.snapshot(page))
            else {
                val data = session.inspect(page, kind)
                DesktopReport(kind, withContext(Dispatchers.Default) { DesktopReport.format(data) })
            }
        }
    }

    fun perform(action: ChromiumAction, fleet: Fleet) {
        val page = selected ?: return
        if (!enabled || photo == null || fleet.panel !== this || fleet.locked) return
        if (action == Command.Record && (!confirmRecording || recording)) return
        if (action is ChromiumAction.Edit) {
            val editor = detail ?: return
            if (!editor.reviewing || action.node !== editor.editing || editor.text != action.value) return
        }
        if (action is ChromiumAction.Click && action.node !== detail?.editing) return
        confirmRecording = false
        detail = null
        execute(clear = true) { session ->
            session.perform(page, action)
            currentCoroutineContext().ensureActive()
            when (action) {
                Command.Record -> {
                    recorded = page
                    recording = true
                    seconds = 0
                    val start = SystemClock.elapsedRealtime()
                    timer = scope.launch {
                        while (recording && seconds < 58) {
                            delay(250)
                            seconds = ((SystemClock.elapsedRealtime() - start) / 1000).toInt()
                        }
                        while (recording && busy) delay(100)
                        if (recording) finishMovie(fleet)
                    }
                }
                Command.DevTools -> Unit
                else -> refresh(session, page, false, SystemClock.elapsedRealtime())
            }
        }
    }

    private fun showPreview(fleet: Fleet, child: PreviewPage) {
        preview = WeakReference(child)
        fleet.open(child)
    }

    fun mark(fleet: Fleet) {
        val bitmap = photo ?: return
        if (!enabled || recording || fleet.panel !== this) return
        menu = false
        immersive = false
        showPreview(fleet, MarkupPage(MarkupDraft(bitmap, host)))
    }

    private fun stopTimer() {
        recording = false
        recorded = null
        timer?.cancel()
        timer = null
    }

    fun finishMovie(fleet: Fleet) {
        val page = recorded ?: return
        if (!enabled || fleet.panel !== this || !recording) return
        stopTimer()
        execute { session ->
            val data = session.stopRecording(page)
            val clip = PageClip.fromDesktop(data, PreviewTarget(host))
            if (fleet.panel !== this || fleet.locked || browser !== session || !session.connected) {
                clip.close()
                return@execute
            }
            showPreview(fleet, MoviePage(clip, {}, null, ownsFile = true))
        }
    }

    fun back(fleet: Fleet) {
        when {
            detail != null -> detail = null
            immersive -> immersive = false
            recording -> confirmLeave = true
            selected != null && !busy -> tabs()
            else -> fleet.back()
        }
    }

    override fun keeps(overlay: Panel?) = overlay != null && preview.get() === overlay

    override fun hide() {
        generation++
        cancelTask()
        keeper?.cancel()
        keeper = null
        stopTimer()
        browser?.close()
        browser = null
        selected = null
        rows = emptyList()
        photo = null
        detail = null
        menu = false
        immersive = false
        confirmRecording = false
        confirmLeave = false
        preview.clear()
    }

    override fun close() { hide(); super.close() }
}
