package com.bgnresearch.moonship

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalContext
import androidx.core.net.toUri
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Notice
import java.net.URI
import kotlinx.coroutines.launch

internal fun webLink(text: String): Boolean {
    if (text.length !in 1..8192 || text.any { it.isISOControl() || it == '\\' }) return false
    return try {
        val parsed = URI(text)
        parsed.scheme?.lowercase() in listOf("http", "https") &&
            parsed.host != null && parsed.userInfo == null && (parsed.port == -1 || parsed.port in 1..65535)
    } catch (_: Exception) { false }
}

/**
 * Whether words may lead there, out of the app: to a page, or a letter, and to nothing else, as in the window. A link may
 * lead to a program, which a press on what an agent or a stranger wrote should not run.
 */
internal fun leadsOut(link: String): Boolean =
    webLink(link) || link.length <= 8192 && link.startsWith("mailto:", ignoreCase = true) && link.none { it.isISOControl() }

/** Opens it in the browser, or in the mail app: where words may lead ([leadsOut]). */
internal fun Context.openOut(link: String) {
    if (leadsOut(link)) opens(link)
}

/** False where nothing on this phone opens it. */
private fun Context.opens(link: String): Boolean = try {
    startActivity(Intent(Intent.ACTION_VIEW, link.toUri()).addCategory(Intent.CATEGORY_BROWSABLE))
    true
} catch (_: ActivityNotFoundException) { false }

/** Where a link can be opened, in the order in which it is asked. */
internal enum class LinkWay {
    /** In the app's own browser, which reaches the computer's own pages too. */
    App,
    /** In this phone's browser or its mail app. A page of the computer's own is not there. */
    Here,
    /** In the browser of the computer that its words come from. */
    Computer,
    Copy;

    companion object {
        /** The ways for [link], which leads to [site] where that is a page. [reached] while its computer can be asked. */
        fun of(link: String, site: WebAddress?, reached: Boolean): List<LinkWay> = buildList {
            if (site != null && (site.local || site.tls)) add(App)
            if (site?.local == false || !webLink(link) && leadsOut(link)) add(Here)
            if (site != null && reached) add(Computer)
            add(Copy)
        }
    }
}

/** An address as people read it: without what only says that it is one. */
internal fun shownLink(link: String): String {
    val start = listOf("https://", "http://", "mailto:").firstOrNull { link.startsWith(it, ignoreCase = true) }.orEmpty()
    return visibleText(link.drop(start.length).ifEmpty { link })
}

/** Asks where a link opens that was pressed. Its title is the address, for the words it stands in can say anything. The question goes with
 * the press, and what became of a link that was given to the computer is told in passing. */
@Composable
internal fun WebReview(link: WebInvitation, close: () -> Unit) {
    val context = LocalContext.current
    val fleet = LocalFleet.current
    val host = link.host
    val site = link.site
    val url = site?.url ?: link.text
    // They are settled as the question comes: one that came or went later would move the others under the finger.
    val ways = remember(link) { LinkWay.of(url, site, link.available) }
    // It comes where the finger just was. The second press of two is not an answer to it.
    val settled = remember(link) { Settled().apply { stands(Offset.Zero) } }
    val name = visibleText(link.name)
    val unsure = t(R.string.link_unconfirmed)
    val told = mapOf(WebInvitation.Result.Opened to t(R.string.link_opened, name), WebInvitation.Result.Denied to t(R.string.link_refused, name),
        WebInvitation.Result.Changed to t(R.string.link_changed, name))
    fun open(way: LinkWay) {
        when (way) {
            LinkWay.App -> if (host in fleet.saved && (site?.local != true || link.valid)) {
                val page = BrowserPage(host)
                fleet.open(page)
                page.visit(url)
            }
            LinkWay.Here -> if (!context.opens(url)) host.notice = R.string.terminal_link_unavailable
            // Not in the scope of the question: that is over by now, and would take the opening with it.
            LinkWay.Computer -> if (host in fleet.saved && !fleet.locked && link.result == WebInvitation.Result.Ready) host.scope.launch {
                link.open()
                fleet.notices.say(Notice(told[link.result] ?: unsure, failed = link.result != WebInvitation.Result.Opened, tag = "link-told"))
            }
            LinkWay.Copy -> context.copy(url)
        }
    }
    val answers = ways.map { way ->
        val (words, tag) = when (way) {
            LinkWay.App -> t(R.string.link_in_app) to "web-in-app"
            LinkWay.Here -> t(R.string.link_here) to "link-here"
            LinkWay.Computer -> t(R.string.link_on, name) to "web-on-computer"
            LinkWay.Copy -> t(R.string.link_copy) to "link-copy"
        }
        val able = when (way) {
            LinkWay.App -> site?.local != true || link.valid
            LinkWay.Computer -> link.available
            else -> true
        }
        Answer(words, tag, danger = false, enabled = able) { if (settled.now) open(way) }
    }
    val shown = shownLink(url)
    // One that is too long for a title stands whole under the place it leads to.
    val place = site?.authority?.takeIf { shown.length > 90 }
    AskBeside(place ?: shown, answers, { if (settled.now) close() }, tag = "link", lines = if (place == null) emptyList() else listOf(shown))
}
