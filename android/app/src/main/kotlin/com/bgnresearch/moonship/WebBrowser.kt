package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.content.Context
import android.webkit.WebView
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.PageWay
import java.io.Closeable

/** The pages that a person has open by way of a computer, in one window. */
internal class WebBrowser(
    val host: Computer,
    /** What leads to the computer now: [PageHome] has the pages load by it. */
    val way: suspend () -> PageWay = { host.pages.now() },
) : Closeable {
    val tabs = mutableStateListOf<WebTab>()
    // Keep at most one full-resolution local capture per computer.
    var markup by mutableStateOf<Pair<String, MarkupDraft>?>(null)
    val closed = mutableStateListOf<SavedPage>()
    val recent = mutableStateListOf<WebAddress>()
    var selected by mutableStateOf<WebTab?>(null)
        private set

    fun remember(address: WebAddress) {
        recent.removeAll { it.url == address.url }
        recent.add(0, address)
        if (recent.size > 24) recent.removeAt(recent.lastIndex)
    }

    fun choose(tab: WebTab) {
        if (tab !in tabs || selected === tab) return
        selected?.pause()
        selected = tab
    }

    /** Opens [page] in a tab of its own. False where there are as many as there can be. */
    fun open(page: SavedPage): Boolean {
        if (tabs.size >= MOST) return false
        val site = page.checked()
        add(WebTab(this, site, page), tabs.size)
        remember(site)
        return true
    }

    /** The web view of a page that [from] opens, in a tab beside it. */
    fun window(from: WebTab, context: Context): WebView? {
        if (tabs.size >= MOST) {
            host.notice = R.string.web_full
            return null
        }
        val tab = WebTab(this, from.address, from.saved(true), from)
        val web = tab.window(context) ?: return null
        add(tab, tabs.indexOf(from) + 1)
        return web
    }

    private fun add(tab: WebTab, at: Int) {
        PageHome.came(this)
        tabs.add(at, tab)
        choose(tab)
    }

    fun remove(tab: WebTab) {
        val i = tabs.indexOf(tab)
        if (i !in tabs.indices) return
        tabs.removeAt(i)
        // One that a page opened leads back to that page.
        if (selected === tab) selected = tab.opener?.takeIf { it in tabs } ?: tabs.getOrNull(minOf(i, tabs.lastIndex))
        if (markup?.first == tab.id) markup = null
        closed.add(0, tab.saved(true))
        if (closed.size > 24) closed.removeAt(closed.lastIndex)
        tab.close()
        if (tabs.isEmpty()) PageHome.left(this)
    }

    /** The app is out of sight. */
    @SuppressLint("RequiresFeature") // Only [PageHome] has one to give.
    fun pause() {
        tabs.toList().forEach(WebTab::pause)
        // Chromium writes them down only now and then.
        PageHome.store(this)?.cookieManager?.flush()
    }

    /** The pages of another computer come. */
    fun putAway() = tabs.toList().forEach(WebTab::putAway)

    override fun close() {
        val pages = tabs.toList()
        markup = null
        tabs.clear()
        closed.clear()
        recent.clear()
        selected = null
        pages.forEach(WebTab::close)
        PageHome.left(this)
    }

    private companion object { const val MOST = 24 }
}
