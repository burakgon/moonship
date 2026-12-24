package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.BaseList
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.StepLine
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.keepsFocus
import com.bgnresearch.moonship.kit.tagged
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch

/* What the page of new work shows, in a session's own frame: a conversation that has not begun. Its name is the project, a menu of the projects. Over the field stand
 * the two places the work can go to and who does it, each choice in sight; above them the Terminals that are open there and the project's last conversations, to go on
 * with one of those instead. The words stand there as said once they are sent, and the page goes over into the session. */

@Composable
internal fun NewWorkScreen(fleet: Fleet, page: NewWork) {
    val draft = page.draft
    val now = page.now()
    val host = now.there?.let { fleet.lookup(it.id) }
    val slow = reads(page, now, host)
    val keyboard = LocalSoftwareKeyboardController.current
    val focuses = LocalFocusManager.current
    val connect = connecting(fleet)
    // Only where that asks nothing of the person first: they pressed a project, and no sign-in.
    LaunchedEffect(page.reaches, host) {
        if (!page.reaches || host == null) return@LaunchedEffect
        page.reaches = false
        if (!host.online && !host.connecting && wayBack(host.failure, host.needsLogin) == WayBack.Connect) connect(host)
    }
    val rest: () -> Unit = {
        keyboard?.hide()
        focuses.clearFocus()
    }
    val source = now.source
    val able = fleet.saved.filter { it.profile.isBridge && it.interactive && it.projects.known }
    Column(Modifier.fillMaxSize().testTag("new-workspace-page")) {
        PageHead(if (source == null) t(R.string.new_work) else visibleText(source.project),
            subtitle = listOfNotNull(if (source == null) null else t(R.string.new_work_kind), host?.takeIf { fleet.saved.size > 1 }?.let { visibleText(it.profile.name) })
                .joinToString(" · ").ifEmpty { null },
            back = { fleet.back() }, tag = "new-work", menu = if (page.sent != null || able.isEmpty()) null else ({ projects(page, now, able) }))
        StartRoom(page, now, host, Modifier.weight(1f), rest)
        val claim = now.claim(appWords(), planClock(host?.clockNow ?: 0), away = host?.online != true, sent = page.sent != null, slow,
            unread = host?.projects?.let { if (it.legacy) R.string.project_old else it.failure }?.let { t(it) })
        StartFoot(Modifier.align(Alignment.CenterHorizontally).widthIn(max = Measure.page).foot(),
            claim = if (claim == null) null else ({ StartNotice(page, host, claim, rest) }),
            choices = if (page.sent != null) null else ({ StartChoices(page, now, host) })) {
            StartField(page, now) {
                rest()
                fleet.send(page, now)
            }
        }
    }
    page.refusal?.let { NotResumed(it) { page.refusal = null } }
    // What stood in the field was taken out, by whichever way: nothing is missed for it any more.
    LaunchedEffect(draft) { snapshotFlow { draft.words.isEmpty() }.drop(1).collect { if (it) draft.emptied() } }
}

/** Every project of the computers that are reached, and a folder to make one of. Several computers name theirs. */
private fun MenuRows.projects(page: NewWork, now: StartNow, able: List<Computer>) {
    for (host in able) group(if (able.size > 1) visibleText(host.profile.name) else null) {
        val listing = host.projects.listing
        val there = StartThere(host.id, "", listing)
        for (item in listing.primaries()) if (there.canStart(item)) item(visibleText(item.project), tag = "new-work-project-" + item.root,
            chosen = host.id == now.there?.id && item.root == now.source?.root, mark = { Tile(item.project, host.hueOf(item.root), 24.dp, item.mark) }) { page.move(host, item) }
    }
    val host = able.firstOrNull { it.id == now.there?.id } ?: return
    group { item(t(R.string.home_open_folder), G.FolderPlus, "new-work-folder") { page.fleet.open(AddProject(host)) } }
}

// What it reads.

/** What the page asks the computer for while it is seen: the project's branches and what its folder holds, the conversations, and what the agent's plan and models
 * are. What was read before stands meanwhile, so that nothing moves. True once the computer lets the page wait for its projects. */
@Composable
private fun reads(page: NewWork, now: StartNow, host: Computer?): Boolean {
    val draft = page.draft
    val source = now.source
    val sent = page.sent != null
    LaunchedEffect(draft, host, source, now.known, sent, draft.found == null, now.agent, now.last) { if (!sent) draft.hold(now) }
    val waits = host?.online == true && !now.known
    var slow by remember(host) { mutableStateOf(false) }
    LaunchedEffect(host, waits) {
        slow = false
        if (!waits) return@LaunchedEffect
        delay(600)
        slow = true
    }
    /** The connection the computer can be asked on now. */
    val link = host?.connectionId?.takeIf { host.interactive && now.known }
    LaunchedEffect(host, link, source?.id) {
        if (host == null || link == null || source == null || now.gone || !source.git) return@LaunchedEffect
        val read = ask { ProjectDirectory(host::request).bases(source.id) } ?: return@LaunchedEffect
        val before = page.branches?.takeIf { it.computer == host.id && it.root == source.root }
        page.branches = StartBranches(host.id, source.id, source.root, read.bases, read.changed?.takeIf { source.folder == source.root } ?: before?.changed, before?.naming)
    }
    /** The project, once it is known to have branches to start from. */
    val started = now.branches?.source?.takeIf { now.git }
    // How the computer names a new branch, and whose commands go without the project's variables: that is to be known where there are no branches, too.
    LaunchedEffect(host, link, if (now.git) started else source?.id) {
        if (host == null || link == null || source == null || now.git && started == null) return@LaunchedEffect
        val naming = try {
            val settings = ProjectDirectory(host::request).answer("settings", source.root)
            page.withheld = StartWithheld.of(host.id, source.root, settings)
            BranchNaming.of(settings)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            // A computer of before these settings names every branch alike.
            if (error.remoteWords() == null) return@LaunchedEffect
            BranchNaming()
        }
        page.branches = page.branches?.let { if (it.source == started) it.copy(naming = naming) else it }
    }
    // The files of the project's own folder are counted once more as soon as nobody is at work in it. Where the page was opened from another row they did not come along
    // with the branches.
    val busy = now.busy
    val home = now.home
    var worked by remember(host, source?.root) { mutableStateOf(false) }
    LaunchedEffect(host, link, started, busy) {
        if (busy) worked = true
        if (busy || host == null || link == null || started == null || home == null || home.id == started && !worked) return@LaunchedEffect
        if (host.projects.listing.lastStart?.place == null) return@LaunchedEffect
        val changed = ask { ProjectDirectory(host::request).bases(home.id) }?.changed ?: return@LaunchedEffect
        worked = false
        page.branches = page.branches?.let { if (it.source == started) it.copy(changed = changed) else it }
    }
    LaunchedEffect(host, link) {
        if (host == null || link == null) return@LaunchedEffect
        if (host.conversations.able) host.conversations.freshen()
        if (host.agentProfiles != null) host.readPlans()
    }
    val program = now.program?.takeIf { now.profile != null }
    LaunchedEffect(host, link, program) { if (host != null && link != null && program != null) host.readModels(program) }
    return slow && waits
}

/** The branches, none of them where the project has no commit yet; null where the computer gave no answer. */
private suspend fun ask(read: suspend () -> BaseList): BaseList? = try {
    read()
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (error: Exception) {
    if (error.remoteWords() == NO_COMMIT) BaseList(emptyList()) else null
}

// Over the field.

/** The room over the field: what is open in the project, and its last conversations; what was said, once it is sent; else who will answer, or what is missing. A tap
 * beside all that puts the keyboard away. */
@Composable
private fun StartRoom(page: NewWork, now: StartNow, host: Computer?, modifier: Modifier, rest: () -> Unit) {
    val puts = Modifier.pointerInput(rest) { detectTapGestures { rest() } }
    Box(modifier.fillMaxWidth().clipToBounds().then(puts), contentAlignment = Alignment.TopCenter) {
        val sent = page.sent
        val source = now.source
        val book = host?.conversations
        when {
            sent != null -> StartSaid(sent.order, Modifier.widthIn(max = Measure.page))
            source == null -> if (host != null && now.known) {
                val name = visibleText(host.profile.name)
                PlaceState(PlaceState.Empty, name, tag = "new-workspace-empty", failed = "", empty = PlaceWords(t(R.string.new_work_no_project),
                    t(R.string.new_work_no_project_way, name), t(R.string.home_open_folder).takeIf { host.interactive }, G.Folder) { page.fleet.open(AddProject(host)) })
            }
            else -> {
                val open = now.open
                val listing = host?.projects?.listing
                val rows = book?.takeIf { it.able }?.rows
                val talks = remember(rows, listing, source.root) { if (rows == null || listing == null) emptyList() else resting(rows, listing, source) }
                if (open.isNotEmpty() || talks.isNotEmpty()) StartRows(page, host, open, talks, rest)
                // While the conversations are on their way nothing stands in their place, to go again as they come.
                else if (now.known && book?.awaited != true) StartBeginning(now)
            }
        }
    }
}

/** What is open comes first: where the keyboard takes the room, the older conversations are the first to go under the card. */
@Composable
private fun StartRows(page: NewWork, host: Computer?, open: List<Plain>, talks: List<Conversation>, rest: () -> Unit) {
    if (host == null) return
    val fleet = page.fleet
    val rows = ListPage(fleet, beside = false, minutes(), remember { OpenRow() }, searching = false, at = { "" }, connect = {})
    val state = rememberLazyListState()
    // Who scrolls looks at the rows.
    LaunchedEffect(state) { state.interactionSource.interactions.collect { if (it is DragInteraction.Start) rest() } }
    LazyColumn(Modifier.widthIn(max = Measure.page).wholeOrNot(64.dp)
        .fades(16.dp, vertical = true, { if (state.canScrollBackward) 0f else 1f }, { if (state.canScrollForward) 0f else 1f }).testTag("new-workspace-rows"), state,
        contentPadding = PaddingValues(bottom = Measure.gap)) {
        if (open.isNotEmpty()) {
            item("open") { SectionTitle(t(R.string.new_work_open), tag = "new-workspace-open") }
            items(open, { "open/${it.terminal}" }) { one ->
                val ended = t(R.string.new_work_ended)
                val name = visibleText(one.name)
                RowFrame(rows, "open/${one.terminal}", "new-workspace-open-${one.terminal}", if (one.ended) "$name, $ended" else name, press = {
                    rest()
                    fleet.show(host, one.terminal)
                }, mark = { Glyph(G.SquareTerminal, tint = ink.muted, size = ListSize.mark) }) {
                    RowWords(ListType.name, { laid ->
                        // Several of them can begin alike: the end is what tells them apart.
                        if (largeText) RowName(name, 0, ink.text, laid)
                        else Text(name, color = ink.text, style = ListType.name, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, onTextLayout = laid)
                    }, end = { if (one.ended) Text(ended, color = ink.muted, style = ListType.age, maxLines = 1, softWrap = false) })
                }
            }
        }
        if (talks.isNotEmpty()) {
            item("resume") { SectionTitle(t(R.string.new_work_resume), tag = "new-workspace-resume") }
            items(talks, { "talk/${it.agent}/${it.id}" }) { talk -> TalkLine(rows, host, talk, project = null, first = rest) { page.refusal = it } }
        }
    }
}

/** All the room there is, or none where that is lower than a title with a line of a row: a slice of words says nothing. */
private fun Modifier.wholeOrNot(least: Dp) = layout { measurable, constraints ->
    val whole = constraints.maxHeight >= least.roundToPx()
    val placed = measurable.measure(constraints.copy(minHeight = 0, maxHeight = maxOf(constraints.maxHeight, least.roundToPx())))
    layout(placed.width, if (whole) placed.height else 0) { if (whole) placed.place(0, 0) }
}

/** What was said with Start, as the conversation will show it and where it will stand there, at the foot; and what went with it. */
@Composable
private fun StartSaid(order: StartOrder, modifier: Modifier) = BoxWithConstraints(modifier.fillMaxSize(), contentAlignment = Alignment.BottomEnd) {
    val spoken = t(R.string.said_by_you, order.words)
    val wide = maxWidth
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState(), reverseScrolling = true).padding(start = Measure.margin, end = Measure.margin, top = 18.dp, bottom = 8.dp),
        horizontalAlignment = Alignment.End) {
        for (file in order.files) ChatFileChip(file.name, Modifier.padding(bottom = 4.dp).widthIn(max = 300.dp))
        // Where they are not what the work is called.
        if (order.asks && order.words.isNotBlank()) Text(order.words, Modifier.widthIn(max = wide * .84f).clip(RoundedCornerShape(20.dp)).background(Plane.field)
            .semantics { contentDescription = spoken }.testTag("new-workspace-said").padding(horizontal = 15.dp, vertical = 10.dp),
            color = ink.text, fontSize = ChatSizes.text, lineHeight = 22.sp, letterSpacing = 0.sp)
    }
}

/** Before the first conversation of a project: who will answer, in the middle of the room, as a chat nothing was said in shows it; as much of it as fits. */
@Composable
private fun StartBeginning(now: StartNow) = Layout(listOf({ AgentTile(now.program, 52.dp) }, {
    val name = now.there?.name.orEmpty()
    Column(Modifier.widthIn(max = 420.dp).semantics(mergeDescendants = true) {}.testTag("new-workspace-beginning"), Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) {
        NameText(if (now.agent.isEmpty()) t(R.string.terminal) else now.title, style = Type.title.copy(fontWeight = FontWeight.SemiBold), align = TextAlign.Center, maxLines = 2)
        now.model?.let { NameText(it, color = ink.muted, style = Type.second, align = TextAlign.Center, maxLines = 1) }
        // One of before the first message: what is written names the work.
        val lacks = if (now.there?.agents == false) t(R.string.new_work_no_agent, name) else if (!now.tasks) t(R.string.new_work_older, name) else null
        if (lacks != null) NameText(lacks, color = ink.muted, style = Type.second, align = TextAlign.Center)
    }
}), Modifier.fillMaxSize()) { (tiles, words), space ->
    val said = words.first().measure(Constraints(maxWidth = (space.maxWidth - 64.dp.roundToPx()).coerceAtLeast(0)))
    val tile = tiles.first().measure(Constraints())
    val both = tile.height + 14.dp.roundToPx() + said.height
    layout(space.maxWidth, space.maxHeight) {
        val x = (space.maxWidth - said.width) / 2
        if (both <= space.maxHeight) {
            val top = (space.maxHeight - both) / 2
            tile.placeRelative((space.maxWidth - tile.width) / 2, top)
            said.placeRelative(x, top + both - said.height)
        } else if (said.height <= space.maxHeight) said.placeRelative(x, (space.maxHeight - said.height) / 2)
    }
}

// The foot.

/** The field, the choices on it, and over them what there is to say. The field has its room first. What is said comes before the choices where the keyboard leaves too
 * little for both: they are back once it is down. */
@Composable
private fun StartFoot(modifier: Modifier, claim: (@Composable () -> Unit)?, choices: (@Composable () -> Unit)?, field: @Composable () -> Unit) {
    val large = largeText
    Layout(listOf(claim ?: {}, choices ?: {}, field), modifier) { (claims, chosen, fields), space ->
        val side = FOOT_SIDE.roundToPx()
        val wide = (space.maxWidth - side * 2).coerceAtLeast(0)
        val top = (if (space.maxHeight < LOW.roundToPx()) 2.dp else 6.dp).roundToPx()
        val under = 4.dp.roundToPx()
        val gap = Measure.gap.roundToPx()
        val pill = fields.first().measure(Constraints(wide, wide, 0, (space.maxHeight - top - under).coerceAtLeast(0)))
        val room = (space.maxHeight - top - under - pill.height).coerceAtLeast(0)
        val line = Measure.line.roundToPx()
        // A line of it, and in large words the way on under that.
        val kept = if (claims.isEmpty()) 0 else (line * if (large) 3f else 1.5f).toInt() + gap
        val card = chosen.firstOrNull()?.measure(Constraints(wide, wide, 0, (room - kept).coerceAtLeast(0)))
        val over = claims.firstOrNull()?.measure(Constraints(wide, wide, 0, maxOf(line, room - (card?.height ?: 0) - gap)))
        val said = if (over == null) 0 else over.height + gap
        val high = top + said + (card?.height ?: 0) + pill.height + under
        layout(space.maxWidth, minOf(high, space.maxHeight)) {
            // What is higher than its room goes up under the head of the page, never down under the keyboard.
            var y = minOf(high, space.maxHeight) - high + top
            over?.placeRelative(side, y)
            y += said
            card?.placeRelative(side, y)
            pill.placeRelative(side, y + (card?.height ?: 0))
        }
    }
}

/** The page is a low one, as over the keyboard on a small screen. */
private val LOW = 400.dp

/** The one thing there is to say of it now. Longer than its room it scrolls, with the field in sight under it. Where the keyboard leaves hardly any the words are
 * written smaller: what leads on stands under large ones, and out of sight nobody would look for it. */
@Composable
private fun StartNotice(page: NewWork, host: Computer?, claim: StartClaim, rest: () -> Unit) {
    // A tap on it puts the keyboard away: it may be all there is over that.
    val plane = Modifier.clip(RoundedCornerShape(Measure.corner)).pointerInput(rest) { detectTapGestures { rest() } }.verticalScroll(rememberScrollState())
    Box(plane) { if (crowded()) OneRow { StartLine(page, host, claim) } else StartLine(page, host, claim) }
}

@Composable
private fun StartLine(page: NewWork, host: Computer?, claim: StartClaim) {
    when (claim) {
        StartClaim.Net -> if (host != null) ConnectionLine(page.fleet, host, tag = "new-workspace-connect")
        StartClaim.Sent -> page.sent?.let { Going(it) }
        StartClaim.Waits -> NetLine(Net.Dialing, t(R.string.new_work_waits), tag = "new-workspace-waits")
        is StartClaim.Unread -> NetLine(Net.Failed, claim.why, tag = "new-workspace-read", action = t(R.string.kit_try_again)) {
            host?.scope?.launch { host.projects.refresh(explicit = true) }
        }
        is StartClaim.Failed -> NetLine(Net.Failed, saidSentences(claim.why), tag = "new-workspace-problem")
        is StartClaim.Stays -> NetLine(Net.NeedsYou, claim.why, tag = "new-workspace-note")
        is StartClaim.Spent -> NetLine(Net.Limited, claim.why, tag = "new-workspace-spent")
        StartClaim.Withheld -> NetLine(Net.Terminal, t(R.string.new_work_withheld), tag = "new-workspace-withheld")
    }
}

/** It is on its way, and for how long once that is worth a word. */
@Composable
private fun Going(start: Starting) {
    var now by remember(start) { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(start) {
        while (true) {
            delay(1_000 - (System.currentTimeMillis() - start.began).mod(1_000L))
            now = System.currentTimeMillis()
        }
    }
    val since = now - start.began
    StepLine(t(R.string.new_work_starting), tag = "new-workspace-starting", detail = if (since < 3_000) null else duration(since))
}

/** The field as a chat has it: "+", the words, and Start. Once they are sent it is free, and waits for the conversation. */
@Composable
private fun StartField(page: NewWork, now: StartNow, start: () -> Unit) {
    val draft = page.draft
    val sent = page.sent
    val asks = sent?.order?.asks ?: (!now.known || now.asks)
    val none = remember { TextFieldState() }
    val field = if (sent == null) draft.field else none
    val program = now.program
    val hints = when {
        !asks -> listOf(t(R.string.new_work_name), t(R.string.new_work_name_short))
        program == null -> listOf(t(R.string.new_work_message))
        else -> listOf(t(R.string.new_work_ask, program.label), t(R.string.new_work_message))
    }
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val typing = focused && keyboardUp()
    // Where there is no project yet, its folder comes first.
    KeyboardOnCall(page.calls, focus, there = sent == null && (!now.known || now.source != null), called = page::called)
    ChatPill(field, hints, typing, Modifier,
        files = { if (sent == null && (draft.files.isNotEmpty() || draft.reading.isNotEmpty())) EnclosedRow("new-workspace-files") { EnclosedFiles(draft.files, draft.reading, draft::remove) } },
        add = { AddFiles(page.fleet, draft, enabled = sent == null && asks) },
        act = { RoundButton(t(R.string.new_work_start), "start-workspace", sent == null && now.ready, waits = page.opening || sent == null && draft.reading.isNotEmpty(), press = start) },
        // Large words leave room for what stands over them.
        share = if (largeText) .25f else .4f) {
        BasicTextField(field, Modifier.fillMaxWidth().keepsFocus(field, asks = false, focus) { focused = it }.onPreviewKeyEvent { key ->
            // As in a chat: Return starts it, and with Shift begins a line. Held down it goes once.
            if (key.key != Key.Enter && key.key != Key.NumPadEnter || key.isShiftPressed) return@onPreviewKeyEvent false
            if (key.type == KeyEventType.KeyDown && key.nativeKeyEvent.repeatCount == 0 && now.ready) start()
            true
        }.semantics { contentDescription = hints.first() }.tagged(if (sent == null) "new-workspace-task" else ""), enabled = sent == null,
            textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue), lineLimits = TextFieldLineLimits.MultiLine(1, LINES),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
            decorator = { words ->
                Box(Modifier.padding(vertical = AROUND)) {
                    if (field.text.isEmpty()) PillHint(hints)
                    words()
                }
            })
    }
}

/** "+": what goes with the words. Where these only name the work nothing can. */
@Composable
private fun AddFiles(fleet: Fleet, draft: StartDraft, enabled: Boolean) {
    val pickers = chatPickers("new-work-" + draft.id, draft) { fleet.notice = it }
    val camera = hasCamera()
    var open by remember { mutableStateOf(false) }
    Box {
        HeadControl(G.Plus, t(R.string.foot_add), tag = "new-workspace-attach", enabled = enabled) { open = true }
        MenuPopup(open, { open = false }) { chosenBy(pickers, files = true, pictures = true, camera) }
    }
}

// Another branch to start from.

/** Every branch of the project, on the computer and on its remotes, to find the one a new branch starts from. */
internal class BranchSheet(val page: NewWork) : Panel, Overlay {
    val draft = page.draft
    val query = TextFieldState()
    override val subject: Any get() = listOf("start-branches", draft.id)
}

@Composable
internal fun BranchSheetScreen(fleet: Fleet, sheet: BranchSheet) {
    val page = sheet.page
    val now = page.now()
    // Other words stand in the field: a branch would be chosen for them.
    LaunchedEffect(page.draft === sheet.draft) { if (page.draft !== sheet.draft) fleet.close(sheet) }
    WholeSheet(t(R.string.branch_other), { if (fleet.panel === sheet) fleet.back() }, "branches") { go ->
        SearchField(sheet.query, t(R.string.branch_find), "branch-query", most = 256)
        val typed = sheet.query.text.toString()
        val all = now.branches?.bases.orEmpty()
        val found = remember(all, typed) { ClientSearch(typed).let { search -> all.filter { search.score(it.name) != null } } }
        val first = now.defaultBase?.name
        if (found.isEmpty()) return@WholeSheet PlaceState(PlaceState.Empty, "", tag = "branch-none", failed = "",
            empty = PlaceWords(t(R.string.home_no_results, visibleText(typed)), icon = G.Search))
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("branch-rows"), contentPadding = PaddingValues(bottom = Measure.margin)) {
            items(found, { it.key }) { base ->
                val place = if (base.name == first) StartPlace.Main else StartPlace.From(base.name)
                val chosen = now.place == place
                SignRow(if (base.remote) G.Globe else G.GitBranch, Modifier.tagged("branch-" + base.name).semantics { this.selected = chosen }, press = {
                    sheet.draft.place = place
                    go()
                }, end = if (chosen) ({ Glyph(G.Check, tint = Brand.word, size = 20.dp.grown()) }) else null) {
                    BranchName(if (base.name == "HEAD") t(R.string.branch_commit) else visibleText(base.name), base.short.takeUnless { chosen })
                }
            }
        }
    }
}

/** A branch, and its commit's number at the row's end where both fit whole in one line. Else the number stands under the name, which has the row's width. */
@Composable
internal fun BranchName(name: String, number: String?) = Layout({
    NameText(name, style = ChangesRow.name, maxLines = 3)
    if (number != null) Text(number, color = ink.quiet, style = Type.code, maxLines = 1, softWrap = false)
}, Modifier.fillMaxWidth()) { parts, constraints ->
    val loose = constraints.copy(minWidth = 0, minHeight = 0)
    val beside = parts.sumOf { it.maxIntrinsicWidth(Constraints.Infinity) } + 12.dp.roundToPx() <= constraints.maxWidth
    val first = parts[0].measure(loose)
    val second = parts.getOrNull(1)?.measure(loose)
    val height = if (second == null) first.height else if (beside) maxOf(first.height, second.height) else first.height + second.height
    layout(constraints.maxWidth, height) {
        first.placeRelative(0, if (beside) (height - first.height) / 2 else 0)
        second?.placeRelative(if (beside) constraints.maxWidth - second.width else 0, if (beside) (height - second.height) / 2 else first.height)
    }
}
