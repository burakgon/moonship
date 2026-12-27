package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.ChatTrust
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import org.json.JSONObject

/** Whether a folder is trusted that was brought there or made: on which computer it is, where, and what it came from, as a yes is for that very folder. What a project elsewhere has beside
 * its commits can come along, once somebody ticks it. */
@Composable
internal fun TrustCard(room: ChatRoom, ask: ChatAsk.Allow, trust: ChatTrust, folded: Boolean, keys: CardKeys, modifier: Modifier, unfold: () -> Unit) {
    val asks = room.asks
    val card = ask.item
    val ready = settled(room, card)
    val (main, no) = ask.main to ask.no
    fun give(choice: JSONObject) {
        if (!ready || !asks.takesPress) return
        val copy = if (choice === main) room.brings.chosen(card.id, trust) else emptyList()
        if (copy.isNotEmpty()) room.brings.begins(trust, copy)
        asks.answer(card, choice.optString("id"), copy = copy)
    }
    Keyed(keys, CardKeys.Does(command = if (folded || main == null) null else ({ give(main) })))
    val title = visible(said(card.title), breaks = false)
    AskPlane(Status.Question, title, modifier, if (folded) "card-folded" else "allow-${card.id}", trailing = cardOf(room, card), folded = folded, unfold = unfold,
        spoken = t(R.string.card_asks_what, asker(room), title), answers = {
            Refused(asks.notTaken[card.id], card.id)
            when {
                main != null && no != null -> AnswerPair(visible(said(no.optString("name")), breaks = false), visible(said(main.optString("name")), breaks = false), { give(no) }, { give(main) },
                    plainEnabled = ready, mainEnabled = ready, plainTag = "deny-${card.id}", mainTag = "allow-main-${card.id}")
                main != null -> MainAnswer(visible(said(main.optString("name")), breaks = false), tag = "allow-main-${card.id}", enabled = ready) { give(main) }
                no != null -> PlainAnswer(visible(said(no.optString("name")), breaks = false), tag = "deny-${card.id}", enabled = ready) { give(no) }
            }
            val alone = main == null && no == null
            if (alone || asks.notTaken[card.id] != null) ToTerminal(room, card, main = alone)
        }, content = {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                // Whole, however long it is.
                Text(visibleText(room.host.profile.name) + " · " + visibleText(abbreviate(trust.folder)), Modifier.testTag("trust-place"), color = ink.text, style = Type.second)
                val from = when {
                    trust.address.isNotEmpty() -> t(R.string.start_from, visibleText(trust.address))
                    trust.made || room.items.any { it.made?.folder == trust.folder } -> t(R.string.turn_where_made)
                    else -> null
                }
                if (from != null) Text(from, Modifier.testTag("trust-from"), color = ink.muted, style = Type.second)
            }
            card.json.optString("why").takeIf { it.isNotEmpty() }?.let { Text(said(it), color = ink.muted, style = Type.second) }
            if (trust.lacks.isNotEmpty() && room.brings.reaches(trust)) Copies(room.brings, card.id, trust)
        })
}

/** What stayed behind on the other computer, each file with its tick, which is off: one by its name, several counted first, and by their paths once that is pressed. */
@Composable
private fun Copies(brings: ChatBrings, card: String, trust: ChatTrust) {
    val turkish = LocalConfiguration.current.locales[0].language == "tr"
    val there = BranchWords.its(visibleText(trust.from), turkish)
    // The folder as well: that and the name are all a person has to tell by what comes.
    val folder = visibleText(abbreviate(trust.root))
    val one = trust.lacks.singleOrNull()
    if (one != null) return Copy(brings, card, one.path, t(R.string.trust_copy, visibleText(one.path), folder, there))
    var open by remember(card) { mutableStateOf(false) }
    val said = folded(open)
    Column(Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { open = !open }.semantics { stateDescription = said }.testTag("trust-copies").heightIn(min = Measure.target),
            Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            Text(t(if (open) R.string.trust_copies else R.string.trust_copies_asked, trust.lacks.size, folder, there), Modifier.weight(1f, fill = false), color = ink.text, style = Type.row)
            Glyph(G.ChevronDown, Modifier.rotate(if (open) 180f else 0f), tint = ink.muted, size = 14.dp.grown())
        }
        if (open) for (file in trust.lacks) Copy(brings, card, file.path, visibleText(file.path))
    }
}

@Composable
private fun Copy(brings: ChatBrings, card: String, path: String, words: String) {
    val on = brings.ticks(card, path)
    Row(Modifier.fillMaxWidth().toggleable(on, role = Role.Checkbox) { brings.tick(card, path, it) }.testTag("trust-copy-$path").heightIn(min = Measure.target).padding(vertical = 6.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        TickRound(if (on) Tick.On else Tick.Off)
        Text(words, Modifier.weight(1f), color = ink.text, style = Type.row)
    }
}

/** Brings into the folder of a conversation what a project on another computer has beside its commits, once somebody said so on this phone: over the phone's own lines to both of them, from
 * the one into the other, one file after another. This phone keeps none of it. */
internal class ChatBrings(private val line: ChatLine, private val scope: CoroutineScope, private val near: (computer: String) -> (suspend (root: String, path: String) -> ByteArray)?) {
    /** What is ticked, by the question it is ticked under: the next one begins without. */
    private val ticked = mutableStateMapOf<String, Set<String>>()
    /** The files somebody said yes to here, by their paths: no other is ever read, whatever the conversation says it wants. Another device that shows it brings nothing. */
    private var asked = emptySet<String>()
    /** Something was wanted since. */
    private var wanted = false
    /** Where from, as the question said. */
    private var trust: ChatTrust? = null
    /** What was handed over, or cannot be had. */
    private val handed = HashSet<String>()
    private var job: Job? = null

    /** Whether this phone has a line to the computer that these files are on. */
    fun reaches(trust: ChatTrust) = near(trust.from) != null

    fun ticks(card: String, path: String) = path in ticked[card].orEmpty()
    fun tick(card: String, path: String, on: Boolean) { ticked[card] = ticked[card].orEmpty().let { if (on) it + path else it - path } }

    /** What is ticked under [card], in the order it names them. */
    fun chosen(card: String, trust: ChatTrust): List<String> = trust.lacks.map { it.path }.filter { ticks(card, it) }

    /** Yes was said to [files] of what [trust] offers. */
    fun begins(trust: ChatTrust, files: Collection<String>) {
        asked = files.toSet()
        wanted = false
        this.trust = trust
    }

    /** Try Again was pressed under a [note] of what was not copied: it is said to those of the offered files that this names, wherever they were ticked. */
    fun again(note: String) {
        val trust = trust ?: line.items.lastOrNull { it.trust?.lacks?.isNotEmpty() == true }?.trust ?: return
        begins(trust, trust.lacks.map { it.path }.filter { path -> Regex("(?<!\\S)" + Regex.escape(path) + "(?![^\\s,:;])").containsMatchIn(note) })
    }

    /** The conversation told of itself: what it still wants is read and handed over. */
    fun told() {
        val wants = line.state?.wants.orEmpty()
        handed.retainAll(wants.toSet())
        if (asked.isEmpty()) return
        if (wants.isEmpty()) {
            if (wanted) asked = emptySet()
            return
        }
        wanted = true
        val from = trust
        if (from == null || !line.ready || job?.isActive == true) return
        job = scope.launch {
            while (true) {
                val path = line.state?.wants?.firstOrNull { it in asked && it !in handed } ?: break
                handed += path
                try { hand(path, from) }
                catch (cancelled: CancellationException) { throw cancelled }
                // Another one brought it meanwhile, or nobody waits for it any more.
                catch (_: ChatRefusal) {}
                catch (_: Exception) {
                    // Once the conversation is there again, and wants it still.
                    handed -= path
                    break
                }
            }
        }
    }

    /** What is said of one that does not come is read by everybody the conversation has, in the words of its program. */
    private suspend fun hand(path: String, from: ChatTrust) {
        val read = near(from.from) ?: return line.bring(path, failed = "${from.from} is not connected").let {}
        val bytes = try { read(from.root, path) }
        catch (cancelled: CancellationException) { throw cancelled }
        catch (error: LinkException) { return line.bring(path, failed = error.remoteWords() ?: "${from.from} did not send it").let {} }
        line.bring(path, bytes)
    }

    companion object {
        /** The choice under a file that was not copied, by which whoever presses it brings it once more. */
        const val AGAIN = "copy-again"
    }
}
