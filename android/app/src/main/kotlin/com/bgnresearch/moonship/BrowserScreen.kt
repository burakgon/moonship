package com.bgnresearch.moonship

import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.roundToInt

@Composable
internal fun BrowserScreen(fleet: Fleet, page: BrowserPage) {
    val browser = page.browser
    val host = page.host
    val tab = browser.selected
    val private = page.once != null
    val current = page.once?.valid ?: true
    val requester = remember { FocusRequester() }
    BackHandler { page.back(fleet) }
    LaunchedEffect(current, page.departed) {
        if ((page.departed || !current) && fleet.panel === page) fleet.back()
    }
    LaunchedEffect(browser.newLink) {
        val site = browser.newLink ?: return@LaunchedEffect
        browser.newLink = null
        page.visit(site.url)
    }
    LaunchedEffect(page, tab) { requester.requestFocus() }
    LaunchedEffect(page.recorder.failed) {
        if (page.recorder.failed) page.problem = R.string.movie_failed
    }

    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().onPreviewKeyEvent { page.shortcut(it.nativeKeyEvent, fleet) }
            .focusRequester(requester).focusable()) {
            if (!page.full || tab == null) {
                if (tab != null) {
                    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 3.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Tool(if (private) G.X else G.ArrowLeft, t(if (private) R.string.close else R.string.web_back),
                            Modifier.testTag("browser-exit")) {
                            if (page.recorder.busy) page.recorder.stop() else fleet.back()
                        }
                        Column(Modifier.weight(1f).clip(RoundedCornerShape(16.dp))
                            .background(ink.layer).clickable(!private, role = Role.Button) { page.address(true) }
                            .testTag("browser-location").padding(horizontal = 13.dp, vertical = 7.dp)) {
                            Text(tab.address.saved(false), fontWeight = FontWeight.Medium, fontSize = 14.sp,
                                lineHeight = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(if (private) t(R.string.web_private) + " · " + host.profile.name else host.profile.name,
                                color = ink.muted, fontSize = 11.sp, lineHeight = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Tool(G.RefreshCw, t(R.string.refresh), Modifier.testTag("browser-reload"),
                            enabled = tab.ready, onClick = tab::refresh)
                        Tool(G.Ellipsis, t(R.string.web_menu), Modifier.testTag("browser-options")) { page.tool = BrowserTool.Tools }
                    }
                    if (browser.tabs.size > 1) OpenTabs(page, tab)
                } else Top(t(if (private) R.string.web_private else R.string.browser), host.profile.name,
                    { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
                    if (!private) Tool(G.Bookmark, t(R.string.web_saved), Modifier.testTag("browser-saved")) {
                        page.tool = BrowserTool.Saved
                    }
                }
            }
            if (page.tool == null) ErrorNote(page.problem?.let { t(it) })
            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            if (tab != null) {
                if (page.search) FindOnPage(page, tab)
                if (page.picking != null) Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    CopyText(t(R.string.inspect_pick_hint), Modifier.weight(1f))
                    Tool(G.X, t(R.string.cancel)) { page.picking = null }
                }
                if (BrowserDebugging.owner === tab) Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    CopyText(t(R.string.inspect_debug_on), Modifier.weight(1f), color = ink.warning)
                    Tool(G.X, t(R.string.stop)) { BrowserDebugging.disable(tab) }
                }
                Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                    key(tab) { PageSurface(tab, !host.background) }
                    page.picking?.let { PickSurface(page, it) }
                    if (page.recorder.busy) DraggableOverlay(top = true) { position, drag ->
                        RecordingBadge(page.recorder, position.pointerInput(drag) {
                            detectDragGestures { change, delta -> change.consume(); drag(delta) }
                        })
                    }
                }
                if (!page.full) Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                    horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                    Tool(G.ChevronLeft, t(R.string.back), Modifier.testTag("web-back"), enabled = tab.back && tab.ready,
                        onClick = tab::previous)
                    Tool(G.ChevronRight, t(R.string.web_forward), Modifier.testTag("web-forward"),
                        enabled = tab.next && tab.ready, onClick = tab::forward)
                    if (!private) {
                        Tool(G.Plus, t(R.string.web_new), Modifier.testTag("web-new")) { page.address(false) }
                        Box {
                            Tool(G.PanelsTopLeft, t(R.string.web_tabs), Modifier.testTag("web-tabs")) {
                                page.tool = BrowserTool.Tabs
                            }
                            Badge(Modifier.align(Alignment.TopEnd).padding(2.dp), containerColor = ink.tint,
                                contentColor = ink.layer) { Text(browser.tabs.size.toString()) }
                        }
                    }
                    Tool(G.TextSearch, t(R.string.web_find), Modifier.testTag("web-find"), enabled = tab.loadedPage) {
                        page.search = !page.search
                        if (!page.search) tab.clearMatches()
                    }
                    Tool(G.Maximize, t(R.string.full_screen), Modifier.testTag("web-full")) { page.full = true }
                }
            } else if (!private && !page.busy) BrowserStart(fleet, page)
        }
        if (page.full && tab != null) FloatingBrowserTools(page)
    }
    BrowserDialogs(fleet, page)
    page.inspection?.let { WebInspectorSheet(fleet, page, it) }
}

@Composable
private fun ColumnScope.BrowserStart(fleet: Fleet, page: BrowserPage) {
    val host = page.host
    val browser = page.browser
    Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally) {
        Column(Modifier.widthIn(max = 600.dp), verticalArrangement = Arrangement.spacedBy(13.dp)) {
            Spacer(Modifier.height(10.dp))
            Glyph(G.Compass, size = 43.dp)
            Text(t(R.string.web_title), fontSize = 25.sp, lineHeight = 29.sp, fontWeight = FontWeight.SemiBold)
            CopyText(t(R.string.web_hint, host.profile.name))
            Action(t(R.string.web_url), Modifier.testTag("browser-enter"), G.Globe) { page.address(false) }
            Group {
                if (host.profile.isBridge) host.selectedSession?.let { source ->
                    DesktopTabsLink(fleet, source)
                    Rule()
                }
                Detail(t(R.string.web_apps), Modifier.testTag("browser-servers"), icon = G.Radio,
                    enabled = host.canReadServices) { fleet.open(ServicesPage(host)) }
                Rule()
                Detail(t(R.string.web_forwarding), Modifier.testTag("browser-ports"), icon = G.Cable) {
                    fleet.open(PortsPage(host))
                }
                if (browser.closed.isNotEmpty()) {
                    Rule()
                    Detail(t(R.string.web_reopen), Modifier.testTag("browser-reopen"),
                        subtitle = browser.closed.first().checked().authority, icon = G.RotateCcw, enabled = !page.busy) {
                        page.reopen()
                    }
                }
            }
            WebSuggestions(page)
        }
    }
}

@Composable
private fun OpenTabs(page: BrowserPage, tab: WebTab) {
    val tabs = page.browser.tabs
    val state = rememberLazyListState()
    LaunchedEffect(tab, tabs.size) {
        val index = tabs.indexOf(tab)
        if (index >= 0) state.scrollToItem(index)
    }
    LazyRow(Modifier.padding(bottom = 4.dp), state = state, contentPadding = PaddingValues(horizontal = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(tabs, key = { it.id }) { current ->
            Row(Modifier.widthIn(max = 210.dp).clip(RoundedCornerShape(14.dp))
                .background(if (tab === current) ink.tint.copy(alpha = .12f) else ink.layer)
                .clickable(role = Role.Tab) { page.select(current) }.semantics { selected = tab === current }
                .padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(current.label, Modifier.weight(1f, fill = false), fontSize = 13.sp, lineHeight = 17.sp,
                    color = if (tab === current) ink.tint else ink.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Tool(G.X, t(R.string.web_close)) { page.closeTab(current) }
            }
        }
    }
}

@Composable
private fun FindOnPage(page: BrowserPage, tab: WebTab) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
        Field(tab.finding, t(R.string.web_find), Modifier.weight(1f).testTag("browser-find"), focus = true,
            submit = { tab.view?.findNext(true) }) { tab.find(it.take(2048)) }
        Text("${tab.match}/${tab.matches}", Modifier.padding(horizontal = 5.dp), color = ink.muted, fontSize = 12.sp)
        Tool(G.ArrowUp, t(R.string.previous), enabled = tab.matches > 0) { tab.view?.findNext(false) }
        Tool(G.ArrowDown, t(R.string.next), enabled = tab.matches > 0) { tab.view?.findNext(true) }
        Tool(G.X, t(R.string.close), Modifier.testTag("close-find")) { tab.clearMatches(); page.search = false }
    }
}

@Composable
private fun PageSurface(tab: WebTab, foreground: Boolean) {
    val context = LocalContext.current
    val ready = tab.ready && foreground
    val web = tab.view
    val issue = tab.problem
    LaunchedEffect(tab, ready, issue) { if (ready && issue == null) tab.create(context) }
    DisposableEffect(tab, web, context, ready, tab.browser.activation) {
        if (ready && web != null) tab.attach(context)
        onDispose { if (web != null) tab.pause() }
    }
    Box(Modifier.fillMaxSize().clipToBounds().background(ink.base), contentAlignment = Alignment.Center) {
        when {
            issue != null -> Column(Modifier.widthIn(max = 560.dp).padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Glyph(G.Globe, size = 38.dp, tint = ink.warning)
                CopyText(t(issue))
                if (ready) Action(t(R.string.refresh), icon = G.RefreshCw, onClick = tab::refresh)
            }
            !ready -> CopyText(t(R.string.web_wait), Modifier.padding(25.dp))
            web == null -> CircularProgressIndicator()
            else -> key(web) {
                val viewport = tab.viewport
                AndroidView(
                    factory = { activity ->
                        (web.parent as? ViewGroup)?.removeView(web)
                        FrameLayout(activity).apply {
                            addView(web, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
                        }
                    },
                    modifier = Modifier.fillMaxSize().testTag("browser-view").layout { node, constraints ->
                        val available = constraints.maxWidth
                        val height = constraints.maxHeight
                        val requested = if (viewport == 0) available else viewport.dp.roundToPx().coerceAtMost(6_144)
                        val scale = minOf(1f, available.toFloat() / maxOf(1, requested))
                        val drawnWidth = minOf(available, requested)
                        val drawnHeight = if (scale > 0) (height / scale).roundToInt().coerceAtMost(8_192) else 0
                        val child = node.measure(Constraints.fixed(requested, drawnHeight))
                        layout(available, height) {
                            child.placeWithLayer((available - drawnWidth) / 2, 0) {
                                transformOrigin = TransformOrigin(0f, 0f)
                                scaleX = scale
                                scaleY = scale
                            }
                        }
                    },
                    onRelease = { it.removeAllViews() },
                )
                if (tab.progress < 100) LinearProgressIndicator(progress = { tab.progress / 100f },
                    modifier = Modifier.align(Alignment.TopCenter).fillMaxWidth())
            }
        }
    }
}

@Composable
internal fun DraggableOverlay(top: Boolean = false, content: @Composable (Modifier, (Offset) -> Unit) -> Unit) {
    var position by remember { mutableStateOf<Offset?>(null) }
    var controls by remember { mutableStateOf(IntSize.Zero) }
    BoxWithConstraints(Modifier.fillMaxSize().padding(10.dp)) {
        val right = maxOf(0, constraints.maxWidth - controls.width).toFloat()
        val bottom = maxOf(0, constraints.maxHeight - controls.height).toFloat()
        val start = Offset(right, if (top) 0f else bottom)
        val origin = position ?: start
        val current = Offset(origin.x.coerceIn(0f, right), origin.y.coerceIn(0f, bottom))
        val drag = remember(right, bottom, top) {
            { delta: Offset ->
                val value = (position ?: start) + delta
                position = Offset(value.x.coerceIn(0f, right), value.y.coerceIn(0f, bottom))
            }
        }
        content(Modifier.offset { IntOffset(current.x.roundToInt(), current.y.roundToInt()) }
            .onSizeChanged { controls = it }, drag)
    }
}

@Composable
private fun FloatingBrowserTools(page: BrowserPage) {
    DraggableOverlay { placement, drag ->
        Row(placement.clip(RoundedCornerShape(24.dp)).background(ink.layer.copy(alpha = .95f))
            .border(1.dp, ink.hairline, RoundedCornerShape(24.dp)), verticalAlignment = Alignment.CenterVertically) {
            val message = t(R.string.web_drag)
            Box(Modifier.size(48.dp).semantics { contentDescription = message }
                .pointerInput(drag) {
                    detectDragGestures { change, delta -> change.consume(); drag(delta) }
                }, contentAlignment = Alignment.Center) { Glyph(G.GripVertical, tint = ink.quiet) }
            Tool(G.Ellipsis, t(R.string.web_menu), Modifier.testTag("web-float-menu")) { page.tool = BrowserTool.Tools }
            Tool(G.Minimize, t(R.string.exit_full_screen), Modifier.testTag("web-show-controls")) { page.full = false }
        }
    }
}
