package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException

internal enum class BrowserTool { Address, Tabs, Tools, Settings, Save, Saved, CloseOthers }

internal class BrowserPage(
    val host: Computer, val once: ServerChoice? = null,
) : TaskPanel(), PrivatePanel {
    val browser = if (once == null) host.browser else WebBrowser(host, privateSession = true)
    val tab get() = browser.selected
    var tool by mutableStateOf<BrowserTool?>(null)
    var full by mutableStateOf(false)
    var search by mutableStateOf(false)
    val recorder = PageRecorder(scope)
    var recording by mutableStateOf<WebFrames?>(null)
    var replacingCapture by mutableStateOf<WebCapture?>(null)
    var picking by mutableStateOf<WebInspection?>(null)
    var inspection by mutableStateOf<WebInspection?>(null)
    var edit by mutableStateOf("")
    var replace by mutableStateOf<WebTab?>(null)
    var request by mutableStateOf<WebVisit?>(null)
    var saveOne by mutableStateOf(false)
    var removing by mutableStateOf<SavedTabs?>(null)
    var group by mutableStateOf<SavedTabs?>(null)
    private var reopen: SavedPage? = null
    var departed by mutableStateOf(false)
        private set

    fun address(current: Boolean) {
        if (once != null || busy) return
        replace = if (current) tab else null
        edit = replace?.address?.url.orEmpty()
        tool = BrowserTool.Address
        problem = null
    }

    fun visit(text: String, replacing: WebTab? = null) {
        if (once != null || busy) return
        val site = WebAddress.parse(text)
        if (site == null) {
            problem = R.string.web_invalid
            return
        }
        if (!site.local && !site.tls) {
            problem = R.string.web_external_http
            return
        }
        tool = null
        problem = null
        if (replacing != null && replacing === tab && replacing.navigate(site)) {
            browser.remember(site)
            return
        }
        prepare(WebVisit(host, listOf(SavedPage(site.url)), replace = replacing))
    }

    fun restore(saved: SavedTabs) {
        if (once != null || busy || saved !in browser.saved) return
        group = saved
        tool = null
        request = WebVisit(host, saved.pages, saved.selected)
    }

    fun reopen() {
        val entry = browser.closed.firstOrNull() ?: return
        tool = null
        prepare(WebVisit(host, listOf(entry)), entry)
    }

    fun duplicate() {
        val entry = tab?.saved(true) ?: return
        tool = null
        prepare(WebVisit(host, listOf(entry)))
    }

    private fun prepare(visit: WebVisit, prior: SavedPage? = null) {
        reopen = prior
        group = null
        if (visit.sites.any { it.local }) request = visit else start(visit)
    }

    fun start(visit: WebVisit) {
        if (busy || departed || once !== visit.choice && once != null) return
        if (request != null && request !== visit) return
        val saved = group
        val prior = reopen
        request = null
        group = null
        reopen = null
        if (!visit.valid || saved != null && saved !in browser.saved) {
            problem = R.string.target_changed
            return
        }
        run(onError = { problem = it.webProblem() }) {
            browser.open(visit)
            if (prior != null) browser.closed.removeAll { it === prior }
            search = false
            tool = null
        }
    }

    fun bookmark(single: Boolean) {
        if (tab == null || once != null) return
        saveOne = single
        tool = BrowserTool.Save
        problem = null
    }

    fun select(item: WebTab) {
        if (busy) return
        if (tab !== item) recorder.stop()
        tab?.clearMatches()
        search = false
        browser.choose(item)
        tool = null
    }

    fun relative(direction: Int) {
        val items = browser.tabs
        if (items.isNotEmpty()) select(items[(items.indexOf(tab) + direction + items.size) % items.size])
    }

    fun closeTab(item: WebTab?) {
        if (busy || once != null || item == null) return
        if (tab === item) recorder.stop()
        browser.remove(item)
        if (browser.tabs.isEmpty()) {
            full = false
            search = false
            tool = null
        }
    }

    fun requestMovie() {
        val item = tab ?: return
        if (once != null || busy || recorder.busy || !item.loadedPage) return
        tool = null
        search = false
        item.clearMatches()
        recording = WebFrames(item)
    }

    fun record(fleet: Fleet, source: WebFrames) {
        if (source !== recording || recorder.busy || fleet.panel !== this) return
        recording = null
        if (!source.valid || fleet.locked) {
            problem = R.string.target_changed
            return
        }
        problem = null
        BrowserDebugging.disable(source.tab)
        recorder.start(source, PreviewTarget(host)) { clip ->
            if (source.tab !in browser.tabs) clip.close()
            else {
                browser.recording(source.tab.id, clip)
                if (fleet.panel === this && !fleet.locked && !host.background && tool == null && source.active) {
                    reviewMovie(fleet)
                }
            }
        }
    }

    fun reviewMovie(fleet: Fleet) {
        val saved = browser.movie ?: return
        if (fleet.panel !== this || once != null || recorder.started) return
        tool = null
        fleet.open(MoviePage(saved.second,
            discard = { if (browser.movie === saved) browser.recording(saved.first, null) },
            retake = if (tab?.id == saved.first) ::requestMovie else null))
    }

    fun capture(fleet: Fleet, reviewed: WebCapture? = null) {
        val item = tab ?: return
        if (busy || recorder.busy || once != null || fleet.panel !== this || !item.loadedPage) return
        tool = null
        search = false
        item.clearMatches()
        if (reviewed == null && browser.markup?.second?.changed == true) {
            replacingCapture = WebCapture(item)
            return
        }
        if (reviewed != null && replacingCapture !== reviewed) return
        replacingCapture = null
        problem = null
        try {
            browser.markup = item.id to (reviewed ?: WebCapture(item)).capture()
            resumeMarkup(fleet)
        } catch (_: Exception) {
            problem = R.string.markup_failed
        }
    }

    fun resumeMarkup(fleet: Fleet) {
        val saved = browser.markup ?: return
        if (fleet.panel !== this || once != null) return
        tool = null
        fleet.open(MarkupPage(saved.second, remember = true) {
            if (browser.markup === saved) browser.markup = null
        })
    }

    fun inspect(pick: Boolean) {
        val subject = tab ?: return
        if (!subject.loadedPage || once != null || busy) return
        tool = null
        search = false
        subject.clearMatches()
        val source = WebInspection(subject, pick)
        if (pick) picking = source else read(source)
    }

    fun read(source: WebInspection, x: Float = 0f, y: Float = 0f) {
        if (busy) return
        picking = null
        inspection = source
        run(onError = { source.error = R.string.inspect_failed }) { source.read(x, y) }
    }

    fun back(fleet: Fleet) {
        when {
            recorder.busy -> recorder.stop()
            picking != null -> picking = null
            tool != null -> tool = null
            search -> { tab?.clearMatches(); search = false }
            full -> full = false
            tab?.back == true && tab?.ready == true -> tab?.previous()
            else -> fleet.back()
        }
    }

    fun shortcut(event: KeyEvent, fleet: Fleet): Boolean {
        if (event.action != KeyEvent.ACTION_DOWN || tool != null || busy || request != null || inspection != null || picking != null) return false
        val key = event.keyCode
        if (event.isAltPressed && key == KeyEvent.KEYCODE_DPAD_LEFT) { tab?.previous(); return true }
        if (event.isAltPressed && key == KeyEvent.KEYCODE_DPAD_RIGHT) { tab?.forward(); return true }
        if (!event.isMetaPressed && !event.isCtrlPressed) return false
        when (key) {
            KeyEvent.KEYCODE_R -> tab?.refresh()
            KeyEvent.KEYCODE_F -> if (tab != null) search = true
            KeyEvent.KEYCODE_MINUS -> tab?.let { it.scale(it.zoom - .1f) }
            KeyEvent.KEYCODE_EQUALS, KeyEvent.KEYCODE_PLUS -> tab?.let { it.scale(it.zoom + .1f) }
            KeyEvent.KEYCODE_0 -> tab?.scale(1f)
            else -> {
                if (once != null) return false
                when (key) {
                    KeyEvent.KEYCODE_L -> address(true)
                    KeyEvent.KEYCODE_M -> if (event.isShiftPressed) capture(fleet) else return false
                    KeyEvent.KEYCODE_D -> bookmark(!event.isShiftPressed)
                    KeyEvent.KEYCODE_T -> if (event.isShiftPressed) reopen() else address(false)
                    KeyEvent.KEYCODE_TAB -> relative(if (event.isShiftPressed) -1 else 1)
                    KeyEvent.KEYCODE_W -> closeTab(tab)
                    in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_8 -> browser.tabs.getOrNull(key - KeyEvent.KEYCODE_1)?.let(::select)
                    KeyEvent.KEYCODE_9 -> browser.tabs.lastOrNull()?.let(::select)
                    else -> return false
                }
            }
        }
        return true
    }

    override fun hide() {
        recorder.stop()
        recording = null
        replacingCapture = null
        picking = null
        inspection = null
        if (once != null) {
            departed = true
            cancelTask()
            browser.close()
        } else tab?.pause()
    }

    override fun close() {
        recorder.discard()
        hide()
        super.close()
    }
}

internal fun Exception.webProblem(): Int = when (failure()) {
    Failure.NotFound -> R.string.web_not_listed
    Failure.Overflow -> R.string.web_full
    Failure.Conflict -> R.string.target_changed
    else -> failure().message()
}

internal data class ForwardRequest(val stamp: Long, val remote: Int, val local: Int, val v6: Boolean, val keep: Boolean)
internal class PortsPage(val host: Computer) : TaskPanel() {
    var query by mutableStateOf("")
    var adding by mutableStateOf(false)
    var local by mutableStateOf("")
    var remote by mutableStateOf("")
    var v6 by mutableStateOf(false)
    var keep by mutableStateOf(false)
    var creating by mutableStateOf<ForwardRequest?>(null)
    var removing by mutableStateOf<WebPort?>(null)
    val ssh get() = host.interactive && host.canUseSSH && host.profile.route != Route.Direct
    val valid get() = ssh && remote.toIntOrNull() in 1..65535 && (local.isEmpty() || local.toIntOrNull() in 1024..65535)

    fun review() {
        if (!valid || busy) return
        creating = ForwardRequest(host.connectionId, remote.toInt(), local.toIntOrNull() ?: 0, v6, keep)
    }

    fun create(request: ForwardRequest) {
        if (creating !== request) return
        creating = null
        run(onError = { problem = if (it.failure() == Failure.Conflict) R.string.web_port_in_use else it.failure().message() }) {
            if (!ssh || request.stamp != host.connectionId) throw LinkException(Failure.Offline)
            host.browser.forward(request.remote, request.local, request.v6, request.keep)
            remote = ""
            local = ""
            adding = false
            query = ""
        }
    }
}
