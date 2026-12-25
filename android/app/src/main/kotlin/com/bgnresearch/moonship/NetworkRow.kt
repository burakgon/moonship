package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.NetworkAsk
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Settled
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.tells

/** The one thing there is to say of the computers over the list of agents, where a person is: what an agent asks for, that a computer knows this phone no more, the computers that
 * could be on it with one press, or those that such a press is bringing. */
internal sealed interface NetworkLine {
    /** What its buttons are about. A press that was meant for something else does not count. */
    val about: Any

    class Asks(val asked: Petition) : NetworkLine { override val about get() = asked.key }
    class Forgot(val host: Computer) : NetworkLine { override val about get() = host.id }
    class More(val offer: MoreComputers) : NetworkLine { override val about get() = offer.host.id to offer.rows.map { it.name } }
    class Brings(val these: Bringing) : NetworkLine { override val about get() = these }
}

/** One of these at a time. What a person began comes to its end first. */
internal val FleetNetwork.line: NetworkLine? get() = bringing?.let(NetworkLine::Brings) ?: asked.firstOrNull()?.let(NetworkLine::Asks) ?: forgotten?.let(NetworkLine::Forgot)
    ?: offering?.let(NetworkLine::More)

/** [line] as the first row of the list. */
@Composable
internal fun NetworkRow(network: FleetNetwork, line: NetworkLine, modifier: Modifier = Modifier) {
    val words: String
    val action: String?
    val tag: String
    val run: () -> Unit
    var leave: (() -> Unit)? = null
    when (line) {
        is NetworkLine.Asks -> {
            words = t(R.string.net_asks_change, visibleText(line.asked.ask.by).ifEmpty { t(R.string.net_an_agent) })
            action = t(R.string.net_answer)
            tag = "network-ask"
            run = { network.show(line.asked) }
        }
        is NetworkLine.Forgot -> {
            words = t(here(R.string.net_forgot, R.string.net_forgot_tablet), visibleText(line.host.profile.name))
            action = t(R.string.net_again).takeUnless { line.host.neighbours.joining }
            tag = "network-again"
            run = { network.again(line.host) }
        }
        is NetworkLine.More -> {
            val name = visibleText(line.offer.host.profile.name)
            val one = line.offer.rows.singleOrNull()
            words = if (one != null) t(R.string.net_has_one, name, visibleText(one.title)) else t(R.string.net_has_more, name, line.offer.rows.size)
            action = t(if (one != null) R.string.net_add else R.string.net_add_all).takeUnless { line.offer.comes }
            tag = "network-more"
            run = { network.bring(line.offer) }
            leave = { network.pass(line.offer) }
        }
        is NetworkLine.Brings -> {
            words = line.these.title?.let { t(R.string.line_connecting, visibleText(it)) } ?: t(R.string.net_connecting, line.these.count)
            action = null
            tag = "network-more"
            run = {}
        }
    }
    QuietRow(words, action, tag, modifier, line.about, leave, run)
}

/** [words] with the one thing that can be done, or a ring while that is under way, and a way to put them away where there is one to [leave] them by. They come by themselves, over rows
 * that a finger may be on its way to: a press counts only once they have stood in their place for a moment and have been [about] the same. */
@Composable
internal fun QuietRow(words: String, action: String?, tag: String, modifier: Modifier = Modifier, about: Any? = null, leave: (() -> Unit)? = null, run: () -> Unit) {
    val settled = remember(about) { Settled() }
    fun once(act: () -> Unit) { if (settled.now) act() }
    // While the ring turns they are as high as they were: nothing under them moves for that.
    var high by remember { mutableIntStateOf(0) }
    val least = if (action == null) with(LocalDensity.current) { high.toDp() } else 0.dp
    WordsAndEnd(Type.second, modifier.fillMaxWidth().padding(horizontal = ListSize.outside, vertical = Measure.gap)
        .onGloballyPositioned {
            settled.stands(it.positionInWindow())
            if (action != null) high = it.size.height
        }.clip(RoundedCornerShape(Measure.corner)).background(Plane.raised).testTag(tag).heightIn(min = least).padding(start = Measure.inset),
        gap = 0.dp, around = 12.dp, below = 0.dp, hang = Measure.margin, end = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (action == null) Box(Modifier.size(Measure.target), contentAlignment = Alignment.Center) { TurningRing(size = 18.dp) }
            else Word(action, "$tag-do") { once(run) }
            if (leave != null) HeadControl(G.X, t(R.string.close), tag = "$tag-leave") { once(leave) }
        }
    }) { NameText(words, Modifier.padding(vertical = 12.dp).then(if (action == null) Modifier.tells(words) else Modifier), color = ink.muted, style = Type.second) }
}

/** What an agent asks, over whatever is open: who asks and in which project, what would change, and the two answers. Whoever puts it away has allowed nothing, and finds it
 * over the list for as long as it stands. */
@Composable
internal fun NetworkQuestion(fleet: Fleet) {
    val network = fleet.network
    val asked = network.shown ?: return
    // Somebody answered it elsewhere, or the computer is away.
    LaunchedEffect(asked.key, asked.stands) { if (!asked.stands) network.putAway(asked) }
    if (!asked.stands) return
    QuestionSheet(asked.ask, { network.putAway(asked) }) { network.answer(asked, it) }
}

/** The question as it is seen. It comes by itself, where a finger just was: an answer counts only once it has stood in its place for a moment. */
@Composable
internal fun QuestionSheet(ask: NetworkAsk, putAway: () -> Unit, answer: (Boolean) -> Unit) {
    val settled = remember(ask) { Settled() }
    fun give(yes: Boolean) { if (settled.now) answer(yes) }
    Sheet(t(R.string.net_asks, visibleText(ask.by).ifEmpty { t(R.string.net_an_agent) }), putAway) {
        if (ask.project.isNotEmpty()) NameText(visibleText(ask.project), Modifier.testTag("network-project"), color = ink.muted, style = Type.second)
        for (sentence in ask.sentences()) NameText(sentence, Modifier.testTag("network-change"), style = Type.body)
        if (ask.all) NameText(t(R.string.net_later_too), color = ink.muted, style = Type.second)
        AnswerPair(t(R.string.net_dont_allow), t(R.string.net_allow), { give(false) }, { give(true) },
            Modifier.padding(top = Measure.gap).onGloballyPositioned { settled.stands(it.positionInWindow()) }, tag = "network-answer")
    }
}
