package com.bgnresearch.moonship

import android.content.Context
import android.webkit.WebView
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.BrowserProfiles
import com.bgnresearch.moonship.bridge.PageWay
import java.io.Closeable

/** The pages that a person has open by way of a computer, in one window. Each is in one of the profiles of that computer's browser, and opens anew in another one at a press. */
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

    /** Of what was open in Private nothing is remembered. */
    fun remember(address: WebAddress, profile: String) {
        if (profile == BrowserProfiles.SECRET) return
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
        remember(site, page.profile)
        return true
    }

    /** Has [tab] in another profile, at the address it is at and in its place. One that the person wrote something in stays, and the other opens beside it; false where there is no
     * room for that. */
    fun move(tab: WebTab, profile: String): Boolean {
        if (tab !in tabs || tab.profile == profile) return true
        val stays = tab.written
        val there = tabs.firstOrNull { it.profile == profile && it.address.url == tab.address.url }
        if (there == null && stays && tabs.size >= MOST) return false
        val next = there ?: WebTab(this, tab.address, tab.saved(true).copy(profile = profile), tab.opener).also { add(it, tabs.indexOf(tab) + 1) }
        choose(next)
        if (stays) host.notice = R.string.web_profile_typed
        else {
            // A picture of it that is being drawn on is of the same page.
            markup = markup?.let { (of, draft) -> (if (of == tab.id) next.id else of) to draft }
            drop(tab)
        }
        return true
    }

    /** A profile is no more, or its pages know nobody from here on: they are closed. */
    fun leave(profile: String) {
        tabs.filter { it.profile == profile }.forEach(::drop)
        closed.removeAll { it.profile == profile }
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
        if (tab !in tabs) return
        if (tab.profile != BrowserProfiles.SECRET) {
            closed.add(0, tab.saved(true))
            if (closed.size > 24) closed.removeAt(closed.lastIndex)
        }
        drop(tab)
    }

    private fun drop(tab: WebTab) {
        val i = tabs.indexOf(tab)
        tabs.removeAt(i)
        // One that a page opened leads back to that page.
        if (selected === tab) selected = tab.opener?.takeIf { it in tabs } ?: tabs.getOrNull(minOf(i, tabs.lastIndex))
        if (markup?.first == tab.id) markup = null
        tab.close()
        PageHome.left(this)
    }

    /** The app is out of sight. */
    fun pause() {
        tabs.toList().forEach(WebTab::pause)
        PageHome.writeDown(this)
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
