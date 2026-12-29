package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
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
import com.bgnresearch.moonship.kit.More
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.StepLine
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.fieldKeyboard
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.keepsFocus
import com.bgnresearch.moonship.kit.scrolls
import com.bgnresearch.moonship.kit.tagged
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch

/* What the page of new work shows: a conversation that has not begun. In the middle, nearer to the thumb than to the head, stands what it is for and where that is, and under it what
 * is there already to go on with instead. Over the keyboard are the places the work can go to, who does it, and the field with its button, which says what it does unless it only
 * starts. The words stand there as said once they are sent, and the page goes over into the session. */

@Composable
internal fun NewWorkScreen(fleet: Fleet, page: NewWork) {
    val draft = page.draft
    val view = page.shown()
    val now = view.now
    val host = now.there?.let { fleet.lookup(it.id) }
    val slow = reads(page, now, host)
    val keyboard = LocalSoftwareKeyboardController.current
    val focuses = LocalFocusManager.current
    val connect = connecting(fleet)
    val back = waysBack(fleet)
    val hands = remember(fleet, page) { StartHands(fleet, page, back) }
    // Only where that asks nothing of the person first: they pressed a project, and no sign-in.
    LaunchedEffect(page.reaches, host) {
        if (!page.reaches || host == null) return@LaunchedEffect
        page.reaches = false
        if (!host.online && !host.connecting && host.wayBack == WayBack.Connect) connect(host)
    }
    val rest: () -> Unit = {
        keyboard?.hide()
        focuses.clearFocus()
    }
    // A menu or a sheet has a window of its own, which takes the keys: they are the page's still, and are there again once it is gone.
    val front = LocalWindowInfo.current.isWindowFocused
    val typing = page.field != null && keyboardUp()
    LaunchedEffect(front, typing) { if (front) page.typing = typing }
    val writes = page.field == StartFront.Field.Words
    val named = if (writes && page.sent == null && host?.online == true) startSuggestions(draft, now, host)?.takeIf { it.shows } else null
    Column(Modifier.fillMaxSize().testTag("new-workspace-page")) {
        val sent = page.sent
        val source = sent?.order?.source ?: now.source
        // Once it is said the page is that conversation's already, by the name of what it is in.
        PageHead(if (sent == null || source == null) t(R.string.new_work) else visibleText(source.project.ifEmpty { host?.profile?.name.orEmpty() }),
            subtitle = if (sent == null) null else listOfNotNull(t(R.string.new_work_kind), host?.takeIf { fleet.saved.size > 1 && source?.project?.isEmpty() != true }?.let { visibleText(it.profile.name) }).joinToString(" · "),
            back = { fleet.back() }, tag = "new-work")
        val claim = now.claim(appWords(), planClock(host?.clockNow ?: 0), away = host?.online != true, sent = sent != null, slow,
            unread = host?.projects?.let { if (it.legacy) R.string.project_old else it.failure }?.let { t(it) }, names = startNamesGone(draft, view, host))?.takeUnless { view.tells(it, host) }
        val low = crowded()
        StartStage(low, Modifier.weight(1f), rest,
            lead = if (sent != null) null else ({
                if (!low) StartKinds(page, view.kind, menu = largeText, Modifier.padding(horizontal = Measure.margin).padding(bottom = 20.dp))
                StartLead(page, view, hands, low)
            }),
            under = when {
                sent != null -> ({ StartSaid(sent.order, Modifier.widthIn(max = Measure.page)) })
                low || named != null -> null
                else -> ({ StartUnder(page, view, hands, host, rest) })
            }) {
            // While a file is being named its list has the room of what else stands over the field.
            StartFoot(Modifier.widthIn(max = Measure.page).foot(),
                claim = when {
                    named != null -> ({ StartNames(draft, named) })
                    claim != null -> ({ StartNotice(page, host, claim, rest) })
                    else -> null
                },
                choices = if (sent != null || named != null) null else ({ StartChoices(page, view, hands, host) })) {
                Column {
                    FilledNote(page)
                    StartField(page, view, host) {
                        // What it opens or asks for stands over the page: the keys are away only once something starts.
                        if (view.step == null && view.ready) rest()
                        hands.press(view)
                    }
                }
            }
        }
    }
    StartQuestions(hands)
    page.refusal?.let { NotResumed(it) { page.refusal = null } }
    if (page.sent == null) Findings(page, view)
    // Where a clone the page waits for has come, the page goes over to its project; one that did not come gives back what was written for it.
    LaunchedEffect(page, host) { if (host != null) snapshotFlow { host.projects.listing to host.interactive }.collect { page.follow()?.let { fleet.back(it, host) } } }
    // What stood in the field was taken out, by whichever way: nothing is missed for it any more.
    LaunchedEffect(draft) { snapshotFlow { draft.words.isEmpty() }.drop(1).collect {
        if (it) {
            draft.emptied()
            page.filled = null
        }
    } }
}

/** What the sentence says already, or its button does, is not said once more over the field. */
private fun StartView.tells(claim: StartClaim, host: Computer?) = when (claim) {
    // Only that it is not connected, or is being reached: a sign-in, a new key or a computer in between is more than that.
    StartClaim.Net -> says.step == StartStep.Connecting || says.step == StartStep.Connect && host != null && host.first === host && host.wayBack == WayBack.Connect && host.first.phase != Phase.Waiting
    is StartClaim.Stays -> now.gone && !claim.update
    else -> false
}

/** The room of the page. The foot keeps the edge over the keyboard; the head of the work stands in what is left, nearer to the thumb, and in the same place whatever is chosen; and
 * under it, as far as there is room, what is there already. Where the words need more than there is the head scrolls. A tap beside all that puts the keyboard away. */
@Composable
private fun StartStage(low: Boolean, modifier: Modifier, rest: () -> Unit, lead: (@Composable () -> Unit)?, under: (@Composable () -> Unit)?, foot: @Composable () -> Unit) {
    val puts = Modifier.pointerInput(rest) { detectTapGestures { rest() } }
    Layout(listOf({ if (lead != null) Column(Modifier.widthIn(max = Measure.page).fillMaxWidth().scrolls()) { lead() } }, { if (under != null) Box(Modifier.widthIn(max = Measure.page).fillMaxWidth()) { under() } }, { Box(contentAlignment = Alignment.BottomCenter) { foot() } }),
        modifier.fillMaxWidth().clipToBounds().then(puts)) { (leads, unders, feet), space ->
        val width = space.maxWidth
        val height = space.maxHeight
        val gap = Measure.gap.roundToPx()
        val want = leads.sumOf { it.maxIntrinsicHeight(minOf(width, Measure.page.roundToPx())) }
        // It does not move as a sentence gets another line, nor with what there is to choose: only how high the page is says where it stands.
        val stands = if (want == 0 || low) 0 else minOf(OVER.toPx() + (height - ORDINARY.toPx()).coerceAtLeast(0f) * .15f, MOST.toPx()).toInt()
        // The head of the work keeps what it needs as long as the field and what is chosen for it have not much less than half: their sentences give way before it does.
        val foot = feet.first().measure(Constraints(width, width, 0, if (want == 0) height else maxOf(height - stands - want - gap, (height * .45f).toInt())))
        val room = (height - foot.height).coerceAtLeast(0)
        val over = leads.firstOrNull()?.measure(Constraints(0, width, 0, room))
        val high = over?.height ?: 0
        val spare = room - high
        val top = minOf(stands, (spare * .6f).toInt()).coerceAtLeast(0)
        val left = (spare - top - if (over == null) 0 else gap * 2).coerceAtLeast(0)
        val more = unders.firstOrNull()?.measure(Constraints(0, width, 0, left))
        layout(width, height) {
            over?.placeRelative((width - over.width) / 2, top)
            more?.placeRelative((width - more.width) / 2, if (over == null) 0 else top + high + gap * 2)
            foot.placeRelative(0, height - foot.height)
        }
    }
}

/** What is over the head of the work on a page as high as a phone's with its keyboard up; on a higher one it is a little more, up to the most. */
private val OVER = 24.dp
private val ORDINARY = 500.dp
private val MOST = 120.dp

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
    ReadsBranches(page, now, host)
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

/** The branches of the project the page is on. They are read again as it gets another repository, or has one less. */
@Composable
internal fun ReadsBranches(page: StartFront, now: StartNow, host: Computer?) {
    val source = now.source
    val link = host?.connectionId?.takeIf { host.interactive && now.known }
    LaunchedEffect(host, link, source?.id, now.home?.repositories?.map { it.id }) {
        if (host == null || link == null || source == null || now.gone || !source.hasGit) return@LaunchedEffect
        val read = ask { ProjectDirectory(host::request).bases(source.id) } ?: return@LaunchedEffect
        val before = page.branches?.takeIf { it.computer == host.id && it.root == source.root }
        page.branches = StartBranches(host.id, source, read, read.changed?.takeIf { source.folder == source.root } ?: before?.changed, before?.naming)
    }
}

/** The branches, none of them where the project has no commit yet; null where the computer gave no answer. */
private suspend fun ask(read: suspend () -> BaseList): BaseList? = try {
    read()
} catch (cancelled: CancellationException) {
    throw cancelled
} catch (error: Exception) {
    if (error.remoteWords() == NO_COMMIT) BaseList(emptyList()) else null
}

// Under the head of the work.

/** What is there already: what is open in the project and its last conversations, or of a folder without one those that were held there; where nothing is chosen yet, what the
 * computers have to begin in; and for a new project the way to one that is there. */
@Composable
private fun StartUnder(page: NewWork, view: StartView, hands: StartHands, host: Computer?, rest: () -> Unit) {
    val now = view.now
    if (host == null || !now.known) return
    val aim = view.aim
    val source = now.source
    if (aim is StartAim.New) return StartHave(view, hands)
    if (aim == null && source == null) return if (view.says.step == StartStep.Choose) StartFirst(page, view, hands) else Unit
    val book = host.conversations
    val listing = host.projects.listing
    val rows = book.rows.takeIf { book.able }
    val folder = (aim as? StartAim.Loose)?.let { view.folder }
    val talks = remember(rows, listing, source?.root, folder) {
        when {
            rows == null -> emptyList()
            source != null -> resting(rows, listing, source)
            // In the home folder are only those that were held in it itself: all others lie below it.
            folder != null -> rows.filter { it.terminal == null && !it.elsewhere && it.folder == folder }.take(20)
            else -> emptyList()
        }
    }
    val open = if (source == null) emptyList() else now.open
    val lacks = view.says.step == null && (now.there?.agents == false || !now.tasks)
    if (open.isEmpty() && talks.isEmpty()) return if (lacks) StartLacks(now, Modifier.padding(horizontal = Measure.margin)) { page.fleet.openUpdates(host) } else Unit
    StartRows(page, host, open, talks, rest)
}

/** "Have it already?", with the two ways to it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun StartHave(view: StartView, hands: StartHands) = FlowRow(Modifier.orAway().fillMaxWidth().padding(horizontal = Measure.margin).tagged("new-workspace-have"), Arrangement.spacedBy(Measure.gap), itemVerticalAlignment = Alignment.CenterVertically) {
    Text(t(R.string.start_have), color = ink.muted, style = Type.second)
    Act(t(R.string.home_open_folder), "new-workspace-have-open", close = true) { hands.folders(StartUse.Open) }
    // What was typed for a name is what is looked for there; the name stays where nothing is chosen.
    Act(t(R.string.start_clone_asked), "new-workspace-have-clone", close = true) { hands.list(StartIn.Clone, view.name.trim()) }
}

/** Nothing is chosen, for there is no project yet: folders in which the person's agents have worked, or where there is none the ways to a first one. */
@Composable
private fun StartFirst(page: NewWork, view: StartView, hands: StartHands) {
    val tells = startTells()
    val worked = view.worked()
    Column(Modifier.fillMaxWidth().scrolls()) {
        if (worked != null) {
            SectionTitle(tells.found(worked.first.name), tag = "new-workspace-found")
            NameText(t(R.string.start_found_about), Modifier.padding(horizontal = Measure.margin).padding(bottom = 4.dp), ink.muted, Type.second)
            for (one in worked.second) StartRowOf(one, null, tells) {
                one.thing?.let(page::pick)
                page.wake()
            }
            return@Column
        }
        SectionTitle(t(R.string.start_begin), tag = "new-workspace-begin")
        StartWayRow(G.Plus, t(R.string.start_new_project), t(R.string.start_begin_new), "new-workspace-begin-new") { page.kind(StartKind.New) }
        StartWayRow(G.FolderOpen, t(R.string.home_open_folder), tells.anyFolder(view.there?.name.orEmpty()), "new-workspace-begin-open") { hands.openFolder(view) }
        StartWayRow(G.Download, t(R.string.start_clone_asked), t(R.string.start_begin_clone), "new-workspace-begin-clone") { hands.list(StartIn.Clone) }
    }
}

/** What was begun there before, to be gone on with instead. What is open comes first: where the keyboard takes the room, the older conversations are the first to go under the card. */
@Composable
private fun StartRows(page: NewWork, host: Computer?, open: List<Plain>, talks: List<Conversation>, rest: () -> Unit) {
    if (host == null) return
    val fleet = page.fleet
    val rows = ListPage(fleet, beside = false, minutes(), remember { OpenRow() }, searching = false, at = { "" }, connect = {})
    val state = rememberLazyListState()
    // Who scrolls looks at the rows.
    LaunchedEffect(state) { state.interactionSource.interactions.collect { if (it is DragInteraction.Start) rest() } }
    LazyColumn(Modifier.wholeOrNot(64.dp)
        .fades(16.dp, vertical = true, { if (state.canScrollBackward) 0f else 1f }, { if (state.canScrollForward) 0f else 1f }).testTag("new-workspace-rows"), state,
        contentPadding = PaddingValues(bottom = Measure.gap)) {
        item("recent") { SectionTitle(t(R.string.start_recent), tag = "new-workspace-recent") }
        if (open.isNotEmpty()) {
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
        items(talks, { "talk/${it.agent}/${it.id}" }) { talk -> TalkLine(rows, host, talk, project = null, first = rest) { page.refusal = it } }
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

/** What the computer cannot do with the words: it has no agent, or one of before the first message. */
@Composable
private fun StartLacks(now: StartNow, modifier: Modifier, update: () -> Unit) = Column(modifier.fillMaxWidth().testTag("new-workspace-lacks"), Arrangement.spacedBy(4.dp)) {
    val name = visibleText(now.there?.name.orEmpty())
    val none = now.there?.agents == false
    NameText(if (none) t(R.string.new_work_no_agent, name) else t(R.string.new_work_older, name), color = ink.muted, style = Type.second)
    if (!none) Word(t(R.string.updates_way), UPDATE_TAG, run = update)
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

/** The files that the word at the caret may mean. The chosen one takes its place, as in a chat. */
@Composable
private fun StartNames(draft: StartDraft, named: Suggestions) =
    SuggestionList(named) { one ->
        val (words, caret) = inPlace(draft.words, named.sought, one.puts)
        draft.write(words, caret)
    }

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
        is StartClaim.Unread -> {
            val old = host?.projects?.legacy == true
            NetLine(Net.Failed, claim.why, tag = "new-workspace-read", action = t(if (old) R.string.updates_way else R.string.kit_try_again)) {
                if (old) page.fleet.openUpdates(host) else host?.scope?.launch { host.projects.refresh(explicit = true) }
            }
        }
        is StartClaim.Failed -> NetLine(Net.Failed, saidSentences(claim.why), tag = "new-workspace-problem", stirred = page.hints)
        is StartClaim.Stays -> NetLine(Net.NeedsYou, claim.why, tag = "new-workspace-note", action = if (claim.update) t(R.string.updates_way) else null, stirred = page.hints) { page.fleet.openUpdates(host) }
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

/** The field as a chat has it: "+", the words, and the button. Once they are sent it is free, and waits for the conversation. */
@Composable
private fun StartField(page: NewWork, view: StartView, host: Computer?, press: () -> Unit) {
    val draft = page.draft
    val now = view.now
    val sent = page.sent
    val asks = sent?.order?.asks ?: (!now.known || now.asks)
    val none = remember { TextFieldState() }
    val field = if (sent == null) draft.field else none
    val pieces = remember(draft, field) { if (sent == null) draft.pieces else FieldPieces(field) }
    val drawn = rememberDrawn(pieces)
    SideEffect { draft.takesKeys = now.takesKeys }
    KeyAgain(draft.keys, draft.field)
    val tails = draft.keys.tails.toMap()
    LaunchedEffect(draft, tails) { draft.pieces.names = draft.pieces.names.with(tails) }
    val program = now.program
    // "@" names what is in a folder: there has to be one, and nothing in the way of it.
    val files = now.files != null && view.step == null
    val hints = when {
        !asks -> listOf(t(R.string.start_name_hint), t(R.string.new_work_name_short))
        program == null -> listOf(t(R.string.new_work_message))
        else -> t(R.string.new_work_ask, program.label).let { ask -> listOfNotNull(if (files) "$ask " + t(R.string.start_files_hint) else null, ask, t(R.string.new_work_message)) }
    }
    val focus = remember { FocusRequester() }
    val keyboard = fieldKeyboard()
    KeyboardOnCall(page.calls, focus, there = sent == null, called = page::called)
    val talk = draft.talk
    val talker = rememberTalker(talk) { host?.spoken().orEmpty() }
    val said = if (talk.phase == Talk.Phase.Listens) listenHints(talk) else hints
    val pressed by rememberUpdatedState(press)
    val scope = rememberCoroutineScope()
    // What is being said is part of it: what the button does is done once the page has the last of the words.
    fun goes(remains: Boolean) {
        page.remains = remains
        if (!talk.busy) press() else talk.finish { scope.launch {
            repeat(2) { withFrameNanos {} }
            pressed()
        } }
    }
    val go = { goes(false) }
    val stay = { goes(true) }
    val pickers = chatPickers("new-work-" + draft.id, draft) { page.fleet.notice = it }
    var looked by remember(draft) { mutableStateOf<ChatFile?>(null) }
    looked?.let { file -> AttachedLook(draft.files, file) { looked = null } }
    Column {
        TalkLine(talker, Modifier.padding(start = 4.dp, end = 4.dp, bottom = 4.dp))
        ChatPill(field, Modifier, tap = { scope.launch { keyboard.to(focus) } },
            files = { if (sent == null && (draft.files.isNotEmpty() || draft.there.isNotEmpty() || draft.reading.isNotEmpty())) EnclosedRow("new-workspace-files") {
                // Those that lie on the computer already, of a clone that did not come.
                EnclosedThere(draft.there, draft::remove)
                EnclosedFiles(draft.files, draft.reading, draft::remove, draft::let) { looked = it }
            } },
            add = { if (talk.busy) TalkCancel(talk) else AddFiles(pickers, draft, now, enabled = sent == null && asks, talker) },
            talk = { if (sent == null && !talk.busy && talker.there) TalkButton(talker) },
            listens = if (talk.busy) ({ TalkStrip(talker) }) else null,
            act = { StartButton(page, view, go, stay) },
            // Large words leave room for what stands over them.
            share = if (largeText) .25f else .4f, pieces = pieces) {
            CopiesWords(pieces) { BasicTextField(field, Modifier.fillMaxWidth().takesFiles(pickers, sent == null && asks).keepsFocus(field, asks = false, focus) {
                page.fields(StartFront.Field.Words, it)
            }.onPreviewKeyEvent { key ->
                // As in a chat: Return does what the button does, and with Shift begins a line. Held down it counts once. Esc throws away what is being said.
                if (key.key == Key.Escape && talk.busy) return@onPreviewKeyEvent true.also { if (key.type == KeyEventType.KeyDown) talk.drop() }
                if (key.key != Key.Enter && key.key != Key.NumPadEnter || key.isShiftPressed) return@onPreviewKeyEvent false
                if (key.type == KeyEventType.KeyDown && key.nativeKeyEvent.repeatCount == 0) go()
                true
            }.semantics { contentDescription = hints.first() }.tagged(if (sent == null) "new-workspace-task" else ""), enabled = sent == null,
                inputTransformation = remember(pieces) { InputTransformation {
                    if (draft.pasted(this)) return@InputTransformation
                    goOnInList()
                    pieces.hold(this)
                } },
                outputTransformation = drawn.output, onTextLayout = { drawn.laid = it }, scrollState = drawn.scroll,
                textStyle = Type.body.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue), lineLimits = TextFieldLineLimits.MultiLine(1),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                decorator = { words ->
                    Box(Modifier.padding(vertical = AROUND)) {
                        if (field.text.isEmpty()) PillHint(said)
                        PieceSigns(drawn, opens = { piece -> if (piece.sort == PieceSort.Key) ({ draft.keys.asks = piece.leads }) else null }, words)
                    }
                }) }
        }
    }
}

/** The one button: the arrow of a chat where it only starts, else what it does by its name. While something is missing it is the step that leads there, in grey, and never cannot be
 * pressed. */
@Composable
private fun StartButton(page: NewWork, view: StartView, press: () -> Unit, stay: () -> Unit) {
    val sent = page.sent != null
    val step = view.step
    val waits = !sent && (page.opening || view.waits || page.draft.talk.sends)
    if (sent || step == null && view.verb == StartVerb.Start)
        return Box {
            var open by remember { mutableStateOf(false) }
            val able = !sent && !waits
            RoundButton(t(R.string.new_work_start), "start-workspace", able, waits, lit = !sent && view.ready,
                more = if (view.ready) More(t(R.string.start_stay)) { open = true } else null, press = press)
            MenuPopup(open && able, { open = false }) { group { item(t(R.string.start_stay), G.ArrowUp, "start-stay", onClick = stay) } }
        }
    val words = t(step?.words ?: view.verb.words)
    val source = remember { MutableInteractionSource() }
    val ground = if (step == null) Brand.blue else ink.text.copy(alpha = .14f)
    val tint = if (step == null) Brand.onBlue else ink.text
    val reads = t(R.string.foot_file_waits)
    Box(Modifier.heightIn(min = Measure.target).clickable(source, null, !waits, role = Role.Button, onClick = press).semantics { if (waits) stateDescription = reads }.tagged("start-workspace").padding(end = 5.dp),
        contentAlignment = Alignment.Center) {
        Row(Modifier.heightIn(min = 38.dp).clip(RoundedCornerShape(19.dp)).background(ground).indication(source, LocalIndication.current).padding(horizontal = Measure.margin, vertical = 6.dp),
            Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            Text(words, Modifier.weight(1f, false), color = tint, style = Type.row.copy(fontWeight = FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (waits) TurningRing(size = 16.dp, tint = tint, track = tint.copy(alpha = .3f))
            else if (step == null && view.verb.starts) Glyph(G.ArrowUp, tint = tint, size = 18.dp.grown())
        }
    }
}

/** "+": what goes with the words. Where these only name the work nothing can. */
@Composable
private fun AddFiles(pickers: ChatPickers, draft: StartDraft, now: StartNow, enabled: Boolean, talker: Talker) {
    val camera = hasCamera()
    val low = crowded()
    val context = LocalContext.current
    var open by remember { mutableStateOf(false) }
    Box {
        HeadControl(G.Plus, t(R.string.foot_add), tag = "new-workspace-attach", enabled = enabled) { open = true }
        MenuPopup(open, { open = false }) {
            // On a phone on its side the words leave the microphone no room in the field.
            if (talker.there && draft.words.isNotEmpty() && low) group { item(t(R.string.talk_start), G.Mic, "chat-talk", onClick = talker::press) }
            chosenBy(pickers, files = true, pictures = true, camera)
            draft.link(now)?.let { link -> group { item(t(R.string.new_link_copy), G.Link, "new-link-copy") { context.copy(link.address()) } } }
        }
    }
}
