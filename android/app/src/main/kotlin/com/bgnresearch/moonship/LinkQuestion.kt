package com.bgnresearch.moonship

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.core.net.toUri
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
    if (!leadsOut(link)) return
    try {
        startActivity(Intent(Intent.ACTION_VIEW, link.toUri()).addCategory(Intent.CATEGORY_BROWSABLE))
    } catch (_: ActivityNotFoundException) { /* nothing here opens it */ }
}

@Composable
internal fun WebReview(link: WebInvitation, close: () -> Unit) {
    val context = LocalContext.current
    val fleet = LocalFleet.current
    val scope = rememberCoroutineScope()
    val host = link.host
    val site = link.site
    val url = site?.url ?: link.text
    Sheet(t(R.string.terminal_link), close) {
        CopyText(t(R.string.terminal_link_review))
        SelectionContainer { Text(url, fontFamily = FontFamily.Monospace, color = ink.tint) }
        if (site != null && (site.local || site.tls)) Action(t(R.string.web_in_app),
            Modifier.testTag("web-in-app"), G.Globe, enabled = !site.local || link.valid,
        ) {
            close()
            if (host in fleet.saved && (!site.local || link.valid)) {
                val page = BrowserPage(host)
                fleet.open(page)
                page.visit(site.url)
            }
        }
        if (webLink(url) && site?.local == false) Action(t(R.string.terminal_link_here), icon = G.ExternalLink, secondary = true) {
            val intent = Intent(Intent.ACTION_VIEW, url.toUri()).addCategory(Intent.CATEGORY_BROWSABLE)
            try {
                context.startActivity(intent)
                close()
            } catch (_: ActivityNotFoundException) {
                host.notice = R.string.terminal_link_unavailable
            }
        }
        if (site != null) {
            val result = link.result
            if (result == WebInvitation.Result.Ready && link.available) {
                Action(t(R.string.web_on_computer, link.name),
                    Modifier.testTag("web-on-computer"), G.Laptop, secondary = true,
                ) {
                    if (host in fleet.saved && !fleet.locked) scope.launch { link.open() }
                }
            } else {
                val message = when (result) {
                    WebInvitation.Result.Opening -> t(R.string.web_opening_on, link.name)
                    WebInvitation.Result.Opened -> t(R.string.web_opened_on, link.name)
                    WebInvitation.Result.Denied -> t(R.string.web_denied_on, link.name)
                    WebInvitation.Result.Unconfirmed -> t(R.string.web_unconfirmed_on, link.name)
                    else -> t(R.string.web_source_changed)
                }
                CopyText(message, Modifier.testTag("web-result-${result.name}"))
            }
        }
        Action(t(R.string.copy), icon = G.Copy, secondary = true) { context.copy(url); close() }
    }
}
