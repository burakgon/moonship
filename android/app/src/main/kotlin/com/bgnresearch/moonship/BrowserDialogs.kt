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
            Field(page.edit, t(R.string.web_address), Modifier.testTag("web-address"), icon = G.Globe, focus = true,
                keyboard = KeyboardType.Uri, submit = submit) { page.edit = it.take(8192); page.problem = null }
            ErrorNote(page.problem?.let { t(it) })
            Action(t(R.string.open), Modifier.testTag("web-go"), G.ArrowRight, enabled = page.edit.isNotBlank(), onClick = submit)
            WebSuggestions(page)
        }
        BrowserTool.Tools -> if (tab != null) WebTools(fleet, page, tab, close)
        BrowserTool.Tabs -> Sheet(t(R.string.web_tabs), close) {
            Action(t(R.string.web_new), Modifier.testTag("web-add-tab"), G.Plus) { page.address(false) }
            Group {
                for ((index, item) in browser.tabs.withIndex()) {
                    if (index > 0) Rule()
                    Detail(item.label, Modifier.testTag("web-tab-$index"), subtitle = item.address.authority,
                        icon = if (item === tab) G.CircleCheck else G.Globe, end = {
                            Tool(G.X, t(R.string.web_close), Modifier.testTag("web-tab-close-$index")) { page.closeTab(item) }
                        }) { page.select(item) }
                    if (tab === item && browser.tabs.size > 1) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly) {
                            Tool(G.ArrowLeft, t(R.string.web_before), Modifier.testTag("web-tab-before"), enabled = index > 0) {
                                browser.move(item, -1)
                            }
                            Tool(G.Copy, t(R.string.web_duplicate), Modifier.testTag("web-tab-duplicate")) { page.duplicate() }
                            Tool(G.ArrowRight, t(R.string.web_after), Modifier.testTag("web-tab-after"),
                                enabled = index < browser.tabs.lastIndex) { browser.move(item, 1) }
                        }
                    }
                }
            }
            Group {
                Detail(t(R.string.web_duplicate), Modifier.testTag("web-duplicate"), icon = G.Copy) { page.duplicate() }
                if (browser.closed.isNotEmpty()) {
                    Rule()
                    Detail(t(R.string.web_reopen), Modifier.testTag("web-reopen"), icon = G.RotateCcw) { page.reopen() }
                }
                if (browser.tabs.size > 1) {
                    Rule()
                    Detail(t(R.string.web_keep), Modifier.testTag("web-keep"), icon = G.Trash, danger = true) {
                        page.tool = BrowserTool.CloseOthers
                    }
                }
            }
            Group {
                Detail(t(R.string.web_save), Modifier.testTag("tabs-save"), icon = G.Save) { page.bookmark(false) }
                Rule()
                Detail(t(R.string.web_saved), Modifier.testTag("tabs-saved"), icon = G.Bookmark) { page.tool = BrowserTool.Saved }
            }
        }
        BrowserTool.Settings -> if (tab != null) WebSettings(tab, close)
        BrowserTool.Save -> if (tab != null) SaveWebPages(page, tab, close)
        BrowserTool.Saved -> Sheet(t(R.string.web_saved), close) {
            val saved = browser.saved
            if (saved.isEmpty()) CopyText(t(R.string.web_empty))
            for (one in listOf(true, false)) {
                val items = saved.filter { it.bookmark == one }
                if (items.isEmpty()) continue
                Section(t(if (one) R.string.web_bookmarks else R.string.web_groups))
                Group {
                    items.forEachIndexed { i, entry ->
                        if (i > 0) Rule()
                        Detail(entry.title, Modifier.testTag("saved-web-$one-$i"),
                            subtitle = entry.checked().joinToString(" · ") { it.authority },
                            icon = if (one) G.Bookmark else G.PanelsTopLeft,
                            end = {
                                Tool(G.Trash, t(R.string.remove), Modifier.testTag("delete-web-$one-$i"),
                                    color = ink.warning) { page.removing = entry }
                            }) { page.restore(entry) }
                    }
                }
            }
        }
        BrowserTool.CloseOthers -> if (tab != null) Confirm(t(R.string.web_keep),
            t(R.string.web_keep_hint, tab.label), t(R.string.close), close, danger = true) {
            close()
            if (browser.selected === tab) browser.tabs.filter { it !== tab }.forEach(browser::remove)
        }
    }
    page.recording?.let { source ->
        val text = t(R.string.movie_info) + if (browser.movie != null) "\n\n" + t(R.string.movie_replace) else ""
        Sheet(t(R.string.movie_start), { page.recording = null }) {
            Detail(source.tab.address.authority, icon = G.Globe)
            CopyText(text)
            if (!source.valid) ErrorNote(t(R.string.target_changed))
            Action(t(R.string.movie_start), Modifier.testTag("movie-start"), G.Video,
                enabled = source.valid) { page.record(fleet, source) }
        }
    }
    page.replacingCapture?.let { capture ->
        Confirm(t(R.string.markup_replace), t(R.string.markup_replace_hint), t(R.string.markup_capture),
            { page.replacingCapture = null }, danger = true) { page.capture(fleet, capture) }
    }
    page.removing?.let { item ->
        Confirm(t(R.string.web_forget), item.title + "\n" + host.profile.name, t(R.string.remove),
            { page.removing = null }, danger = true) {
            page.removing = null
            browser.forget(item)
        }
    }
    page.request?.let { visit ->
        PreviewReview(visit, page.group, { page.request = null; page.group = null }) { page.start(visit) }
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
        R.string.web_bookmarks to page.browser.saved.filter { it.bookmark }.map { it.checked().single() },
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

@Composable
private fun WebTools(fleet: Fleet, page: BrowserPage, tab: WebTab, close: () -> Unit) {
    val host = page.host
    val context = LocalContext.current
    val private = page.once != null
    Sheet(t(R.string.web_menu), close) {
        Group {
            Detail(t(R.string.web_display), Modifier.testTag("web-settings"), icon = G.SlidersHorizontal) {
                page.tool = BrowserTool.Settings
            }
            Rule()
            Detail(t(R.string.web_find), icon = G.TextSearch, enabled = tab.loadedPage) { close(); page.search = true }
            Rule()
            Detail(t(R.string.web_copy), icon = G.Copy) {
                close()
                context.copy(tab.address.url)
                fleet.notice = R.string.copied
            }
        }
        if (!private) {
            Group {
                Detail(t(R.string.markup_capture), Modifier.testTag("web-capture"), icon = G.Camera,
                    enabled = tab.loadedPage && !page.recorder.busy) { page.capture(fleet) }
                if (page.browser.markup != null) {
                    Rule()
                    Detail(t(R.string.markup_resume), Modifier.testTag("web-markup-resume"),
                        icon = G.PencilLine) { page.resumeMarkup(fleet) }
                }
                Rule()
                if (page.recorder.busy) {
                    Detail(t(R.string.movie_end), Modifier.testTag("web-stop-record"), icon = G.CircleStop, danger = true,
                        enabled = page.recorder.started) { close(); page.recorder.stop() }
                } else {
                    Detail(t(R.string.movie_start), Modifier.testTag("web-record"), icon = G.Video,
                        enabled = tab.loadedPage, onClick = page::requestMovie)
                    if (page.browser.movie != null) {
                        Rule()
                        Detail(t(R.string.movie_view), Modifier.testTag("web-movie"), icon = G.CirclePlay) {
                            page.reviewMovie(fleet)
                        }
                    }
                }
                Rule()
                Detail(t(R.string.inspect_pick), Modifier.testTag("web-pick"), icon = G.MousePointer2,
                    enabled = tab.loadedPage) { page.inspect(true) }
                Rule()
                Detail(t(R.string.inspect_page), Modifier.testTag("web-report"), icon = G.ChartNoAxesCombined,
                    enabled = tab.loadedPage) { page.inspect(false) }
            }
            Group {
                Detail(t(R.string.web_mark), Modifier.testTag("web-mark"), icon = G.Bookmark) { page.bookmark(true) }
                Rule()
                Detail(t(R.string.web_save), Modifier.testTag("group-save"), icon = G.Save) { page.bookmark(false) }
                Rule()
                Detail(t(R.string.web_saved), Modifier.testTag("group-open"), icon = G.PanelsTopLeft) {
                    page.tool = BrowserTool.Saved
                }
            }
            Group {
                if (host.profile.isBridge) host.selectedSession?.let { source ->
                    DesktopTabsLink(fleet, source, close)
                    Rule()
                }
                if (host.canReadVideo) {
                    LiveLink(fleet, host, com.bgnresearch.moonship.bridge.ScreenKind.Browser, close)
                    Rule()
                }
                Detail(t(R.string.web_apps), Modifier.testTag("web-services"), icon = G.Radio,
                    enabled = host.canReadServices) { close(); fleet.open(ServicesPage(host)) }
                Rule()
                Detail(t(R.string.web_forwarding), Modifier.testTag("web-ports"), icon = G.Cable) {
                    close()
                    fleet.open(PortsPage(host))
                }
            }
            Group {
                Detail(t(R.string.web_close), Modifier.testTag("web-close"), icon = G.X, danger = true) {
                    close()
                    page.closeTab(tab)
                }
            }
        }
    }
}

@Composable
private fun WebSettings(tab: WebTab, close: () -> Unit) {
    Sheet(t(R.string.web_display), close) {
        Group {
            Toggle(t(R.string.web_desktop), tab.desktop, icon = G.Monitor, enabled = tab.ready, change = tab::desktopMode)
        }
        Section(t(R.string.web_text))
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Tool(G.Minus, t(R.string.web_text), Modifier.testTag("web-smaller"), enabled = tab.zoom > .5f) {
                tab.scale(tab.zoom - .1f)
            }
            RangeControl(tab.zoom, tab::scale, Modifier.weight(1f), bounds = .5f..3f)
            Tool(G.Plus, t(R.string.web_text), Modifier.testTag("web-larger"), enabled = tab.zoom < 3f) {
                tab.scale(tab.zoom + .1f)
            }
            Text("${(tab.zoom * 100).roundToInt()}%")
        }
        Section(t(R.string.web_viewport))
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            for (width in listOf(0, 320, 390, 430, 768, 1024, 1440)) FilterChip(tab.viewport == width,
                { tab.width(width) }, { Text(if (width == 0) t(R.string.web_fit) else "$width") },
                Modifier.testTag("web-width-$width"))
        }
        if (tab.viewport != 0) {
            RangeControl(tab.viewport.toFloat(), { tab.width(it.toInt()) }, bounds = 240f..2048f)
            Text("${tab.viewport} dp")
        }
        Action(t(R.string.done), Modifier.testTag("web-settings-close"), G.Check, onClick = close)
    }
}

@Composable
private fun SaveWebPages(page: BrowserPage, tab: WebTab, close: () -> Unit) {
    val one = page.saveOne
    val title = t(if (one) R.string.web_mark else R.string.web_save)
    val browser = page.browser
    var name by remember(tab, one) { mutableStateOf(if (one) tab.label.take(64) else "") }
    var parameters by remember(tab, one) { mutableStateOf(false) }
    val sources = if (one) listOf(tab) else browser.tabs.toList()
    Sheet(title, close) {
        Field(name, t(R.string.name), Modifier.testTag("web-save-name"), focus = !one) {
            name = it.take(64)
            page.problem = null
        }
        CopyText(t(R.string.web_storage))
        if (sources.any { it.address.parameters }) Group {
            Toggle(t(R.string.web_parameters), parameters, subtitle = t(R.string.web_sensitive)) { parameters = it }
        }
        for (item in sources) SelectionContainer { CopyText(item.address.saved(parameters)) }
        ErrorNote(page.problem?.let { t(it) })
        Action(title, Modifier.testTag("web-save"), G.Save, enabled = name.isNotBlank()) {
            if (browser.save(name, one, parameters)) close() else page.problem = R.string.web_limit
        }
    }
}
