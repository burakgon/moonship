package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.runtime.*

internal enum class BrowserTool { Address, Tabs }

internal class BrowserPage(val host: Computer, val browser: WebBrowser = host.browser) : TaskPanel(), PrivatePanel {
    val tab get() = browser.selected
    var tool by mutableStateOf<BrowserTool?>(null)
    var full by mutableStateOf(false)
    var search by mutableStateOf(false)
    var replacingCapture by mutableStateOf<WebCapture?>(null)
    var edit by mutableStateOf("")
    var replace by mutableStateOf<WebTab?>(null)
    /** The profile chosen for the address that is being written, before its page is there. */
    private var chosen by mutableStateOf<String?>(null)
    private val writes get() = tab == null || tool == BrowserTool.Address
    /** The profile that the page in sight is in; while an address is written, the one that its page opens in: the one chosen for it, or that of the page it is written over. */
    val profile: String get() = if (writes) chosen ?: replace?.takeIf { it === tab }?.profile ?: host.pageProfile else tab!!.profile

    /** Has the page in sight in another profile, or the next one. */
    fun use(profile: String) {
        problem = null
        val item = tab
        if (writes || item == null) chosen = profile
        else if (!browser.move(item, profile)) problem = R.string.web_full
    }

    fun address(current: Boolean) {
        replace = if (current) tab else null
        chosen = null
        edit = replace?.address?.url.orEmpty()
        tool = BrowserTool.Address
        problem = null
    }

    /** Goes where an address says, all within one [profile]: the same address in another one is another page. */
    fun visit(text: String, replacing: WebTab? = null, profile: String = this.profile) {
        val site = WebAddress.parse(text)
        if (site == null) {
            problem = R.string.web_invalid
            return
        }
        val there = browser.tabs.firstOrNull { it.profile == profile && it.address.url == site.url }
        when {
            replacing != null && replacing === tab && replacing.profile == profile && replacing.navigate(site) -> {
                browser.remember(site, profile)
                shown(true)
            }
            // The same link was pressed before.
            there != null -> {
                browser.choose(there)
                if (there.problem != null) there.refresh()
                shown(true)
            }
            else -> shown(browser.open(SavedPage(site.url, profile = profile)))
        }
    }

    fun reopen() {
        val entry = browser.closed.firstOrNull() ?: return
        val opened = browser.open(entry)
        if (opened) browser.closed.removeAll { it === entry }
        shown(opened)
    }

    private fun shown(opened: Boolean) {
        problem = if (opened) null else R.string.web_full
        search = false
        tool = null
        if (opened) chosen = null
    }

    fun select(item: WebTab) {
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
        if (item == null) return
        browser.remove(item)
        problem = null
        if (browser.tabs.isEmpty()) {
            full = false
            search = false
            tool = null
        }
    }

    fun capture(fleet: Fleet, reviewed: WebCapture? = null) {
        val item = tab ?: return
        if (fleet.panel !== this || !item.loadedPage) return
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
        if (fleet.panel !== this) return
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
        if (event.action != KeyEvent.ACTION_DOWN || tool != null) return false
        val key = event.keyCode
        if (event.isAltPressed && key == KeyEvent.KEYCODE_DPAD_LEFT) { tab?.previous(); return true }
        if (event.isAltPressed && key == KeyEvent.KEYCODE_DPAD_RIGHT) { tab?.forward(); return true }
        if (!event.isMetaPressed && !event.isCtrlPressed) return false
        when (key) {
            KeyEvent.KEYCODE_R -> tab?.refresh()
            KeyEvent.KEYCODE_F -> if (tab != null) search = true
            KeyEvent.KEYCODE_L -> address(true)
            KeyEvent.KEYCODE_M -> if (event.isShiftPressed) capture(fleet) else return false
            KeyEvent.KEYCODE_T -> if (event.isShiftPressed) reopen() else address(false)
            KeyEvent.KEYCODE_TAB -> relative(if (event.isShiftPressed) -1 else 1)
            KeyEvent.KEYCODE_W -> closeTab(tab)
            in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_8 -> browser.tabs.getOrNull(key - KeyEvent.KEYCODE_1)?.let(::select)
            KeyEvent.KEYCODE_9 -> browser.tabs.lastOrNull()?.let(::select)
            else -> return false
        }
        return true
    }

    override fun hide() {
        replacingCapture = null
        tab?.pause()
    }

    override fun close() {
        hide()
        super.close()
    }
}
