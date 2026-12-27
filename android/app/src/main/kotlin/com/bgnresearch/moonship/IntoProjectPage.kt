package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.TurnLook
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.Voice
import com.bgnresearch.moonship.kit.lit
import com.bgnresearch.moonship.kit.scrolls
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.tells
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/* The page on which a conversation without a project goes on in one: two ways, a project there is or a new one; what that is and where, as new work says it; and in the place of its
 * words the conversation itself, with the folder it has of its own and an empty one under it. One button at the foot, which says what it does or what is missing. */

@Composable
internal fun IntoProjectScreen(fleet: Fleet, page: IntoProject) {
    val host = page.host
    val view = page.shown()
    val turn = page.turn
    val listing = host.projects.listing
    val keyboard = LocalSoftwareKeyboardController.current
    val focuses = LocalFocusManager.current
    val back = waysBack(fleet)
    val hands = remember(fleet, page) { StartHands(fleet, page, back) }
    val front = LocalWindowInfo.current.isWindowFocused
    val typing = page.field != null && keyboardUp()
    LaunchedEffect(front, typing) { if (front) page.typing = typing }
    // How it stands is asked anew as it goes on or comes to rest, and as its computer's list changes about it.
    val link = host.connectionId.takeIf { host.interactive && host.projects.known && listing.turns }
    val row = listing.temps.firstOrNull { page.terminal in it.terminals }
    LaunchedEffect(page, link, page.session?.signal, row?.folder, row?.made, listing.workspaces.size) { if (link != null && !page.going) page.looks() }
    val ended = host.interactive && host.projects.known && page.session == null
    LaunchedEffect(ended) {
        if (!ended) return@LaunchedEffect
        delay(1_000)
        fleet.close(page)
    }
    // There are no words to go on to from the name: the keyboard goes.
    LaunchedEffect(page.calls) {
        if (!page.called()) return@LaunchedEffect
        keyboard?.hide()
        focuses.clearFocus()
    }
    // "Choose a Folder" leads to the two there are: they light up.
    var asked by remember(page) { mutableIntStateOf(0) }
    val press: () -> Unit = {
        if (view.step == StartStep.Half) asked++ else {
            if (view.step == null) keyboard?.hide()
            hands.press(view)
        }
    }
    Column(Modifier.fillMaxSize().testTag("into-project-page")) {
        PageHead(t(R.string.turn_into), back = { fleet.back() }, tag = "into-project")
        Box(Modifier.weight(1f).fillMaxWidth().then(if (page.going) Modifier.still() else Modifier), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = Measure.page).fillMaxWidth().scrolls().padding(bottom = 24.dp)) {
                if (turn != null) {
                    StartKinds(page, view.kind, menu = largeText, Modifier.padding(horizontal = Measure.margin).padding(bottom = 20.dp))
                    StartLead(page, view, hands, low = false)
                    Spacer(Modifier.height(20.dp))
                }
                GoesOn(page, view, hands, asked)
            }
        }
        val older = host.projects.known && !listing.turns
        val problem = page.draft.problem ?: page.unheard.takeIf { turn == null }
        val line = when {
            problem != null -> said(problem)
            turn == null && older -> StartTells(appWords(), LocalConfiguration.current.locales[0]).say(StartSentence.Older(host.profile.name))
            else -> null
        }
        PageFoot(line = line, tag = "into-project-foot", holds = page.field != null) {
            val step = view.step
            when {
                turn == null && older -> PlainAnswer(t(StartStep.Update.words), Modifier.widthIn(max = 360.dp), "into-project-go") { fleet.openUpdates(host) }
                turn == null && page.unheard != null -> PlainAnswer(t(R.string.kit_try_again), Modifier.widthIn(max = 360.dp), "into-project-go") { host.scope.launch { page.looks() } }
                turn == null -> MainAction(t(R.string.turn_into), tag = "into-project-go", busy = true) {}
                step != null -> PlainAnswer(t(step.words), Modifier.widthIn(max = 360.dp), "into-project-go", onClick = press)
                else -> MainAction(t(view.verb.words), tag = "into-project-go", busy = page.going || page.opening || view.waits, enabled = view.ready, onClick = press)
            }
        }
    }
    StartQuestions(hands)
    if (turn != null) {
        Findings(page, view)
        ReadsBranches(page, view.now, host)
    }
}

/** What is on its way is not chosen anew. */
private fun Modifier.still() = pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } } }

/** The conversation and how much of it goes along, and under a line where in the project it goes; [asked] counts how often that was missing. */
@Composable
private fun GoesOn(page: IntoProject, view: StartView, hands: StartHands, asked: Int) {
    val shape = RoundedCornerShape(22.dp)
    val title = visibleText(page.session?.tabTitle.orEmpty()).let { now -> remember(page) { mutableStateOf(now) }.also { if (now.isNotEmpty()) it.value = now }.value }
    val agent = visibleText(page.turn?.look?.agent.orEmpty()).ifEmpty { page.program?.label ?: title }
    val goes = t(if (view.goes == TurnLook.Goes.Summary) R.string.turn_summary else R.string.turn_whole, agent)
    val places = if (page.turn == null) emptyList() else view.halves(startWords())
    val voice = remember { Voice() }
    val light = lit(asked, voice, t(R.string.turn_step_folder))
    val over = ink.text
    Column(Modifier.padding(horizontal = Measure.margin).fillMaxWidth().clip(shape).background(Plane.raised).border(.75.dp, Plane.line, shape)) {
        Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}.tagged("into-project-talk").heightIn(min = 68.dp).padding(horizontal = 14.dp, vertical = 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            AgentTile(page.program, 30.dp)
            Column(Modifier.weight(1f)) {
                NameText(title, color = ink.text, style = Type.row.copy(fontWeight = FontWeight.SemiBold), maxLines = if (largeText) 4 else 2)
                if (page.turn != null) Text(goes, Modifier.tagged("into-project-says").tells(goes), color = ink.muted, style = Type.second)
            }
        }
        if (places.isNotEmpty()) Box(Modifier.fillMaxWidth().drawWithContent {
            drawContent()
            if (light.value > 0) drawRect(over, alpha = light.value * .16f)
        }) {
            Box(Modifier.fillMaxWidth().height(.75.dp).background(Plane.line))
            StartPlaces(page, view.now, hands, places, enabled = !page.going, bare = true)
        }
    }
}
