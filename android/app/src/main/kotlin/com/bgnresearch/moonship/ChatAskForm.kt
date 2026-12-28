package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskDay
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.AskRow
import com.bgnresearch.moonship.kit.AskTime
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.CardNote
import com.bgnresearch.moonship.kit.ChoiceRow
import com.bgnresearch.moonship.kit.FieldRow
import com.bgnresearch.moonship.kit.MakeSheet
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.SheetCard
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.SwitchRow
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.tells
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

/** What a server of the agent's asks to know: a form, which opens in a sheet, or without a field a yes or no. */
@Composable
internal fun FormCard(room: ChatRoom, ask: ChatAsk.Form, folded: Boolean, keys: CardKeys, modifier: Modifier, unfold: () -> Unit) {
    val asks = room.asks
    val card = ask.item
    val ready = settled(room, card)
    val fills = ask.fields.isNotEmpty()
    fun press(does: () -> Unit) { if (ready && asks.takesPress) does() }
    val main = { press { if (fills) asks.fills = card.id else asks.send(asks.form ?: FormFill(ask)) } }
    Keyed(keys, CardKeys.Does(command = main.takeIf { !folded }))
    AskPlane(Status.Question, serverHead(ask.server, ask.title, folded), modifier, if (folded) "card-folded" else "form-${card.id}", trailing = cardOf(room, card), folded = folded, unfold = unfold,
        spoken = t(R.string.card_asks_what, ask.server.ifEmpty { asker(room) }, ask.title), answers = {
            Refused(asks.notTaken[card.id].takeIf { asks.fills != card.id }, card.id)
            AnswerPair(t(R.string.form_decline), t(if (fills) R.string.form_fill else R.string.form_accept), { press { asks.answer(card, ChatAsk.DECLINE) } }, main, plainEnabled = ready, mainEnabled = ready,
                plainTag = "form-decline", mainTag = "form-fill")
            ToTerminal(room, card, main = false)
        }, content = { ServerWords(ask.server, ask.title) })
}

/** The title of what a server asks: its own words, or where the head has no room for them who asks. */
@Composable
internal fun serverHead(server: String, title: String, folded: Boolean): String =
    if (title.isEmpty()) t(R.string.card_asks, server.ifEmpty { t(R.string.card_agent) }) else headOf(server.ifEmpty { t(R.string.card_agent) }, title, folded)

/** Whose it is, and its words where the head had no room for them. */
@Composable
internal fun ServerWords(server: String, title: String) {
    if (title.length > LONG_TITLE) NameText(title)
    else if (server.isNotEmpty()) Row(Modifier.fillMaxWidth().testTag("asks-server"), Arrangement.spacedBy(Measure.gap)) {
        AtFirstLine(Type.second) { Glyph(G.Plug, tint = ink.muted, size = 16.dp.grown()) }
        NameText(server, Modifier.weight(1f), ink.muted, Type.second)
    }
}

/** The form itself: a row for each field, as the app's own have them. What the server put in stands there, and all that is seen is what is sent. Closed, it keeps what was written. */
@Composable
internal fun FormSheet(room: ChatRoom, fill: FormFill) {
    val asks = room.asks
    val card = fill.ask.item
    val away = card.id in asks.answering
    // What is written outlives the app.
    LaunchedEffect(fill) {
        snapshotFlow { fill.json() }.collectLatest {
            delay(300)
            asks.keep(fill)
        }
    }
    MakeSheet(fill.ask.server.ifEmpty { t(R.string.card_agent) }, t(R.string.chat_send), { if (fill.ready()) asks.send(fill) }, { asks.fills = null }, tag = "form", ready = room.there, busy = away) {
        if (fill.ask.title.isNotEmpty()) NameText(fill.ask.title, Modifier.inPage().padding(horizontal = Measure.margin + Measure.inset).padding(top = Measure.gap))
        val refused = asks.notTaken[card.id]
        if (refused != null) CardNote(said(refused), Modifier.inPage().padding(horizontal = Measure.margin + Measure.inset).padding(top = Measure.gap).testTag("form-refused").tells(refused), ink.warning)
        SheetCard {
            for (field in fill.fields) row(field.id) {
                Column(Modifier.fillMaxWidth()) {
                    Field(fill, field, !away)
                    val wrong = if (fill.tried) fill.wrong(field)?.let { said(it) } else null
                    val under = Modifier.padding(start = Measure.inset, end = Measure.inset, bottom = 10.dp)
                    if (field.about != null) CardNote(field.about, under)
                    if (wrong != null) CardNote(wrong, under.testTag("form-wrong-${field.id}").tells(wrong), ink.danger)
                }
            }
        }
    }
}

@Composable
private fun Field(fill: FormFill, field: FormField, enabled: Boolean) {
    val none = t(if (field.needed) R.string.form_is_needed else R.string.form_is_optional)
    val clears = t(R.string.form_none)
    val picked = fill.picked(field)
    val tag = "form-${field.id}"
    when (field.of) {
        FormField.Of.Yes -> SwitchRow(field.name, picked.firstOrNull() == "true", tag = tag, enabled = enabled) { fill.pick(field, listOf("$it")) }
        FormField.Of.One -> ChoiceRow(field.name, field.choices.firstOrNull { it.first in picked }?.second ?: none, tag, enabled) {
            for ((id, name) in field.choices) item(name, tag = "$tag-$id", chosen = id in picked) { fill.pick(field, listOf(id)) }
            // What need not be answered can be left without an answer again.
            if (!field.needed && picked.isNotEmpty()) item(clears, tag = "$tag-none", chosen = false) { fill.pick(field, emptyList()) }
        }
        FormField.Of.Many -> Column(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
            NameText(field.name, Modifier.padding(horizontal = Measure.inset, vertical = 6.dp), style = Type.body)
            for ((id, name) in field.choices) {
                val on = id in picked
                Row(Modifier.fillMaxWidth().toggleable(on, enabled, Role.Checkbox) { fill.tick(field, id, it) }.testTag("$tag-$id").semantics(mergeDescendants = true) {}.heightIn(min = Measure.target)
                    .padding(horizontal = Measure.inset, vertical = 6.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                    TickRound(if (on) Tick.On else Tick.Off)
                    NameText(name, Modifier.weight(1f), style = Type.body)
                }
            }
        }
        FormField.Of.Date, FormField.Of.Time -> When(fill, field, picked.firstOrNull(), none, tag, enabled)
        else -> FieldRow(field.name, fill.words(field), none, tag, enabled, keyboard = when (field.of) {
            FormField.Of.Number -> KeyboardType.Decimal
            FormField.Of.Whole -> KeyboardType.Number
            FormField.Of.Email -> KeyboardType.Email
            FormField.Of.Address -> KeyboardType.Uri
            else -> KeyboardType.Text
        })
    }
}

/** A day, or a day and a time of it, by the system's own pickers. */
@Composable
private fun When(fill: FormFill, field: FormField, value: String?, none: String, tag: String, enabled: Boolean) {
    var asks by remember { mutableStateOf<Picks?>(null) }
    val timed = field.of == FormField.Of.Time
    val moment = if (timed) value?.let { FormFill.moment(it) } else null
    val day = if (timed) moment?.toLocalDate() else value?.let { FormFill.day(it) }
    val shown = day?.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(LocalConfiguration.current.locales[0]))
        ?.let { if (moment == null) it else "$it, %02d:%02d".format(moment.hour, moment.minute) } ?: value ?: none
    val (another, clears) = t(R.string.form_another) to t(R.string.form_none)
    val ask = { asks = Picks.Day }
    // One that need not be set can be left out again.
    if (field.needed || value == null) AskRow(field.name, shown, tag, enabled, ask)
    else ChoiceRow(field.name, shown, tag, enabled) {
        item(another, tag = "$tag-another", onClick = ask)
        item(clears, tag = "$tag-none") { fill.pick(field, emptyList()) }
    }
    when (val now = asks) {
        null -> {}
        Picks.Day -> AskDay(day, { asks = null }, tag) { if (timed) asks = Picks.Time(it) else fill.pick(field, listOf(it.toString())) }
        is Picks.Time -> AskTime(field.name, moment?.hour ?: 9, moment?.minute ?: 0, { asks = null }, "$tag-time") { hour, minute -> fill.pick(field, listOf(FormFill.told(now.day, hour, minute))) }
    }
}

/** What is asked for now: the day, and where the field wants a time as well, that of the day that was chosen. */
private sealed interface Picks {
    data object Day : Picks
    data class Time(val day: LocalDate) : Picks
}
