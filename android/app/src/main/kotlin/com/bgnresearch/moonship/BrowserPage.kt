package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException

internal enum class BrowserTool { Address, Tabs, Tools, Settings, CloseOthers }

internal class BrowserPage(
    val host: Computer, val once: ServerChoice? = null,
) : TaskPanel(), PrivatePanel {
    val browser = if (once == null) host.browser else WebBrowser(host, privateSession = true)
    val tab get() = browser.selected
    var tool by mutableStateOf<BrowserTool?>(null)
    var full by mutableStateOf(false)
    var search by mutableStateOf(false)
    var replacingCapture by mutableStateOf<WebCapture?>(null)
    var edit by mutableStateOf("")
    var replace by mutableStateOf<WebTab?>(null)
    var request by mutableStateOf<WebVisit?>(null)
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
        if (visit.sites.any { it.local }) request = visit else start(visit)
    }

    fun start(visit: WebVisit) {
        if (busy || departed || once !== visit.choice && once != null) return
        if (request != null && request !== visit) return
        val prior = reopen
        request = null
        reopen = null
        if (!visit.valid) {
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

    fun select(item: WebTab) {
        if (busy) return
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
        browser.remove(item)
        if (browser.tabs.isEmpty()) {
            full = false
            search = false
            tool = null
        }
    }

    fun capture(fleet: Fleet, reviewed: WebCapture? = null) {
        val item = tab ?: return
        if (busy || once != null || fleet.panel !== this || !item.loadedPage) return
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

    fun back(fleet: Fleet) {
        when {
            tool != null -> tool = null
            search -> { tab?.clearMatches(); search = false }
            full -> full = false
            tab?.back == true && tab?.ready == true -> tab?.previous()
            else -> fleet.back()
        }
    }

    fun shortcut(event: KeyEvent, fleet: Fleet): Boolean {
        if (event.action != KeyEvent.ACTION_DOWN || tool != null || busy || request != null) return false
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
        replacingCapture = null
        if (once != null) {
            departed = true
            cancelTask()
            browser.close()
        } else tab?.pause()
    }

    override fun close() {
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
