package com.bgnresearch.moonship

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ByItself
import com.bgnresearch.moonship.bridge.UpdateEntry
import com.bgnresearch.moonship.bridge.UpdateThing
import com.bgnresearch.moonship.kit.CardNote
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.OnOff
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.card
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.toEnd
import java.io.Closeable
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Updates: whether Moonship and the agents on every connected computer are the newest, and one press that brings them there. How an update goes is known by the Fleet
 * ([FleetUpdates]), so it goes on, and is told, whether the page is open or not. */
internal class UpdatesPage(val fleet: Fleet, at: Computer? = null) : Panel, Closeable {
    override val subject get() = "updates"
    /** The computer whose card is to be in sight, until it is. */
    var at by mutableStateOf(at?.id)

    /** Whoever leaves it has seen what was done. */
    override fun close() = fleet.updates.leave()
}

/** A thing of a computer with what can be done about it. [pressed]: that was asked for a moment ago, and is not answered yet. */
internal data class UpdateRow(val thing: UpdateThing, val acts: List<UpdateAct> = emptyList(), val pressed: Boolean = false)

/** What Moonship gives to the agents of a computer: how that stands, and whether it can be put there from here now. [pressed]: that is under way. */
internal data class SetupRow(val lines: List<UpdateLine>, val puts: Boolean = false, val pressed: Boolean = false)

/** A computer on the page: what there is on it, what one press on all of that is for, and at its foot what Moonship gives to its agents and whether all that is newer
 * comes there by itself. */
internal class UpdateCard(
    val id: String,
    val name: String,
    val rows: List<UpdateRow> = emptyList(),
    val sum: UpdateSum = UpdateSum(),
    /** More of it is on its way. */
    val reads: Boolean = false,
    /** Its agents can be updated from here only once its Moonship is. */
    val later: Boolean = false,
    /** None where it does not tell of it. */
    val setup: SetupRow? = null,
    /** None where it does nothing of itself. */
    val itself: ByItself? = null,
    /** It is there, and can be told something. */
    val here: Boolean = true,
    /** Its own, by which it says when something was. */
    val clock: PlanClock? = null,
    /** What stands between the person and the computer. */
    val net: (@Composable () -> Unit)? = null,
) {
    /** It has a plane, and its name stands over that. */
    val stands get() = rows.isNotEmpty() || reads
    /** So many of the list's items are its own. */
    val items get() = (if (net == null) 0 else 1) + if (stands) 2 + rows.size + listOf(reads, later, setup != null, itself != null).count { it } else 0
}

@Composable
internal fun UpdatesScreen(fleet: Fleet, page: UpdatesPage) {
    val updates = fleet.updates
    val context = LocalContext.current
    val say = appWords()
    val back = waysBack(fleet)
    // One that is reached over SSH alone has no Moonship there.
    val hosts = fleet.saved.filter { it.profile.isBridge }
    val lone = hosts.singleOrNull()
    val away = buildSet { for (host in hosts) key(host.id) { if (isAway(host) && !host.renews) add(host.id) } }
    LaunchedEffect(hosts.filter { it.interactive }.map { it.id to it.connectionId }) {
        for (host in hosts) if (host.interactive) launch { host.versions.read() }
    }
    val cards = hosts.map { host -> key(host.id) { cardOf(fleet, host, host.id in away, lone == null, host.awaits?.id in away, back) } }
    val sum = updates.sum
    val list = rememberLazyListState()
    val ready = cards.none { it.reads && it.rows.isEmpty() }
    LaunchedEffect(page.at, ready) {
        if (page.at == null || !ready) return@LaunchedEffect
        val before = cards.takeWhile { it.id != page.at }
        if (before.isNotEmpty() && before.size < cards.size) list.scrollToItem(before.sumOf { it.items })
        page.at = null
    }
    var pulled by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    UpdatesView(cards, { card, thing, act ->
        fleet.lookup(card.id)?.let { host ->
            when (act) {
                UpdateAct.Update -> updates.start(host, listOf(thing))
                UpdateAct.Now -> updates.now(host, thing)
                UpdateAct.Out -> updates.out(host, thing)
                UpdateAct.Answer, UpdateAct.Terminal -> updates.show(host, thing)
                UpdateAct.Again -> updates.again(host, thing)
                UpdateAct.Copy -> {
                    context.copy(thing.reading.command)
                    ListFoot.say(say(R.string.copied, emptyArray()), null, ofList = false)
                }
            }
        }
    }, { card -> fleet.lookup(card.id)?.let(updates::startAll) }, { card -> fleet.lookup(card.id)?.let(updates::setUp) },
        { card, on -> fleet.lookup(card.id)?.let { updates.turn(it, on) } }, fleet::back, list, lone?.takeIf { it.id in away }?.let { t(it.awayWord) }, pulled, {
        scope.launch {
            pulled = true
            try {
                coroutineScope { for (host in hosts) if (host.interactive) launch { host.versions.read(fresh = true) } }
            } finally {
                pulled = false
            }
        }
    }, if (hosts.isEmpty() || lone != null && lone.id in away) ({ NoUpdates(lone, back) }) else null,
        if (sum.starts || sum.going > 0) ({ UpdatesFoot(sum, lone != null, updates::startAll) }) else null)
}

/** What the page has of [host]. [several]: it is one of more, so that one which is away has a line that says so, unless it waits for another ([behind]) that has one. */
@Composable
private fun cardOf(fleet: Fleet, host: Computer, away: Boolean, several: Boolean, behind: Boolean, back: (Computer) -> Unit): UpdateCard {
    val updates = fleet.updates
    val book = host.versions
    // Its rows come together, so that none steps in between others under the finger. One that takes long is not waited for.
    var drawn by remember { mutableStateOf(book.whole) }
    LaunchedEffect(book.whole) {
        if (!book.whole) delay(TOGETHER)
        drawn = true
    }
    val name = visibleText(host.profile.name)
    if (away) return UpdateCard(host.id, name, net = if (several && !behind) ({ ComputerNet(host, true, "updates", back) {} }) else null)
    val things = updates.things(host)
    // What is done is told for a minute, and then stands among what is up to date.
    for (thing in things) if (thing.told?.state == UpdateEntry.State.Done) key(thing.id) {
        LaunchedEffect(thing.entry?.id, thing.entry?.windowWaits) {
            delay(TOLD)
            updates.putAway(host, thing)
        }
    }
    val rows = things.filter { drawn || it.underWay }.map { UpdateRow(it, it.acts(updates.takes(host, it)), updates.isPressed(host, it)) }
    val silent = book.failed && !book.whole
    val able = updates.setsUp(host)
    val setup = host.projects.setup?.takeIf { drawn && it.rows.isNotEmpty() }
        ?.let { SetupRow(it.lines(host.agentProfiles.orEmpty(), able), able && host.interactive && it.wishes.isNotEmpty(), updates.isSetUp(host)) }
    return UpdateCard(host.id, name, rows, updates.sum(host), reads = !silent && (!book.whole || !drawn),
        later = drawn && book.ability?.agents == false && things.any { !it.isMoonship && it.reading.updatable }, setup, updates.itself(host).takeIf { drawn }, host.interactive, planClock(host.clockNow),
        net = if (silent && host.interactive) ({ ComputerNet(host, false, "updates", back) { host.scope.launch { book.read(fresh = true) } } }) else null)
}

/** The page as it is seen: a card for each computer, first in each what is behind. [place] stands where there is no computer to tell of, and [foot] has the one press for
 * everything everywhere. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun UpdatesView(cards: List<UpdateCard>, act: (UpdateCard, UpdateThing, UpdateAct) -> Unit, all: (UpdateCard) -> Unit, setUp: (UpdateCard) -> Unit,
    turn: (UpdateCard, Boolean) -> Unit, back: () -> Unit, list: LazyListState = rememberLazyListState(), subtitle: String? = null, pulled: Boolean = false, pull: () -> Unit = {},
    place: (@Composable () -> Unit)? = null, foot: (@Composable () -> Unit)? = null) {
    Column(Modifier.fillMaxSize().testTag("updates-page")) {
        PageHead(t(R.string.updates_title), subtitle = subtitle, back = back)
        PullToRefreshBox(pulled, pull, Modifier.weight(1f).fillMaxWidth()) {
            LazyColumn(Modifier.fillMaxSize().then(if (foot == null) Modifier.toEnd() else Modifier).testTag("updates-list"), list,
                contentPadding = PaddingValues(bottom = if (foot != null) FOOT_FADE else 12.dp + LocalEnd.current)) {
                for (one in cards) cardIn(one, several = cards.size > 1, { all(one) }, { setUp(one) }, { turn(one, it) }) { thing, what -> act(one, thing, what) }
                if (place != null) item("place") { Box(Modifier.fillParentMaxHeight(.75f)) { place() } }
            }
        }
        foot?.invoke()
    }
}

private fun LazyListScope.cardIn(one: UpdateCard, several: Boolean, all: () -> Unit, setUp: () -> Unit, turn: (Boolean) -> Unit, act: (UpdateThing, UpdateAct) -> Unit) {
    if (one.net != null) item(one.id + "/net", "net") { Box(Modifier.inPage().padding(top = Measure.gap)) { one.net() } }
    if (!one.stands) return
    // With one computer alone the page's own press is the same, and one thing alone has its own.
    item(one.id + "/name", "name") { CardName(one, if (several && one.sum.moonships + one.sum.agents > 1) all else null) }
    card(one.id, apart = 0.dp, under = if (one.later) ({ CardNote(t(R.string.updates_after)) }) else null, moves = true) {
        for (row in one.rows) row(row.thing.id, WORDS) { ThingRow(one, row) { act(row.thing, it) } }
        if (one.reads) row("reads", WORDS) { Reading() }
        if (one.setup != null) row("setup", WORDS) { Given(one, one.setup, setUp) }
        if (one.itself != null) row("itself", WORDS) { Itself(one, one.itself, turn) }
    }
}

@Composable
private fun CardName(one: UpdateCard, all: (() -> Unit)?) = Row(Modifier.inPage().padding(top = 8.dp, bottom = 2.dp, end = Measure.margin)) {
    SectionTitle(one.name, Modifier.weight(1f).alignByBaseline().padding(start = Measure.inset))
    if (all != null) t(R.string.updates_all).let { words -> Box(Modifier.alignByBaseline()) { Word(words, "updates-all-" + one.id, words + ", " + one.name, all) } }
}

/** A thing: its sign, its name, its version and how its update goes, and what can be done about it: one press at the row's end, several under its words. */
@Composable
private fun ThingRow(card: UpdateCard, row: UpdateRow, act: (UpdateAct) -> Unit) {
    val thing = row.thing
    val name = if (thing.isMoonship) "Moonship" else visibleText(thing.title)
    val lines = thing.lines(card.clock)
    val heard = (listOf(name) + lines.map { said(it.spoken) }).joinToString(", ")
    val entry = if (thing.underWay) thing.entry else thing.told
    val alone = row.acts.singleOrNull().takeIf { entry == null }
    val tag = "update-${card.id}-${thing.id}"
    val end: (@Composable () -> Unit)? = when {
        row.pressed -> ({ AtEnd { TurningRing(size = SIGN.grown(), tint = ink.muted) } })
        alone != null -> ({ t(alone.words).let { words -> Word(words, "$tag-${alone.tag}", "$words, $name") { act(alone) } } })
        entry != null -> ({ AtEnd { Sign(entry) } })
        else -> null
    }
    Row(Modifier.fillMaxWidth().testTag(tag).padding(start = Measure.inset), Arrangement.spacedBy(GAP)) {
        Box(Modifier.padding(top = ROOM + 2.dp)) { if (thing.isMoonship) MoonshipTile() else AgentTile(thing.profiles.firstOrNull()?.program, TILE) }
        Column(Modifier.weight(1f)) {
            // A sign is small enough to stand beside any words.
            WordsAndEnd(Type.body, Modifier.fillMaxWidth(), gap = 4.dp, around = ROOM, below = -ROOM, hang = Measure.margin, most = if (alone == null) 99 else 4, end = end) {
                Column(Modifier.padding(end = if (end == null) Measure.inset else 0.dp).heightIn(min = 56.dp).padding(vertical = ROOM).semantics(mergeDescendants = true) { contentDescription = heard },
                    Arrangement.spacedBy(2.dp, Alignment.CenterVertically)) {
                    NameText(name, color = if (thing.stands) ink.text else ink.muted, style = Type.body.copy(fontWeight = if (thing.stands) FontWeight.Medium else FontWeight.Normal,
                        lineHeight = Type.row.lineHeight))
                    for (line in lines) Line(line)
                }
            }
            // Under each other the finger's room keeps them apart, but for the largest text, which fills it.
            if (alone == null && row.acts.isNotEmpty()) FlowRow(Modifier.padding(end = Measure.inset, bottom = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(Measure.gap), verticalArrangement = Arrangement.spacedBy(if (largeText) Measure.gap else 0.dp)) {
                for (one in row.acts) SideWay(t(one.words), "$tag-${one.tag}", !row.pressed) { act(one) }
            }
        }
    }
}

@Composable
private fun Line(line: UpdateLine) = NameText(said(line.words), color = when (line.tone) {
    UpdateLine.Tone.Quiet -> ink.muted
    UpdateLine.Tone.Asks -> ink.warning
    UpdateLine.Tone.Failed -> ink.danger
}, style = Type.second)

/** What Moonship gives to the agents of the computer, and one press that puts it there. */
@Composable
private fun Given(card: UpdateCard, setup: SetupRow, put: () -> Unit) {
    val name = t(R.string.updates_setup)
    val tag = "updates-setup-" + card.id
    val end: (@Composable () -> Unit)? = when {
        setup.pressed -> ({ AtEnd { TurningRing(size = SIGN.grown(), tint = ink.muted) } })
        setup.puts -> ({ t(R.string.there_set_up_go).let { words -> Word(words, "$tag-go", "$words, $name", put) } })
        else -> null
    }
    WithSign(G.Plug, Modifier.testTag(tag)) {
        WordsAndEnd(Type.body, Modifier.fillMaxWidth(), gap = 4.dp, around = ROOM, below = -ROOM, hang = Measure.margin, most = 6, end = end) {
            NameAndLines(name, setup.lines, Modifier.padding(end = if (end == null) Measure.inset else 0.dp).semantics(mergeDescendants = true) {})
        }
    }
}

/** The switch for all that is newer, and under its name what the computer does now. */
@Composable
private fun Itself(card: UpdateCard, itself: ByItself, turn: (Boolean) -> Unit) =
    WithSign(G.RefreshCw, Modifier.toggleable(itself.on, card.here, Role.Switch, onValueChange = turn).testTag("updates-itself-" + card.id).padding(end = Measure.inset)) {
        WordsAndEnd(Type.body, Modifier.fillMaxWidth(), gap = 16.dp, around = ROOM, below = 0.dp, most = 6, end = { OnOff(itself.on, enabled = card.here) }) {
            NameAndLines(t(R.string.updates_itself_name), listOf(UpdateLine(itself.says())))
        }
    }

/** A row of a card's foot: its sign stands where the things over it have theirs. */
@Composable
private fun WithSign(sign: G, modifier: Modifier, content: @Composable () -> Unit) = Row(Modifier.fillMaxWidth().then(modifier).padding(start = Measure.inset), Arrangement.spacedBy(GAP)) {
    Box(Modifier.padding(top = ROOM + 2.dp).size(TILE), contentAlignment = Alignment.Center) { Glyph(sign, tint = ink.muted, size = SIGN) }
    Box(Modifier.weight(1f)) { content() }
}

@Composable
private fun NameAndLines(name: String, lines: List<UpdateLine>, modifier: Modifier = Modifier) =
    Column(modifier.heightIn(min = 56.dp).padding(vertical = ROOM), Arrangement.spacedBy(2.dp, Alignment.CenterVertically)) {
        NameText(name, style = Type.body.copy(lineHeight = Type.row.lineHeight))
        for (line in lines) Line(line)
    }

private val UpdateAct.tag get() = name.lowercase()

@Composable
private fun AtEnd(sign: @Composable () -> Unit) = Box(Modifier.heightIn(min = Measure.target).padding(horizontal = Measure.margin), contentAlignment = Alignment.Center) { sign() }

/** How an update stands, in a sign. The words beside it say it. */
@Composable
private fun Sign(entry: UpdateEntry) = when (entry.state) {
    UpdateEntry.State.Waits, UpdateEntry.State.Queued -> Glyph(G.Clock3, tint = ink.muted, size = SIGN.grown())
    UpdateEntry.State.Runs -> StatusGlyph(Status.Working, size = SIGN.grown(), silent = true)
    UpdateEntry.State.Quiet -> StatusGlyph(if (entry.minutes == 0) Status.Working else Status.Question, size = SIGN.grown(), silent = true)
    UpdateEntry.State.Asks -> StatusGlyph(Status.Question, size = SIGN.grown(), silent = true)
    UpdateEntry.State.Done -> StatusGlyph(Status.Done, size = SIGN.grown(), silent = true)
    UpdateEntry.State.Failed, UpdateEntry.State.Cut -> StatusGlyph(Status.Failed, size = SIGN.grown(), silent = true)
}

/** Moonship's own sign on the ground of its icon, as large as an agent's. What its drawing leaves free round it is for the masks of a launcher, and is cut off. */
@Composable
private fun MoonshipTile() = Box(Modifier.size(TILE).clip(RoundedCornerShape(TILE * .3f)).background(Brush.linearGradient(listOf(Color(0xFF5F91FF), Color(0xFF3E51CA)))),
    contentAlignment = Alignment.Center) { Image(painterResource(R.drawable.moonship_mark), null, Modifier.requiredSize(TILE * 1.5f)) }

@Composable
private fun Reading() = Row(Modifier.padding(horizontal = Measure.inset, vertical = ROOM), Arrangement.spacedBy(GAP), Alignment.CenterVertically) {
    Box(Modifier.size(TILE), contentAlignment = Alignment.Center) { TurningRing(size = 18.dp, tint = ink.muted) }
    NameText(t(R.string.task_reading), color = ink.muted, style = Type.row)
}

/** The one press for everything that is behind, with what that is, or how many updates still go on. */
@Composable
internal fun UpdatesFoot(sum: UpdateSum, alone: Boolean, start: () -> Unit) =
    if (sum.starts) PageFoot(line = said(sum.covers(alone)), tag = "updates") { MainAction(t(R.string.updates_all), tag = "updates-all", onClick = start) }
    else PageFoot { MainAction(said(sum.underWay()), tag = "updates-going", busy = true) {} }

/** The page where there is no computer to tell of, or the only one is away. */
@Composable
private fun NoUpdates(lone: Computer?, back: (Computer) -> Unit) =
    PlaceState(if (lone?.connecting == true) PlaceState.Dialing else PlaceState.Empty, visibleText(lone?.profile?.name.orEmpty()), tag = "updates-place", failed = "",
        empty = if (lone != null) awayWords(lone, back) else PlaceWords(t(R.string.updates_none), t(R.string.tasks_from), icon = G.Download))

/** A sentence that says a computer is to be updated, with the way to do that ([open]) beside it, or under it where the line has no room for both. */
@Composable
internal fun UpdateSentence(words: String, modifier: Modifier = Modifier, tint: Color = ink.muted, style: TextStyle = Type.row, open: () -> Unit) =
    WordsAndEnd(style, modifier.fillMaxWidth(), gap = 0.dp, hang = Measure.margin, most = 6, end = { Word(t(R.string.updates_way), UPDATE_TAG, run = open) }) {
        NameText(words, color = tint, style = style)
    }

/** Of every way to the page that stands at such a sentence. */
internal const val UPDATE_TAG = "open-updates"

private val TILE: Dp = 30.dp
private val GAP = 12.dp
private val SIGN = 20.dp
/** What the words of a row keep free over and under themselves. */
private val ROOM = 9.dp
/** Where they begin, and with them the line between two rows. */
private val WORDS = Measure.inset + TILE + GAP
/** So long, in ms, the versions on a computer are waited for before those are shown that came. */
private const val TOGETHER = 2_500L
/** So long is told what was done. */
private const val TOLD = 60_000L
