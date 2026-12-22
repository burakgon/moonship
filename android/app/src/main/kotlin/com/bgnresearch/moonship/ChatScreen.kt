package com.bgnresearch.moonship

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Locale

/** The reading column: lines of about seventy characters, centred on a wide screen; it grows with the text. */
internal val chatColumn: androidx.compose.ui.unit.Dp
    @Composable get() = 600.dp * LocalDensity.current.fontScale.coerceIn(1f, 1.6f)

/** A tab whose Terminal holds a chat, drawn as the chat (CONTRACT §5). */
@Composable
internal fun ChatScreen(state: WorkspaceState, session: Session, room: ChatRoom, modifier: Modifier = Modifier) {
    val host = room.host
    DisposableEffect(room) {
        room.drawn++
        onDispose { room.drawn-- }
    }
    LaunchedEffect(room, host.bridge, host.connectionId, host.interactive) { room.attach() }
    val working = room.state?.working == true
    val compacting = room.state?.phase == "compacting"
    val shows = prefs.chatSteps
    val rows = remember(room.items, room.opened.toMap(), working, shows) { chatRows(room.items, room.opened, working, shows).asReversed() }
    val list = rememberLazyListState()
    val density = LocalDensity.current
    val slack = with(density) { 48.dp.roundToPx() }
    val atEnd by remember { derivedStateOf { list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset <= slack } }
    // The end is followed until someone scrolls up, and again once they are back at it.
    var follow by remember(room) { mutableStateOf(true) }
    LaunchedEffect(atEnd, list.isScrollInProgress) { if (list.isScrollInProgress || atEnd) follow = atEnd }
    LaunchedEffect(room.revision, room.outbox.size) { if (follow && (rows.isNotEmpty() || room.outbox.isNotEmpty())) list.scrollToItem(0) }
    // Older items come before the top is reached; what is in view stays where it is.
    val nearTop by remember(rows.size) { derivedStateOf { (list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= rows.size - 8 } }
    LaunchedEffect(nearTop, room.ready, rows.size) { if (nearTop && room.ready) room.older() }
    // A step opened from the strip comes into view.
    LaunchedEffect(room.goTo, rows) {
        val key = room.goTo ?: return@LaunchedEffect
        val at = rows.indexOfFirst { it.key == key }
        if (at >= 0) {
            follow = false
            list.animateScrollToItem(at + room.outbox.size + if (compacting) 1 else 0)
            room.goTo = null
        }
    }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var invitation by remember(room) { mutableStateOf<WebInvitation?>(null) }
    val link = { target: String ->
        val file = ChatLink.of(target)
        if (target.startsWith("http://") || target.startsWith("https://")) invitation = WebInvitation(host, target)
        else if (file != null) {
            // A file opens beside the chat, at its line.
            val path = file.inside(session.workspaceFolder, room.hello?.folder?.ifEmpty { null } ?: session.facts.folder)
            when {
                path == null -> host.notice = R.string.chat_file_elsewhere
                session.canFindFiles -> session.openFileTab(path, line = file.line)
                else -> state.fleet.open(ReviewPage(session, focus = path))
            }
        }
    }
    androidx.compose.foundation.layout.BoxWithConstraints(modifier.fillMaxSize().background(chatGround()).testTag("chat"), contentAlignment = Alignment.TopCenter) {
        val tall = maxHeight
        Column(Modifier.widthIn(max = chatColumn).fillMaxSize()) {
            Box(Modifier.weight(1f).fillMaxWidth()) {
                LazyColumn(
                    Modifier.fillMaxSize().testTag("chat-list"), state = list, reverseLayout = true,
                    contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = 12.dp, bottom = 12.dp),
                ) {
                    if (compacting) item("compacting") { CompactingRow() }
                    // What was said and is not yet taken waits at the end, in the app.
                    items(room.outbox.asReversed(), key = { "o" + it.key }) { outgoing -> Waiting(room, outgoing) }
                    items(rows, key = { it.key }, contentType = { it::class }) { row ->
                        ChatRowView(room, session, state, row, link)
                    }
                    if (room.loadingOlder) item("older") {
                        Box(Modifier.fillMaxWidth().padding(14.dp), contentAlignment = Alignment.Center) { WorkSign(size = 18.dp) }
                    }
                }
                if (!room.ready && rows.isEmpty()) Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    if (room.refused != null) Text(said(room.refused!!), Modifier.padding(24.dp), color = ink.muted, fontSize = 15.sp)
                    else WorkSign(size = 22.dp)
                }
                // Not over the one line a phone held sideways keeps while one writes.
                if (!atEnd && rows.isNotEmpty() && !crowdedWhileWriting()) {
                    val label = t(R.string.chat_to_end)
                    Box(Modifier.align(Alignment.BottomCenter).padding(bottom = 10.dp).size(38.dp).clip(CircleShape)
                        .background(ink.card).clickable(role = Role.Button) {
                            follow = true
                            scope.launch { list.animateScrollToItem(0) }
                        }.semantics { contentDescription = label }.testTag("chat-end"), contentAlignment = Alignment.Center) {
                        Glyph(G.ChevronDown, tint = ink.text, size = 18.dp)
                    }
                }
            }
            ChatFoot(state, session, room, tall)
        }
    }
    invitation?.let { WebReview(it) { invitation = null } }
    room.looking?.let { ChatLook(room, it) { room.looking = null } }
    RewindQuestion(room)
    ChatPanel(room)
    if (room.continuing) ContinuePicker(room, null) { room.continuing = false }
}

/** A chat lies on the ground of a Terminal in the same theme (light: white), from the header to the foot. */
@Composable
internal fun chatGround(): Color = Color(ink.terminal.background or 0xFF000000.toInt())

/** What stands under the conversation: the plan of the running turn and the composer. */
@Composable
private fun ChatFoot(state: WorkspaceState, session: Session, room: ChatRoom, tall: androidx.compose.ui.unit.Dp) {
    // What the agent asks, by its kind: a question takes the composer's place, an approval stands over it.
    val ask: ChatAsk.Allow? = when (val asked = room.asked) {
        is ChatAsk.Question -> return QuestionFoot(room, asked.item, tall)
        is ChatAsk.Allow -> asked
        null -> null
    }
    // On a short screen (a phone on its side) what stands over the composer scrolls in its own room,
    // and the conversation keeps the rest.
    val most = tall * .6f
    val crowded = crowdedWhileWriting()
    // Each card is met at its beginning, wherever the one before it was scrolled to.
    val scroll = remember(ask?.item?.id) { ScrollState(0) }
    Box(Modifier.heightIn(max = most)) {
        Column(Modifier.verticalScroll(scroll)) {
            if (!crowded) {
                WorkStrip(room)
                GoingOn(room)
                Blocked(room)
            }
            if (ask != null) key(ask.item.id) { AllowCard(room, ask, most) }
        }
        // Over the foot of the room, taking no room of its own: what of the asked command is out of sight.
        if (ask != null && room.codeBoxCut) HiddenLines(room, ask.item, Modifier.align(Alignment.BottomCenter))
    }
    if (room.writes) ChatComposer(state, session, room) else if (room.state?.working == true) StopAlone(room)
}

/** The conversation waits for the question, and it stands in the composer's place: it has most of the room, and nearly all
 * while one's own words are written. Its title and its buttons stay in sight, its choices scroll between them; where that
 * leaves them no room (a phone on its side) it scrolls whole. */
@Composable
private fun QuestionFoot(room: ChatRoom, card: ChatItem, tall: androidx.compose.ui.unit.Dp) {
    val writing = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    val most = tall * if (writing) .95f else .75f
    val whole = most < 280.dp
    Column(Modifier.heightIn(max = most).then(if (whole) Modifier.verticalScroll(rememberScrollState()) else Modifier)) {
        WorkStrip(room)
        Blocked(room)
        QuestionCard(room, card, whole)
    }
}

/** The foot of a conversation that takes no words here: what can be done is to stop it. */
@Composable
private fun StopAlone(room: ChatRoom) {
    val label = t(R.string.chat_stop)
    Box(Modifier.fillMaxWidth().padding(end = 18.dp, bottom = 16.dp), contentAlignment = Alignment.CenterEnd) {
        Box(Modifier.size(38.dp).clip(CircleShape).background(ink.text).clickable(role = Role.Button) { room.stop() }
            .semantics { contentDescription = label }.testTag("chat-stop"), contentAlignment = Alignment.Center) {
            Box(Modifier.size(13.dp).clip(RoundedCornerShape(3.5.dp)).background(ink.base))
        }
    }
}

@Composable
private fun ChatRowView(
    room: ChatRoom, session: Session, state: WorkspaceState, row: ChatRow,
    link: (String) -> Unit,
) {
    when (row) {
        is ChatRow.Said -> Said(room, row.item) { state.fleet.repeatAsTask(room, row.item.text) }
        is ChatRow.Words -> Words(row.item, link)
        is ChatRow.Fold -> Fold(room, row)
        is ChatRow.Step -> StepRow(room, session, state, row.item, row.depth)
        is ChatRow.Thought -> ThoughtRow(room, row.item, row.depth)
        is ChatRow.Run -> RunRow(room, row)
        is ChatRow.Foot -> {
            val files = row.turn.json.optInt("files") > 0
            Row(Modifier.padding(top = if (files) 12.dp else 0.dp), verticalAlignment = Alignment.CenterVertically) {
                if (files) {
                    val words = pluralStringResource(R.plurals.chat_files, row.turn.json.optInt("files"), row.turn.json.optInt("files"))
                    // What this turn alone changed, where its checkpoints kept both ends (0.29); else Changes as before.
                    FilesButton(row.turn) { state.fleet.open(ReviewPage(session, turn = room.turnOf(row.turn, words))) }
                }
                // As far in as the words it copies.
                row.words?.let { ChatCopyButton(it.copied, Modifier.offset(x = if (files) 3.dp else (-11).dp).testTag("copy-${it.id}"), named = true) }
                // Fork from Here and Continue with Another Agent (0.29), beside Copy.
                row.words?.let { AnswerTakeback(state, room, it) }
            }
        }
        is ChatRow.Answered -> AnsweredRow(room, row.item)
        is ChatRow.Note -> NoteRow(room, row.item)
        is ChatRow.Lost -> LostRow(room, row.turn)
        is ChatRow.Other -> Text(said(row.item.title), Modifier.padding(top = 8.dp), color = ink.muted, fontSize = 14.5.sp)
    }
}

/** What you said: a bubble at the right, with what became of it. */
@Composable
private fun Said(room: ChatRoom, item: ChatItem, repeat: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = 20.dp), horizontalAlignment = Alignment.End) {
        // What went along stands over the words.
        val pictures = remember(item) { ChatPicture.of(item) }
        val others = remember(item) { ChatPicture.others(item) }
        if (pictures.isNotEmpty()) ChatStrip(room, pictures, Modifier.padding(bottom = 8.dp), share = .84f, atEnd = true)
        for (name in others) ChatFileChip(name, Modifier.padding(bottom = 4.dp).widthIn(max = 300.dp))
        var menu by remember(item.id) { mutableStateOf(false) }
        if (item.text.isNotEmpty()) BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
            val sending = item.state == "sending"
            // A press offers Copy and Edit from Here (0.29); a long press selects words, as before.
            SelectionContainer {
                Text(item.text, Modifier.widthIn(max = maxWidth * .84f).clip(RoundedCornerShape(20.dp))
                    .clickable(role = Role.Button) { menu = true }
                    .background(if (ink.dark) ink.text.copy(alpha = .09f) else Color(0xFFEBEBEC)).padding(horizontal = 15.dp, vertical = 10.dp).testTag("said-${item.id}"),
                    // Set as the answers are: Material spaces letters wider by itself.
                    color = ink.text.copy(alpha = if (sending) .6f else 1f), fontSize = ChatSizes.text, lineHeight = 22.sp, letterSpacing = 0.sp)
            }
            Box(Modifier.align(Alignment.BottomEnd)) { SaidMenu(room, item, menu, { menu = false }, repeat) }
        }
        // Said elsewhere than in this chat: in the Terminal while it went on as one, or by a program in a Terminal.
        val by = (item.json.opt("by") as? String).orEmpty()
        // Who sent it is said once: where the computer put its note over it (0.29), the bubble says it no more.
        val told = remember(room.items, item.id) { noted(room.items, item) }
        // In a conversation that goes on in its Terminal nearly all is said there: only who else did is told.
        if (by.isNotEmpty() && by != room.by && !(room.follows && by == "Terminal") && !told) Text(if (by == "Terminal") t(R.string.chat_in_terminal) else by,
            Modifier.padding(top = 5.dp, end = 4.dp), color = ink.quiet, fontSize = 13.sp)
        when (item.state) {
            "unsure" -> Row(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(t(R.string.chat_unsure), color = ink.warning, fontSize = 14.sp)
                Text(t(R.string.chat_send_again), Modifier.clickable(role = Role.Button) { room.sendAgain(item) }.testTag("send-again"),
                    color = ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            }
            // Why it was not sent, in the chat's quiet words, over "Not sent." and Send Again (0.29, the window's rule).
            "failed" -> Column(Modifier.padding(top = 6.dp).fillMaxWidth(.84f), horizontalAlignment = Alignment.End) {
                refusal(item.json.optString("why"))?.let { why ->
                    Text(saidSentences(why), Modifier.padding(bottom = 4.dp).testTag("not-sent-why-${item.id}"), color = ink.muted, fontSize = 14.sp,
                        lineHeight = 19.sp, textAlign = TextAlign.End)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(t(R.string.chat_not_sent), color = ink.danger, fontSize = 14.sp)
                    Text(t(R.string.chat_send_again), Modifier.clickable(role = Role.Button) { room.sendAgain(item) }.testTag("send-again"),
                        color = ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                }
            }
            // Refused while the agent is not in front in its Terminal (0.29): it waits with the computer's words, tried again
            // once a second, and goes once the agent is in front; the Terminal is where to bring it there.
            "sending" -> item.json.optString("why").takeIf { it.isNotBlank() }?.let { why ->
                Column(Modifier.padding(top = 6.dp).fillMaxWidth(.84f), horizontalAlignment = Alignment.End) {
                    Text(said(why), color = ink.warning, fontSize = 14.sp, lineHeight = 19.sp, textAlign = TextAlign.End,
                        modifier = Modifier.testTag("waits-${item.id}"))
                    if (room.follows) Text(t(R.string.chat_show_terminal), Modifier.padding(top = 4.dp).clickable(role = Role.Button) { room.showTerminal() }
                        .testTag("waits-terminal-${item.id}"), color = ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                }
            }
        }
    }
}

@Composable
private fun Words(item: ChatItem, link: (String) -> Unit) {
    val blocks = remember(item.text, item.open) { readCached(item.text, item.open) }
    SelectionContainer {
        ChatMarkdownView(blocks, link, Modifier.fillMaxWidth().padding(top = 8.dp).testTag("words-${item.id}"))
    }
    if (item.json.opt("cut") == true) Text(t(R.string.chat_cut_whole), Modifier.padding(top = 4.dp), color = ink.muted, fontSize = 13.5.sp)
}

private val read = object : android.util.LruCache<Pair<String, Boolean>, List<MdBlock>>(400) {}

/** What a text item reads as, kept for the items that scroll back into view. */
private fun readCached(text: String, open: Boolean): List<MdBlock> =
    read.get(text to open) ?: ChatMarkdown.read(text, open).also { read.put(text to open, it) }

/** "Worked for 1 m 12 s ›": a finished turn, folded or open. One its plan stopped did not fail: "Plan ran out after 5 m 12 s",
 * in the warning's ink, as the window folds it; one a message sent into it cut: "Cut short after 18 s". */
@Composable
private fun Fold(room: ChatRoom, row: ChatRow.Fold) {
    val ms = row.turn.json.optLong("ms", -1)
    val plan = byPlan(row.turn)
    // One a message sent into it cut short (0.29), as the window's fold says it.
    val cut = row.turn.json.optString("end") == "stopped" && row.turn.json.optString("by") == "message"
    val worked = when {
        plan -> if (ms < 1_000) t(R.string.plan_ran_out) else t(R.string.plan_ran_out_after, duration(ms))
        cut -> if (ms < 1_000) t(R.string.chat_cut_short) else t(R.string.chat_cut_short_after, duration(ms))
        ms < 1_000 || row.turn.json.optString("end") == "unknown" -> t(R.string.chat_worked_plain)
        else -> t(R.string.chat_worked, duration(ms))
    }
    // What it folds: how many steps.
    val label = if (row.steps > 0) worked + " · " + pluralStringResource(R.plurals.chat_steps, row.steps, row.steps) else worked
    val opened = if (row.open) t(R.string.chat_opened) else t(R.string.chat_folded)
    Column {
        Row(Modifier.padding(top = 14.dp).height(32.dp).clip(RoundedCornerShape(8.dp))
            .clickable(role = Role.Button) { room.opened[row.turn.id] = !row.open }
            .semantics { stateDescription = opened }.testTag("fold-${row.turn.id}"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            // A plan's stop says so with the clock, in the waiting ink: never a failure's mark.
            if (plan) Glyph(G.Clock3, tint = ink.warning, size = 14.dp)
            Text(label, color = if (plan) ink.warning else ink.muted, fontSize = 14.sp)
            Glyph(G.ChevronRight, Modifier.rotate(if (row.open) 90f else 0f), tint = if (plan) ink.warning else ink.quiet, size = 14.dp)
        }
        if (row.pictures.isNotEmpty()) ChatStrip(room, row.pictures, Modifier.padding(top = 4.dp, bottom = 4.dp)) { room.opened[row.turn.id] = true }
    }
}

/** A step's title in the phone's language: by its verb and state where the table knows them, else as it came. */
@Composable
private fun stepTitle(item: ChatItem): String = saidStep(item.title, item.json.optString("verb"), item.state.orEmpty())

/** "1 m 12 s", "48 s", "2 h 5 m". */
@Composable
internal fun duration(ms: Long): String {
    val seconds = (ms / 1000).coerceAtLeast(0)
    return when {
        seconds < 60 -> t(R.string.chat_seconds, seconds.toInt())
        seconds < 3600 -> t(R.string.chat_minutes, (seconds / 60).toInt(), (seconds % 60).toInt())
        else -> t(R.string.chat_hours, (seconds / 3600).toInt(), (seconds % 3600 / 60).toInt())
    }
}

private fun stepIcon(verb: String) = when (verb) {
    "read" -> G.FileText
    "search" -> G.Search
    "edit" -> G.Pencil
    "fetch" -> G.Globe
    "agent" -> G.Bot
    "ask" -> G.CircleQuestionMark
    "run" -> null
    else -> G.WandSparkles
}

@Composable
private fun StepIcon(item: ChatItem) {
    Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) {
        val tone = when (item.state) { "failed" -> ink.danger; else -> ink.quiet }
        when {
            item.state == "doing" -> WorkSign(size = 16.dp)
            stepIcon(item.json.optString("verb")) == null -> Sign(S.Prompt, tint = tone, size = 16.dp)
            else -> Glyph(stepIcon(item.json.optString("verb"))!!, tint = tone, size = 16.dp)
        }
    }
}

/** What a step says at its right: lines changed, tests passed, its time, or its exit. */
@Composable
private fun stepEnd(room: ChatRoom, item: ChatItem): Pair<String, Color>? {
    val json = item.json
    if (item.state == "doing") return room.running(item.id)?.takeIf { it >= 1_000 }?.let { duration(it) to ink.quiet }
    val exit = json.optInt("exit", 0)
    if (json.has("exit") && exit != 0) return t(R.string.chat_exit, exit) to ink.danger
    if (item.state == "failed") return t(R.string.chat_failed) to ink.danger
    if (item.state == "stopped") return t(R.string.chat_stopped) to ink.quiet
    if (item.state == "refused") return t(R.string.chat_refused) to ink.quiet
    Regex("(\\d+) passed").find(item.out)?.let { val n = it.groupValues[1].toInt(); return pluralStringResource(R.plurals.chat_passed, n, n) to ink.quiet }
    if (json.optString("verb") == "search" && item.out.isNotBlank()) {
        val count = item.out.lines().count { it.isNotBlank() }
        return pluralStringResource(R.plurals.chat_results, count, count) to ink.quiet
    }
    if (json.optLong("ms") >= 1_000 && json.optString("verb") in setOf("run", "agent")) return duration(json.optLong("ms")) to ink.quiet
    return null
}

@Composable
private fun StepRow(room: ChatRoom, session: Session, state: WorkspaceState, item: ChatItem, depth: Int) {
    val json = item.json
    val opens = json.has("diff") || item.out.isNotEmpty() || json.optString("verb") == "agent" || (json.optString("verb") == "run" && item.copied.isNotEmpty()) || (json.opt("cut") as? Number)?.toInt()?.let { it > 0 } == true
    val open = room.opened[item.id] == true
    val openLabel = t(R.string.chat_opened)
    val foldedLabel = t(R.string.chat_folded)
    Column(Modifier.fillMaxWidth().padding(start = (depth * 16).dp)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 34.dp).clip(RoundedCornerShape(8.dp))
            .then(if (opens) Modifier.clickable(role = Role.Button) {
                if (!open && (json.opt("cut") as? Number)?.toInt()?.let { it > 0 } == true) room.whole(item.id)
                room.opened[item.id] = !open
            }.semantics { stateDescription = if (open) openLabel else foldedLabel } else Modifier.semantics(mergeDescendants = true) {})
            .testTag("step-${item.id}"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            StepIcon(item)
            // A step at work is never cut in its middle (0.31): what it runs stands on its own line under it, on two lines.
            val doing = item.state == "doing"
            Text(stepTitle(item), if (doing) Modifier.weight(1f) else Modifier, color = ink.text, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1)
            if (!doing) Text(json.optString("short").ifEmpty { json.optString("what") }, Modifier.weight(1f), color = ink.muted, fontFamily = FontFamily.Monospace, fontSize = 13.sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
            val add = json.optInt("add", 0)
            val del = json.optInt("del", 0)
            if (add > 0 || del > 0) Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                if (add > 0) Text("+$add", color = ink.good, fontSize = 13.sp)
                if (del > 0) Text("−$del", color = ink.danger, fontSize = 13.sp)
            } else stepEnd(room, item)?.let { (text, color) -> Text(text, color = color, fontSize = 13.sp, maxLines = 1) }
            if (item.state == "doing" && json.optBoolean("stop")) StepStop(room, item)
        }
        if (item.state == "doing") (json.optString("what").ifEmpty { json.optString("short") }).takeIf { it.isNotEmpty() }?.let { what ->
            Text(what, Modifier.padding(start = 28.dp, bottom = 4.dp).testTag("step-what-${item.id}"), color = ink.muted, fontFamily = FontFamily.Monospace,
                fontSize = 13.sp, lineHeight = 18.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        // A command that runs shows its last lines as they come.
        if (!open && item.state == "doing" && json.optString("verb") == "run" && item.out.isNotBlank()) LiveLines(item)
        // What it looked at, or was given: seen without opening it.
        val pictures = remember(item) { ChatPicture.of(item) }
        if (pictures.isNotEmpty()) ChatStrip(room, pictures, Modifier.padding(start = 28.dp, bottom = 8.dp))
        if (open) StepBody(room, session, state, item)
        if (open && json.opt("cut") == true) Text(t(R.string.chat_cut_whole), Modifier.padding(start = 28.dp, bottom = 6.dp),
            color = ink.muted, fontSize = 13.5.sp)
        // An agent that told only part of it says so, in its words.
        if (open) json.optString("partial").takeIf { it.isNotEmpty() }?.let {
            Text(said(it), Modifier.padding(start = 28.dp, bottom = 6.dp), color = ink.warning, fontSize = 13.5.sp, lineHeight = 19.sp)
        }
    }
}

@Composable
private fun StepBody(room: ChatRoom, session: Session, state: WorkspaceState, item: ChatItem) {
    val json = item.json
    val diff = json.optString("diff")
    when {
        diff.isNotEmpty() -> {
            val lines = remember(diff) { diff.lines().filterNot { it.startsWith("---") || it.startsWith("+++") || it.startsWith("diff ") || it.startsWith("index ") } }
            Column(Modifier.padding(start = 28.dp, top = 2.dp, bottom = 6.dp).fillMaxWidth().clip(RoundedCornerShape(12.dp))
                .background(ink.text.copy(alpha = .05f)).padding(vertical = 8.dp)) {
                for (line in lines.take(12)) {
                    val (ground, color) = when {
                        line.startsWith("+") -> ink.good.copy(alpha = .14f) to ink.text
                        line.startsWith("-") -> ink.danger.copy(alpha = .14f) to ink.text
                        line.startsWith("@@") -> Color.Transparent to ink.quiet
                        else -> Color.Transparent to ink.muted
                    }
                    Text(line.ifEmpty { " " }, Modifier.fillMaxWidth().background(ground).padding(horizontal = 12.dp),
                        color = color, fontFamily = FontFamily.Monospace, fontSize = 12.5.sp, lineHeight = 19.sp, maxLines = 1, softWrap = false)
                }
                if (lines.size > 12) {
                    val rest = lines.size - 12
                    Text(pluralStringResource(R.plurals.chat_more_lines, rest, rest),
                        Modifier.padding(horizontal = 12.dp, vertical = 6.dp).clickable(role = Role.Button) {
                            state.fleet.open(ReviewPage(session, focus = json.optString("what")))
                        }.testTag("more-lines-${item.id}"), color = ink.tint, fontSize = 13.5.sp)
                }
            }
        }
        json.optString("verb") == "agent" -> Unit
        json.optString("verb") in setOf("read", "search") && item.out.isNotBlank() -> Column(Modifier.padding(start = 28.dp, bottom = 4.dp)) {
            for (line in item.out.lines().filter { it.isNotBlank() }.take(40)) {
                Text(line, Modifier.heightIn(min = 26.dp).padding(vertical = 3.dp), color = ink.muted, fontFamily = FontFamily.Monospace,
                    fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        else -> {
            // What ran, whole, as its line has no room for it; then what it printed.
            val ran = if (json.optString("verb") == "run") item.copied else ""
            val cut = json.opt("cut").let { it as? Number }?.toInt() ?: 0
            if (ran.isNotEmpty() || item.out.isNotEmpty()) Column(Modifier.padding(start = 28.dp, top = 2.dp, bottom = 6.dp).fillMaxWidth()
                .clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .05f))) {
                if (ran.isNotEmpty()) Row {
                    SelectionContainer(Modifier.weight(1f).padding(start = 12.dp, top = 11.dp, bottom = 10.dp)) {
                        Text(ran, Modifier.testTag("ran-${item.id}"), color = ink.text, fontFamily = FontFamily.Monospace, fontSize = 12.5.sp,
                            lineHeight = 19.sp, maxLines = 12, overflow = TextOverflow.Ellipsis)
                    }
                    ChatCopyButton(ran, Modifier.testTag("copy-${item.id}"), t(R.string.chat_copy_command))
                }
                if (ran.isNotEmpty() && item.out.isNotEmpty()) Box(Modifier.padding(horizontal = 12.dp).fillMaxWidth().height(1.dp).background(ink.text.copy(alpha = .08f)))
                if (item.out.isNotEmpty()) SelectionContainer {
                    Column(Modifier.fillMaxWidth().heightIn(max = 240.dp).verticalScroll(rememberScrollState(Int.MAX_VALUE)).padding(12.dp)) {
                        if (cut > 0) Text(t(R.string.chat_earlier, android.text.format.Formatter.formatShortFileSize(LocalContext.current, cut.toLong())),
                            color = ink.quiet, fontSize = 12.sp)
                        Text(item.out.trimEnd('\n'), Modifier.horizontalScroll(rememberScrollState()), color = if (ran.isEmpty()) ink.text else ink.muted,
                            fontFamily = FontFamily.Monospace, fontSize = 12.5.sp, lineHeight = 19.sp, softWrap = false)
                    }
                }
            }
        }
    }
}

/** The desktop's brain (app/icons.rs, `Icon::Thought`): two lobes and the line between, on a 16 grid. */
private val brain: List<androidx.compose.ui.graphics.Path> by lazy {
    val lobe = "M7.8 3.9C7.2 3.3 6.6 3.2 6.2 3.2C4.5 3.2 3.4 4.4 3.4 5.8C2.5 6.3 2 7.1 2 8.1C2 9.3 2.8 10.3 4 10.6" +
        "C4.2 11.9 5.2 12.8 6.5 12.8C7.1 12.8 7.6 12.6 8 12.3"
    val other = "M8.2 3.9C8.8 3.3 9.4 3.2 9.8 3.2C11.5 3.2 12.6 4.4 12.6 5.8C13.5 6.3 14 7.1 14 8.1C14 9.3 13.2 10.3 12 10.6" +
        "C11.8 11.9 10.8 12.8 9.5 12.8C8.9 12.8 8.4 12.6 8 12.3"
    listOf(lobe, other, "M8 3.9L8 12.3").map { androidx.compose.ui.graphics.vector.PathParser().parsePathString(it).toPath() }
}

@Composable
private fun ThoughtSign(tint: Color, size: androidx.compose.ui.unit.Dp) {
    androidx.compose.foundation.Canvas(Modifier.size(size)) {
        val scale = this.size.minDimension / 16f
        scale(scale, androidx.compose.ui.geometry.Offset.Zero) {
            for (path in brain) drawPath(path, tint, style = androidx.compose.ui.graphics.drawscope.Stroke(
                width = 1.25f, cap = androidx.compose.ui.graphics.StrokeCap.Round, join = androidx.compose.ui.graphics.StrokeJoin.Round))
        }
    }
}

@Composable
private fun ThoughtRow(room: ChatRoom, item: ChatItem, depth: Int) {
    val open = room.opened[item.id] == true
    val ms = item.json.optLong("ms", -1)
    Column(Modifier.fillMaxWidth().padding(start = (depth * 16).dp)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 34.dp).clip(RoundedCornerShape(8.dp))
            .clickable(role = Role.Button) { room.opened[item.id] = !open }.testTag("thought-${item.id}"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) {
                if (item.open) WorkSign(size = 16.dp) else ThoughtSign(ink.quiet, 16.dp)
            }
            Text(t(R.string.chat_thought), color = ink.text, fontSize = 14.5.sp, fontWeight = FontWeight.Medium)
            if (ms >= 1_000) Text(t(R.string.chat_for, duration(ms)), color = ink.quiet, fontSize = 14.sp)
        }
        if (open || item.open) Text(item.text, Modifier.padding(start = 28.dp, bottom = 6.dp), color = ink.muted, fontSize = 14.5.sp, lineHeight = 21.sp)
    }
}

/** "Read 3 files, ran 2 commands ›": the steps of a running turn beyond its last three. */
@Composable
private fun RunRow(room: ChatRoom, row: ChatRow.Run) {
    val counts = row.items.groupingBy { if (it.kind == "thought") "thought" else it.json.optString("verb") }.eachCount()
    val parts = counts.map { (verb, count) ->
        val id = when (verb) {
            "read" -> R.plurals.chat_run_read
            "search" -> R.plurals.chat_run_search
            "edit" -> R.plurals.chat_run_edit
            "run" -> R.plurals.chat_run_run
            "fetch" -> R.plurals.chat_run_fetch
            "thought" -> R.plurals.chat_run_thought
            else -> R.plurals.chat_run_other
        }
        pluralStringResource(id, count, count)
    }
    val locale = androidx.compose.ui.platform.LocalConfiguration.current.locales[0]
    val text = parts.joinToString(", ").replaceFirstChar { it.titlecase(locale) }
    val pictures = remember(row) { row.items.flatMap(ChatPicture::of) }
    Column {
        Row(Modifier.padding(top = 4.dp).height(32.dp).clip(RoundedCornerShape(8.dp))
            .clickable(role = Role.Button) { room.opened["run" + row.id] = !row.open }.testTag("run-${row.id}"),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(text, color = ink.muted, fontSize = 14.sp)
            Glyph(G.ChevronRight, Modifier.rotate(if (row.open) 90f else 0f), tint = ink.quiet, size = 14.dp)
        }
        if (pictures.isNotEmpty() && !row.open) ChatStrip(room, pictures, Modifier.padding(top = 4.dp, bottom = 8.dp)) { room.opened["run" + row.id] = true }
    }
}

@Composable
private fun FilesButton(turn: ChatItem, open: () -> Unit) {
    val files = turn.json.optInt("files")
    val add = turn.json.optInt("add")
    val del = turn.json.optInt("del")
    Row(Modifier.height(36.dp).clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .07f))
        .clickable(role = Role.Button, onClick = open).padding(horizontal = 13.dp).testTag("files-${turn.id}"),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Glyph(G.FileText, tint = ink.text, size = 15.dp)
        Text(pluralStringResource(R.plurals.chat_files, files, files), color = ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
        if (add > 0) Text("+$add", color = ink.good, fontSize = 14.sp, fontWeight = FontWeight.Medium)
        if (del > 0) Text("−$del", color = ink.danger, fontSize = 14.sp, fontWeight = FontWeight.Medium)
    }
}

/** A card that was answered stays as a line: what, and whose. */
@Composable
private fun AnsweredRow(room: ChatRoom, item: ChatItem) {
    if (item.state == "answered" && item.json.optString("of") == "choose") return DecidedRow(room, item)
    val answer = item.json.optJSONObject("answer")
    val by = answer?.optString("by").orEmpty()
    val gone = item.state == "gone"
    val choice = answer?.optString("choice").orEmpty()
    val chosen = item.json.optJSONArray("choices")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }
        ?.firstOrNull { it.optString("id") == choice }
    val denied = chosen?.optBoolean("no") == true
    // The trust question (`"trust":true`): what was trusted goes by its name.
    val beforehand = item.json.optBoolean("trust")
    val words = when {
        gone -> t(R.string.chat_ask_gone)
        beforehand -> t(if (denied) R.string.chat_not_trusted else R.string.chat_trusted)
        denied -> t(R.string.chat_denied)
        else -> t(R.string.chat_allowed)
    }
    // Cut to a line; a press shows what was asked whole. An edit's line names its file (`what`), and opens to its diff.
    val diff = item.json.optString("diff").takeIf { it.isNotEmpty() && !gone }
    val code = (diff ?: item.json.optString("code")).takeIf { it.isNotEmpty() && !gone }
    val line = when {
        beforehand -> item.json.optString("what").trimEnd('/').substringAfterLast('/')
        diff != null -> item.json.optString("short").ifEmpty { item.json.optString("what") }
        else -> item.json.optString("short").ifEmpty { code.orEmpty() }
    }
    val whole = room.opened[item.id] == true
    Column {
    Row(Modifier.fillMaxWidth().heightIn(min = 34.dp)
        .then(if (code != null) Modifier.clickable(role = Role.Button) { room.opened[item.id] = !whole } else Modifier)
        .testTag("answered-${item.id}"), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Glyph(if (gone || denied) G.CircleStop else G.CircleCheck, tint = if (gone || denied) ink.quiet else ink.good, size = 16.dp)
        Text(words, color = ink.text, fontSize = 14.5.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if ((code != null || beforehand) && !whole && line.isNotEmpty()) Text(visible(line, breaks = false).replace('\n', ' '),
            Modifier.weight(1f, fill = false), color = ink.muted,
            fontFamily = FontFamily.Monospace, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (by.isNotEmpty()) Text("· " + if (by == room.by) t(R.string.chat_you, deviceKind()) else by, color = ink.muted, fontSize = 14.sp,
            maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    val added = ink.good
    val removed = ink.danger
    val quiet = ink.quiet
    if (code != null && whole) Text(remember(code, diff, added) {
        if (diff != null) diffText(visible(diff, breaks = false), added, removed, quiet) else AnnotatedString(given(item.json, code))
    }, Modifier.padding(start = 26.dp, bottom = 6.dp).fillMaxWidth()
        .clip(RoundedCornerShape(10.dp)).background(ink.text.copy(alpha = .06f)).padding(horizontal = 11.dp, vertical = 8.dp)
        .testTag("answered-whole-${item.id}"), color = ink.text, fontFamily = FontFamily.Monospace, fontSize = 13.sp, lineHeight = 19.sp)
    AnsweredFirst(room, item)
    }
}

/** Each question that was answered with its answer behind it, whole, and after the last by whom. */
@Composable
private fun DecidedRow(room: ChatRoom, item: ChatItem) {
    val answer = item.json.optJSONObject("answer")
    val by = answer?.optString("by").orEmpty()
    val who = if (by == room.by) t(R.string.chat_you, deviceKind()) else by
    val none = t(if (answer?.has("answers") == true) R.string.chat_skipped else R.string.chat_answered)
    val decisions = decisions(item)
    Column(Modifier.padding(vertical = 7.dp).testTag("answered-${item.id}").semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((index, each) in decisions.withIndex()) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            // Beside the first line, however many there are.
            Box(Modifier.heightIn(min = with(LocalDensity.current) { 20.sp.toDp() }), contentAlignment = Alignment.Center) { Glyph(G.CircleCheck, tint = ink.good, size = 16.dp) }
            val words = ink.text
            Text(androidx.compose.ui.text.buildAnnotatedString {
                append(each.question + "  ")
                pushStyle(androidx.compose.ui.text.SpanStyle(color = words)); append(each.answer?.let { said(it) } ?: none); pop()
                if (index == decisions.lastIndex && who.isNotEmpty()) append("\u00a0· $who")
            }, color = ink.muted, fontSize = 14.5.sp, lineHeight = 20.sp)
        }
        AnsweredFirst(room, item)
    }
}

/** Answered here too, at the same moment: the other answer counted, and this says whose. */
@Composable
private fun AnsweredFirst(room: ChatRoom, item: ChatItem) {
    room.answeredFirst[item.id]?.let { Text(said(it), Modifier.padding(start = 26.dp, bottom = 4.dp).testTag("answered-elsewhere-${item.id}"),
        color = ink.warning, fontSize = 14.sp) }
}

@Composable
private fun deviceKind(): String =
    t(if (androidx.compose.ui.platform.LocalConfiguration.current.smallestScreenWidthDp >= 600) R.string.chat_on_tablet else R.string.chat_on_phone)

@Composable
private fun NoteRow(room: ChatRoom, item: ChatItem) {
    if (item.json.optString("of") == "compact") return CompactRow(item)
    val tone = item.json.optString("tone", "plain")
    val color = when (tone) { "bad" -> ink.danger; "warn" -> ink.warning; else -> ink.quiet }
    Row(Modifier.fillMaxWidth().padding(top = 10.dp).testTag("note-${item.id}"), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(Modifier.padding(top = 3.dp)) {
            Glyph(when (tone) { "bad" -> G.CircleExclamationPoint; "warn" -> G.TriangleExclamationPoint; else -> G.Info }, tint = color, size = 16.dp)
        }
        Column(Modifier.weight(1f)) {
            // A note of taking back is made of several sentences: each is said on its own.
            Text(saidSentences(item.text), color = ink.text, fontSize = 15.sp, lineHeight = 22.sp)
            item.json.optString("more").takeIf { it.isNotEmpty() }?.let { Text(saidSentences(it), color = ink.muted, fontSize = 14.5.sp, lineHeight = 21.sp) }
            // What can be done about it, up to three things, while they still apply: "Go On at 18:00" only while the limit holds.
            val actions = (item.json.optJSONArray("actions")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }
                ?: listOfNotNull(item.json.optJSONObject("action"))).take(3)
                .filter { it.optString("id") != "continue-at-reset" || (room.state?.limitUntil ?: 0) > System.currentTimeMillis() }
            if (actions.isNotEmpty()) FlowRow(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)) {
                actions.forEachIndexed { index, action ->
                    Box(Modifier.height(36.dp).clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .08f))
                        .clickable(role = Role.Button) { room.act(item, action.optString("id")) }
                        .padding(horizontal = 13.dp).testTag(if (index == 0) "act-${item.id}" else "act-${item.id}-${action.optString("id")}"),
                        contentAlignment = Alignment.Center) {
                        Text(said(action.optString("name")), color = ink.text, fontSize = 14.5.sp, fontWeight = FontWeight.Medium)
                    }
                }
            }
            room.actProblem[item.id]?.let { Text(said(it), Modifier.padding(top = 6.dp), color = ink.muted, fontSize = 14.sp) }
        }
    }
}

/** A turn that ended in a failure of its own: said, with what is known. The agent's own note in the turn says it instead;
 * the notes of taking back that a turn could not be recorded, or its new files were not kept, say nothing of why it failed. */
@Composable
private fun LostRow(room: ChatRoom, turn: ChatItem) {
    val name = room.hello?.name?.ifEmpty { null } ?: "The agent"
    val unknown = turn.json.optString("end") == "unknown"
    if (!unknown && room.items.any { it.turn == turn.id && it.kind == "note" && !takebackNote(it) }) return
    Row(Modifier.fillMaxWidth().padding(top = 12.dp).testTag("lost-${turn.id}"), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(Modifier.padding(top = 3.dp)) { Glyph(G.CircleExclamationPoint, tint = ink.danger, size = 16.dp) }
        Column(Modifier.weight(1f)) {
            Text(t(R.string.chat_lost, name), color = ink.text, fontSize = 15.sp, lineHeight = 22.sp)
            Text(t(R.string.chat_lost_more), color = ink.muted, fontSize = 14.5.sp, lineHeight = 21.sp)
        }
    }
}
