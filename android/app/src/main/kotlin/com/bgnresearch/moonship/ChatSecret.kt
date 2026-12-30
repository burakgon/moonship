package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.platform.LocalAutofillManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import org.json.JSONObject

/** One of the keys a card asks for. */
internal data class KeyField(val id: String, val name: String,
    /** Nobody is to read it; a user's name is none. */
    val secret: Boolean, val needed: Boolean) {
    constructor(json: JSONObject) : this(json.optString("id"), visible(json.optString("name").trim(), breaks = false).ifEmpty { visible(json.optString("id"), breaks = false) },
        json.optBoolean("secret"), json.optBoolean("needed"))
}

/** What is typed for the keys of a card, as long as that asks. It is in no draft, and nothing that is written down says it. */
@Stable
internal class KeyFill(ask: ChatAsk.Secret) {
    private val fields = ask.fields
    private val words = fields.associate { it.id to TextFieldState() }
    fun words(field: KeyField): TextFieldState = words.getValue(field.id)
    private fun of(field: KeyField) = words(field).text.trim()

    val typed: Boolean get() = fields.any { of(it).isNotEmpty() }
    /** All that has to be given is there. */
    val whole: Boolean get() = typed && fields.all { !it.needed || of(it).isNotEmpty() }
    fun given(): Map<String, String> = fields.mapNotNull { field -> of(field).toString().ifEmpty { null }?.let { field.id to it } }.toMap()

    /** The field that a pasted key called [name] goes to: the one of that name, or the first that waits for one. */
    fun takes(name: String): KeyField? = fields.filter { it.secret && of(it).isEmpty() }.let { waits -> waits.firstOrNull { it.id == name } ?: waits.firstOrNull() }
    fun put(field: KeyField, value: String) = words(field).setTextAndPlaceCursorAtEnd(value)

    @OptIn(ExperimentalFoundationApi::class)
    fun clear() = words.values.forEach {
        it.clearText()
        it.undoState.clearHistory()
    }

    override fun toString() = "KeyFill(${fields.joinToString { it.id }})"
}

/** Keys the agent asks for. What is typed here goes once to its computer, into a file for its commands, and stands nowhere else: in no message, draft or picture. The phone's own keeper
 * of passwords can fill it in, and is not asked to keep it. The code of the agent's own sign-in (0.57) goes to that, and into no file. */
@Composable
internal fun SecretCard(room: ChatRoom, ask: ChatAsk.Secret, folded: Boolean, keys: CardKeys, modifier: Modifier, unfold: () -> Unit) {
    val asks = room.asks
    val card = ask.item
    val ready = settled(room, card)
    val fleet = LocalFleet.current
    val context = LocalContext.current
    val keeper = LocalAutofillManager.current
    val fill = remember(card.id) { asks.keys(ask) }
    val page = remember(card.id, ask.site?.url) { ask.site?.let { PressedLink(room.host, it.url) } }
    val taken = page?.taken()
    val away = card.id in asks.answering
    fun press(does: () -> Unit) { if (ready && asks.takesPress) does() }
    val save = { press {
        keeper?.cancel()
        asks.give(ask)
    } }
    // Of a sign-in the program words them, and no agent.
    val title = if (ask.signs) said(ask.title) else ask.title
    Keyed(keys, CardKeys.Does(command = save.takeIf { !folded && fill.whole }))
    AskPlane(Status.Question, headOf(asker(room), title, folded), modifier, if (folded) "card-folded" else "secret-${card.id}", trailing = cardOf(room, card), folded = folded, unfold = unfold,
        spoken = t(R.string.card_asks_what, asker(room), title), answers = {
            Refused(asks.notTaken[card.id], card.id)
            AnswerPair(t(if (ask.signs) R.string.cancel else R.string.form_decline), t(if (ask.signs) R.string.session_sign_in else R.string.save), { press {
                keeper?.cancel()
                asks.answer(card, ChatAsk.DECLINE)
            } }, save, plainEnabled = ready, mainEnabled = ready && fill.whole, busy = away, plainTag = "secret-decline", mainTag = "secret-save")
        }, content = {
            if (ask.title.length > LONG_TITLE) NameText(ask.title)
            if (ask.why.isNotEmpty()) NameText(if (ask.signs) saidSentences(ask.why) else ask.why, Modifier.testTag("secret-why"), style = Type.body)
            if (ask.site != null) WordButton(t(R.string.secret_open, ask.site.authority.removePrefix("www.")), "secret-link", arrow = true) { page?.openHere(fleet, context, taken) {} }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for (field in ask.fields) {
                    val hint = t(if (ask.signs) R.string.signs_hint else if (field.secret) R.string.secret_hint else R.string.secret_plain_hint)
                    val named = if (ask.fields.size == 1) hint else if (field.needed) field.name else t(R.string.secret_optional, field.name)
                    val at = Modifier.testTag("secret-field-${field.id}")
                    if (field.secret) Secret(fill.words(field), named, at.semantics { contentType = ContentType.Password }, enabled = !away)
                    else PlainField(fill.words(field), named, if (ask.signs) at else at.semantics { contentType = ContentType.Username }, enabled = !away)
                }
            }
            val computer = visibleText(room.host.profile.name)
            NameText(if (ask.signs) t(R.string.signs_goes_to, asker(room), computer) else t(R.string.secret_kept_there, computer), color = ink.muted, style = Type.second)
        })
}

/** A word that belongs to a key and is none, as a user's name: it can be read, and the keyboard is asked not to mend it. */
@Composable
private fun PlainField(state: TextFieldState, label: String, modifier: Modifier, enabled: Boolean) =
    OutlinedTextField(state, modifier.fillMaxWidth(), enabled = enabled, label = { Text(label) }, lineLimits = TextFieldLineLimits.SingleLine, shape = RoundedCornerShape(15.dp), colors = fieldColors(),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false))

/** What became of a card of keys, as its first words and what they are about. */
internal data class KeptWord(val words: Int, val names: List<String>)

internal fun keptWord(item: ChatItem): KeptWord {
    val given = (item.json.optJSONObject("answer")?.optJSONArray("secret")).let { all -> if (all == null) emptySet() else (0 until all.length()).map(all::optString).toSet() }
    val names = item.objects("fields").map(::KeyField).filter { it.id in given }.map { it.name }.ifEmpty { listOf(visible(item.title.trim(), breaks = false)) }
    return when {
        item.state == "gone" -> KeptWord(R.string.secret_gone, names)
        given.isEmpty() -> KeptWord(R.string.secret_declined, names)
        else -> KeptWord(R.string.secret_kept, names)
    }
}

/** The line that stays of it: the names of the keys, and never one of them. */
@Composable
internal fun KeptRow(room: ChatRoom, item: ChatItem) {
    val by = item.json.optJSONObject("answer")?.optString("by").orEmpty()
    val word = remember(item) { keptWord(item) }
    val names = word.names.let { if (it.size < 2) it.firstOrNull().orEmpty() else t(R.string.secret_and, it.dropLast(1).joinToString(", "), it.last()) }
    WorkRow(Modifier.fillMaxWidth().testTag("answered-${item.id}"), {
        val sign = answeredSign(item)
        if (sign != null) Glyph(sign, tint = ink.muted, size = Work.mark.grown()) else StatusGlyph(Status.Done, size = Work.mark.grown(), silent = true)
    }, null, null) {
        WorkWords(t(word.words, names), "", Modifier.weight(1f), near = true) {
            if (by.isNotEmpty()) Text("· ${if (by == room.by) t(R.string.chat_you, deviceKind()) else by}", color = ink.muted, style = Type.row, maxLines = 1)
        }
    }
}
