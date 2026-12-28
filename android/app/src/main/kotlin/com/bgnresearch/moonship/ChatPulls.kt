package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPull
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The pull requests of a conversation: which of them stands over the field, and the one step that is next with it. */
@Stable
internal class ChatPulls(private val line: ChatLine, private val scope: CoroutineScope, private val unsent: () -> String, private val writes: (String) -> Unit, private val problem: (String?) -> Unit) {
    var all by mutableStateOf<List<ChatPull>>(emptyList())
        private set
    /** Those with a step on its way. */
    val busy = mutableStateMapOf<String, Unit>()
    /** Put away, each as it stood then: it is back once it stands otherwise. */
    private val gone = mutableStateMapOf<String, Any>()
    /** The one whose merge is asked about. */
    var asks by mutableStateOf<ChatPull?>(null)

    /** Over the field: the one with something to do, else the last that is still open. */
    val shown: ChatPull? get() = all.filter { it.stands && gone[it.url] != stand(it) }.let { open -> open.firstOrNull { it.next != null } ?: open.firstOrNull() }
    /** How many more are still open. */
    val more: Int get() = all.count { it.stands } - 1

    private fun stand(pull: ChatPull): Any = listOf(pull.state, pull.next, pull.conflict, pull.checks?.failed != 0, pull.head)

    fun told(pulls: List<ChatPull>) {
        if (pulls == all) return
        all = pulls
        // A merge is asked about as one saw it: what came since is not merged unseen.
        asks?.let { asked -> if (pulls.none { it.url == asked.url && it.head == asked.head && it.next == ChatPull.Step.Merge }) asks = null }
    }

    fun leave(pull: ChatPull) { gone[pull.url] = stand(pull) }

    /** The step that is next with [pull]: words for the agent go into the field, to be read before they are sent; a merge is asked about first. */
    fun next(pull: ChatPull) {
        when (pull.next) {
            null -> Unit
            ChatPull.Step.Merge -> asks = pull
            else -> does(pull, pull.next!!.word)
        }
    }

    fun merge(pull: ChatPull, how: String) {
        asks = null
        does(pull, "merge", how)
    }

    private fun does(pull: ChatPull, what: String, how: String? = null) {
        if (pull.url in busy) return
        busy[pull.url] = Unit
        problem(null)
        val ask = JSONObject().put("do", "pull").put("of", pull.url).put("what", what)
        if (how != null) ask.put("how", how).put("head", pull.head)
        scope.launch {
            try {
                line.ask(ask).optString("text").takeIf { it.isNotBlank() }?.let(writes)
            } catch (cancelled: CancellationException) { throw cancelled } catch (refused: ChatRefusal) { problem(refused.words) } catch (_: Exception) { problem(unsent()) } finally { busy -= pull.url }
        }
    }
}

/** Opens the pull request's page; one of a repository that is not the conversation's own, and one whose computer has no such page, on the web. */
internal fun ChatRoom.opensPull(fleet: Fleet, context: Context, url: String, number: Long, own: Boolean) {
    val ws = host.projects.listing.workspace(terminal)
    if (own && ws != null && ws.id.isNotEmpty() && host.board.able) fleet.open(PullPage(host, ws, number, link = url)) else context.openOut(url)
}

private fun stepWords(step: ChatPull.Step) = when (step) {
    ChatPull.Step.Resolve -> R.string.pulls_resolve
    ChatPull.Step.Ready -> R.string.pulls_ready
    ChatPull.Step.Fix -> R.string.pulls_fix
    ChatPull.Step.Merge -> R.string.pull_merge
}

/** How one stands, in a few words: what stands in its way comes first. */
@Composable
internal fun pullWords(pull: ChatPull): String {
    val checks = pull.checks
    return when {
        pull.state == "merged" || pull.state == "closed" -> t(pullState(pull.state))
        pull.state.isEmpty() -> visibleText(pull.repo)
        pull.conflict -> if (pull.base.isEmpty()) t(R.string.pulls_conflict) else t(R.string.pulls_conflicts, visibleText(pull.base))
        checks != null && checks.failed > 0 -> t(R.string.pulls_failed, checks.failed, checks.of)
        checks != null && checks.running > 0 -> t(R.string.pulls_run, checks.of - checks.running, checks.of)
        pull.state == "draft" -> t(R.string.ship_draft)
        pull.next == ChatPull.Step.Merge -> t(R.string.pulls_merges)
        checks != null -> t(R.string.pulls_passed)
        else -> t(R.string.ship_open_state)
    }
}

/** A line of one pull request: its sign in the colour of its state, what it is called, how it stands, and what is next with it. */
@Composable
internal fun PullLine(room: ChatRoom, pull: ChatPull, modifier: Modifier = Modifier, more: (@Composable () -> Unit)? = null, leave: (() -> Unit)? = null) {
    val fleet = LocalFleet.current
    val context = LocalContext.current
    val pulls = room.pulls
    val busy = pull.url in pulls.busy
    WordsAndEnd(Type.second, modifier, end = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            pull.next?.let { step -> WaitAction(t(stepWords(step)), "pull-next-${pull.number}", enabled = room.there && !busy) { pulls.next(pull) } }
            if (leave != null) Tool(G.X, t(R.string.close), Modifier.testTag("pull-leave"), onClick = leave)
        }
    }) {
        Row(Modifier.clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button) { room.opensPull(fleet, context, pull.url, pull.number, pull.own) }
            .semantics(mergeDescendants = true) {}.testTag("pull-${pull.number}").padding(vertical = 4.dp), Arrangement.spacedBy(6.dp)) {
            Box(Modifier.padding(top = 2.dp).size(18.dp.grown()), contentAlignment = Alignment.Center) {
                if (busy) WorkSign(size = 14.dp) else Glyph(if (pull.state == "merged") G.GitMerge else G.GitPullRequest, tint = if (pull.state.isEmpty()) ink.muted else pullTone(pull.state), size = 16.dp.grown())
            }
            Column {
                Text(listOf(pull.name, visibleText(pull.title)).filter { it.isNotEmpty() }.joinToString(" "), color = ink.text, style = Type.second, maxLines = if (largeText) 3 else 1, overflow = TextOverflow.Ellipsis)
                val failed = pull.stands && (pull.conflict || (pull.checks?.failed ?: 0) > 0)
                Text(pullWords(pull), color = if (failed) ink.danger else ink.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
                more?.invoke()
            }
        }
    }
}

/** The pull request of the conversation that wants something, over the field. */
@Composable
internal fun PullsLine(room: ChatRoom, modifier: Modifier, all: () -> Unit) {
    val pulls = room.pulls
    val pull = pulls.shown
    if (pull != null) PullLine(room, pull, modifier.testTag("chat-pull"), leave = { pulls.leave(pull) }, more = pulls.more.takeIf { it > 0 }?.let { more -> {
        Text(t(R.string.pulls_more, more), Modifier.clip(RoundedCornerShape(6.dp)).clickable(role = Role.Button, onClick = all).testTag("pulls-more").padding(vertical = 4.dp), color = ink.tint, style = Type.small)
    } })
    pulls.asks?.let { MergeAsked(room, it) }
}

/** A merge asks first, and names its way: the repository's usual one, and its others under it. */
@Composable
private fun MergeAsked(room: ChatRoom, pull: ChatPull) {
    var way by remember(pull) { mutableStateOf(pull.methods.first()) }
    val close = { room.pulls.asks = null }
    AlertDialog(onDismissRequest = close, modifier = Modifier.testTag("pull-merge-question"),
        title = { Text(if (pull.base.isEmpty()) t(R.string.pulls_merge_asks, pull.name) else t(R.string.pulls_merge_into, pull.name, visibleText(pull.base))) },
        text = if (pull.methods.size < 2) null else ({
            Column {
                for (one in pull.methods) Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(8.dp)).clickable(role = Role.RadioButton) { way = one }.testTag("pull-way-$one"),
                    verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { if (way == one) Glyph(G.Check, tint = ink.tint, size = 18.dp) }
                    Spacer(Modifier.width(8.dp))
                    Text(t(mergeWords(one)), color = ink.text, style = Type.row)
                }
            }
        }),
        confirmButton = { TextButton({ room.pulls.merge(pull, way) }, Modifier.testTag("pull-merges"), enabled = room.there) { Text(t(mergeWords(way))) } },
        dismissButton = { TextButton(close) { Text(t(R.string.cancel)) } })
}
