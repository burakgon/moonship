package com.bgnresearch.moonship

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import androidx.core.net.toUri
import com.bgnresearch.moonship.bridge.FarPlace
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Notice
import java.net.URI
import java.net.URLDecoder
import kotlinx.coroutines.launch

internal fun webLink(text: String): Boolean {
    if (text.length !in 1..8192 || text.any { it.isISOControl() || it == '\\' }) return false
    // To URI a name with "_" or with letters of another alphabet is none, though networks of one's own have such names.
    if (WebAddress.parse(text, typed = false) != null) return true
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
internal fun Context.opens(link: String): Boolean = try {
    startActivity(Intent(Intent.ACTION_VIEW, link.toUri()).addCategory(Intent.CATEGORY_BROWSABLE))
    true
} catch (_: ActivityNotFoundException) { false }

/** A link that was pressed in what a computer shows: in a Terminal, or in what an agent says. */
internal class PressedLink(val host: Computer, text: String) {
    val site = WebAddress.parse(text, typed = false)
    val url = site?.url ?: text
    /** Where a program of the computer waits for the answer of the sign-in that the link begins. */
    val signIn = site?.let { comesBack(url) }
}

private val ownPort = Regex("http://(?:[^/?#]*@)?(localhost|127\\.0\\.0\\.1|\\[::1]):([0-9]{4,5})(?:[/?#].*)?", RegexOption.IGNORE_CASE)

/** The port of the computer itself that a browser is sent to once a person has signed in at [link]: the address that the agent gave the service. None where there is more
 * than one: the page may bring one of its own. */
internal fun comesBack(link: String): FarPlace? {
    fun plain(text: String) = try { URLDecoder.decode(text, "UTF-8") } catch (_: IllegalArgumentException) { null }
    val named = link.substringBefore('#').substringAfter('?', "").split('&').filter { plain(it.substringBefore('=')) == "redirect_uri" }
    val back = plain(named.singleOrNull()?.substringAfter('=', "") ?: return null) ?: return null
    val (name, port) = ownPort.matchEntire(back)?.destructured ?: return null
    return FarPlace(name.lowercase().trim('[', ']'), port.toInt()).takeIf { it.port in 1024..65535 }
}

/** Where a link can be opened, in the order in which it is asked. */
internal enum class LinkWay {
    /** In the app it belongs to, or in the person's own browser, where they are signed in. */
    Here,
    /** In the computer's browser on this phone. */
    Via,
    Copy;

    companion object {
        /** The ways for [link], which leads to [site] where that is a page. They do not depend on whether the computer is there, and so stay while they are read. */
        fun of(link: String, site: WebAddress?): List<LinkWay> = buildList {
            if (site != null || !webLink(link) && leadsOut(link)) add(Here)
            if (site != null) add(Via)
            add(Copy)
        }
    }
}

/** An address as people read it: without what only says that it is one. */
internal fun shownLink(link: String): String {
    val start = listOf("https://", "http://", "mailto:").firstOrNull { link.startsWith(it, ignoreCase = true) }.orEmpty()
    return visibleText(link.drop(start.length).ifEmpty { link })
}

/** What a press on a [link] does that leads to no file: a letter goes to the app for letters, and a page of the computer itself opens at once in that one's browser, the
 * only place that has it. Of anything else it is [asked] where. */
internal fun Fleet.press(link: String, host: Computer, context: Context?, asked: (PressedLink) -> Unit) {
    val pressed = PressedLink(host, link)
    when {
        pressed.site?.local == true -> browse(host, pressed.url)
        context != null && leadsOut(link) && !webLink(link) -> if (!context.opens(link)) host.notice = R.string.terminal_link_unavailable
        else -> asked(pressed)
    }
}

/** Opens an address in the browser that this phone has for the computer, in the profile that the pages of the project in front open in there. */
internal fun Fleet.browse(host: Computer, address: String) {
    if (host !in saved) return
    val page = BrowserPage(host)
    open(page)
    page.visit(address, profile = host.pageProfile)
}

/** Opens it in the phone's own browser; [opened] once it did. Where a program of the computer waits for the answer of the sign-in it begins, that is led there first, or it is said
 * with [taken] that the port for it is in use here. */
internal fun PressedLink.openHere(fleet: Fleet, context: Context, taken: String? = null, opened: () -> Unit = {}) {
    val place = signIn
    if (place == null) {
        if (context.opens(url)) opened() else host.notice = R.string.terminal_link_unavailable
    } else host.scope.launch {
        // That port is the computer's before the browser can come back to it.
        if (!fleet.app.signIns.lead(host, place)) fleet.notices.say(Notice(taken.orEmpty(), failed = true, tag = "link-told"))
        else if (context.opens(url)) opened()
        else {
            fleet.app.signIns.end(host, place)
            host.notice = R.string.terminal_link_unavailable
        }
    }
}

/** What is said where the port that its sign-in comes back to is in use here. */
@Composable
internal fun PressedLink.taken(): String? = signIn?.let { t(here(R.string.link_port, R.string.link_port_tablet), it.port.toString(), visibleText(host.profile.name)) }

/** Asks where a link opens that was pressed. Its title is the address, for the words it stands in can say anything. */
@Composable
internal fun LinkQuestion(link: PressedLink, close: () -> Unit) {
    val context = LocalContext.current
    val fleet = LocalFleet.current
    val host = link.host
    val name = visibleText(host.profile.name)
    val taken = link.taken()
    fun openHere() = link.openHere(fleet, context, taken)
    val answers = LinkWay.of(link.url, link.site).map { way ->
        when (way) {
            LinkWay.Here -> Answer(t(here(R.string.link_here, R.string.link_here_tablet)), "link-here", danger = false) { openHere() }
            LinkWay.Via -> Answer(t(R.string.link_via, name), "link-via", danger = false) { fleet.browse(host, link.url) }
            LinkWay.Copy -> Answer(t(R.string.link_copy), "link-copy", danger = false) { context.copy(link.url) }
        }
    }
    val shown = shownLink(link.url)
    // One that is too long for a title stands whole under the place it leads to.
    val place = link.site?.authority?.takeIf { shown.length > 90 }
    val about = if (link.site == null) null else if (link.signIn != null) t(R.string.link_sign_in, name) else t(R.string.link_via_about, name)
    AskBeside(place ?: shown, answers, close, tag = "link", lines = listOfNotNull(about, shown.takeIf { place != null }))
}
