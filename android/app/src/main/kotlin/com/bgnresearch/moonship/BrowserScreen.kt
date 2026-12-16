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
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().onPreviewKeyEvent { page.shortcut(it.nativeKeyEvent, fleet) }
            .focusRequester(requester).focusable()) {
            // One bar: out, back and forward, the address, the menu. Full screen puts it away.
            if (!page.full || tab == null) {
                if (tab != null) Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 4.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Tool(if (private) G.X else G.ArrowLeft, t(if (private) R.string.close else R.string.web_back),
                        Modifier.testTag("browser-exit")) { fleet.back() }
                    Tool(G.ChevronLeft, t(R.string.back), Modifier.testTag("web-back").size(40.dp), enabled = tab.back && tab.ready,
                        onClick = tab::previous)
                    Tool(G.ChevronRight, t(R.string.web_forward), Modifier.testTag("web-forward").size(40.dp),
                        enabled = tab.next && tab.ready, onClick = tab::forward)
                    Row(Modifier.weight(1f).height(38.dp).clip(RoundedCornerShape(19.dp)).background(ink.text.copy(alpha = .08f))
                        .clickable(!private, role = Role.Button) { page.address(true) }.testTag("browser-location")
                        .padding(start = 14.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(tab.address.saved(false), Modifier.weight(1f), fontSize = 14.sp, maxLines = 1,
                            overflow = TextOverflow.Ellipsis, color = ink.text)
                        if (browser.tabs.size > 1) Box(Modifier.padding(start = 6.dp).size(22.dp)
                            .border(1.5.dp, ink.muted, RoundedCornerShape(6.dp)).clickable(!private) { page.tool = BrowserTool.Tabs }
                            .testTag("web-tabs"), contentAlignment = Alignment.Center) {
                            Text(browser.tabs.size.toString(), fontSize = 11.sp, fontWeight = FontWeight.SemiBold, color = ink.muted)
                        }
                    }
                    Box {
                        var menu by remember { mutableStateOf(false) }
                        Tool(G.Ellipsis, t(R.string.web_menu), Modifier.testTag("browser-options")) { menu = true }
                        BrowserMenu(fleet, page, tab, menu) { menu = false }
                    }
                } else if (private) Top(t(R.string.web_private), host.profile.name,
                    { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) }) {
                } else EmptyBar(fleet, page)
            }
            if (page.tool == null) ErrorNote(page.problem?.let { t(it) })
            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            if (tab != null) {
                if (page.search) FindOnPage(page, tab)
                Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                    key(tab) { PageSurface(tab, !host.background) }
                }
            } else if (!private && !page.busy) BrowserStart(fleet, page)
        }
        if (page.full && tab != null) FloatingBrowserTools(page)
    }
    BrowserDialogs(fleet, page)
}

/** The empty browser: the same bar, its address field ready for an address or a port. */
@Composable
private fun EmptyBar(fleet: Fleet, page: BrowserPage) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(page) { focus.requestFocus() }
    Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Tool(G.ArrowLeft, t(R.string.web_back), Modifier.testTag("browser-exit")) { fleet.back() }
        val hint = t(R.string.web_address_or_port)
        androidx.compose.foundation.text.BasicTextField(page.edit, { page.edit = it.take(8192); page.problem = null },
            Modifier.weight(1f).height(38.dp).focusRequester(focus).testTag("web-address")
                .semantics { contentDescription = hint },
            singleLine = true, textStyle = androidx.compose.ui.text.TextStyle(color = ink.text, fontSize = 15.sp),
            cursorBrush = androidx.compose.ui.graphics.SolidColor(ink.tint),
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri,
                imeAction = androidx.compose.ui.text.input.ImeAction.Go),
            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onGo = { page.visit(page.edit) })) { field ->
            Box(Modifier.fillMaxSize().clip(RoundedCornerShape(19.dp)).background(ink.text.copy(alpha = .08f)).padding(horizontal = 14.dp),
                contentAlignment = Alignment.CenterStart) {
                if (page.edit.isEmpty()) Text(hint, color = ink.quiet, fontSize = 15.sp)
                field()
            }
        }
        Spacer(Modifier.width(8.dp))
    }
}

@Composable
private fun ColumnScope.BrowserStart(fleet: Fleet, page: BrowserPage) {
    // Under the bar only the computer's development servers.
    Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 8.dp, vertical = 6.dp)) {
        BrowserServers(page, several = fleet.saved.count { it.profile.isBridge && it.interactive } > 1)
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
            Tool(G.Minimize, t(R.string.exit_full_screen), Modifier.testTag("web-show-controls")) { page.full = false }
        }
    }
}

/** The browser's menu: what the brief keeps, nothing more. */
@Composable
private fun BrowserMenu(fleet: Fleet, page: BrowserPage, tab: WebTab, open: Boolean, dismiss: () -> Unit) {
    val context = LocalContext.current
    val private = page.once != null
    DropdownMenu(open, dismiss) {
        Choice(G.RefreshCw, R.string.refresh, "browser-reload", enabled = tab.ready) { dismiss(); tab.refresh() }
        if (!private) {
            Choice(G.Plus, R.string.web_new, "web-new") { dismiss(); page.address(false) }
            Choice(G.PanelsTopLeft, R.string.web_tabs, "web-tabs-menu") { dismiss(); page.tool = BrowserTool.Tabs }
        }
        Choice(G.TextSearch, R.string.web_find, "web-find", enabled = tab.loadedPage) {
            dismiss()
            page.search = true
        }
        Choice(G.ExternalLink, R.string.web_share, "web-share") {
            dismiss()
            val send = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain")
                .putExtra(android.content.Intent.EXTRA_TEXT, tab.address.url)
            try { context.startActivity(android.content.Intent.createChooser(send, null)) } catch (_: android.content.ActivityNotFoundException) {}
        }
        DropdownMenuItem(text = { Text(t(R.string.web_desktop)) }, leadingIcon = { Glyph(G.Monitor, tint = ink.muted, size = 20.dp) },
            trailingIcon = { Checkbox(tab.desktop, null, colors = CheckboxDefaults.colors(checkedColor = ink.text, checkmarkColor = ink.base)) },
            enabled = tab.ready, modifier = Modifier.testTag("web-desktop"), onClick = { tab.desktopMode(!tab.desktop) })
        if (!private) Choice(G.PencilLine, R.string.web_markup, "web-capture", enabled = tab.loadedPage) { dismiss(); page.capture(fleet) }
        Choice(G.Maximize, R.string.full_screen, "web-full") { dismiss(); page.full = true }
        if (!private) {
            HorizontalDivider(color = ink.hairline)
            Choice(G.X, R.string.web_close, "web-close", danger = true) { dismiss(); page.closeTab(tab) }
        }
    }
}
