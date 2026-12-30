package com.bgnresearch.moonship

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.BrowserProfiles
import kotlin.math.roundToInt

@Composable
internal fun BrowserDialogs(fleet: Fleet, page: BrowserPage) {
    val host = page.host
    val browser = page.browser
    val tab = page.tab
    val close = { page.tool = null }
    when (page.tool) {
        null -> Unit
        BrowserTool.Address -> Sheet(t(if (page.replace == null) R.string.web_new else R.string.web_address), close) {
            val submit = { page.visit(page.edit, page.replace) }
            PageProfileSwitch(fleet, page, line = true)
            Field(page.edit, t(R.string.web_address), Modifier.testTag("web-address"), icon = G.Globe, focus = true,
                keyboard = KeyboardType.Uri, submit = submit) { page.edit = it.take(8192); page.problem = null }
            ErrorNote(page.problem?.let { t(it) })
            Action(t(R.string.open), Modifier.testTag("web-go"), G.ArrowRight, enabled = page.edit.isNotBlank(), onClick = submit)
            WebSuggestions(page)
        }
        BrowserTool.Tabs -> Sheet(t(R.string.web_tabs), close) {
            Group {
                for ((index, item) in browser.tabs.withIndex()) {
                    if (index > 0) Rule()
                    Detail(item.label, Modifier.testTag("web-tab-$index"), subtitle = item.address.authority,
                        icon = if (item === tab) G.CircleCheck else G.Globe, end = {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                // Default is said of none.
                                host.pageProfiles.list?.get(item.profile)?.takeIf { it.id != BrowserProfiles.STANDARD }?.let { PageProfileMark(it) }
                                Tool(G.X, t(R.string.web_close), Modifier.testTag("web-tab-close-$index")) { page.closeTab(item) }
                            }
                        }) { page.select(item) }
                }
            }
            Group {
                Detail(t(R.string.web_new), Modifier.testTag("web-add-tab"), icon = G.Plus) { page.address(false) }
                if (browser.closed.isNotEmpty()) {
                    Rule()
                    Detail(t(R.string.web_reopen), Modifier.testTag("web-reopen"), icon = G.RotateCcw) { page.reopen() }
                }
            }
        }
    }
    page.replacingCapture?.let { capture ->
        Confirm(t(R.string.markup_replace), t(R.string.markup_replace_hint), t(R.string.markup_capture),
            { page.replacingCapture = null }, danger = true) { page.capture(fleet, capture) }
    }
}

@Composable
internal fun WebSuggestions(page: BrowserPage) {
    val screen = page.host.selectedSession?.screen
    val recent = page.browser.recent
    val terminal = remember(screen) { screen?.text?.let(WebAddress::links).orEmpty() }
    val candidates = mutableSetOf<String>()
    for ((header, choices) in listOf(
        R.string.web_terminal_links to terminal, R.string.web_recent to recent,
    )) {
        val entries = choices.filter { candidates.add(it.url) }.take(8)
        if (entries.isEmpty()) continue
        Section(t(header))
        Group {
            for ((index, site) in entries.withIndex()) {
                if (index > 0) Rule()
                Detail(site.authority, Modifier.testTag("suggested-web-$header-$index"),
                    subtitle = site.saved(false), icon = if (site.local) G.Laptop else G.Globe) {
                    page.address(false)
                    page.edit = site.url
                }
            }
        }
    }
}
