package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.tells

/** A page that a server of the agent's asks to be opened, as to sign in to it: where it leads stands there before, the computer it is on by itself and in its plain form, for one that
 * only looks like another is told by that. It opens in the phone's own browser, which neither Moonship nor an agent reads, and Done says that it was. That of the agent's own sign-in
 * (0.57) has the code to type there in its place, which is copied as it opens: the agent says itself that it is through. */
@Composable
internal fun LinkCard(room: ChatRoom, ask: ChatAsk.Link, folded: Boolean, keys: CardKeys, modifier: Modifier, unfold: () -> Unit) {
    val asks = room.asks
    val card = ask.item
    val ready = settled(room, card)
    val fleet = LocalFleet.current
    val context = LocalContext.current
    val site = ask.site
    val page = remember(card.id, site?.url) { site?.let { PressedLink(room.host, it.url) } }
    val taken = page?.taken()
    val opened = asks.opened == card.id
    val types = ask.types
    fun press(does: () -> Unit) { if (ready && asks.takesPress) does() }
    fun open() = press {
        page?.openHere(fleet, context, taken) { asks.opened = card.id }
    }
    Keyed(keys, CardKeys.Does())
    if (types != null) {
        val title = t(R.string.signs_in_to, ask.server)
        return AskPlane(Status.Question, headOf(asker(room), title, folded), modifier, if (folded) "card-folded" else "link-${card.id}", trailing = cardOf(room, card), folded = folded, unfold = unfold,
            spoken = t(R.string.card_asks_what, asker(room), title), answers = {
                Refused(asks.notTaken[card.id], card.id)
                AnswerPair(t(R.string.cancel), t(if (opened) R.string.link_open_again else R.string.link_open_page), { press { asks.answer(card, ChatAsk.DECLINE) } }, {
                    if (ready && asks.takesPress) context.copy(types)
                    open()
                }, plainEnabled = ready, mainEnabled = ready && site != null, plainTag = "form-decline", mainTag = "link-open")
            }, content = {
                SelectionContainer { Text(types, Modifier.testTag("link-code"), style = Type.code.copy(fontSize = Type.title.fontSize, lineHeight = Type.title.lineHeight)) }
                NameText(t(R.string.signs_code), color = ink.muted, style = Type.second)
            })
    }
    AskPlane(Status.Question, serverHead(ask.server, ask.title, folded), modifier, if (folded) "card-folded" else "link-${card.id}", trailing = cardOf(room, card), folded = folded, unfold = unfold,
        spoken = t(R.string.card_asks_what, ask.server.ifEmpty { asker(room) }, ask.title), answers = {
            Refused(asks.notTaken[card.id], card.id)
            if (opened) t(R.string.link_opened).let { NameText(it, Modifier.testTag("link-opened").tells(it), ink.muted, Type.second) }
            when {
                site == null -> PlainAnswer(t(R.string.form_decline), tag = "form-decline", enabled = ready) { press { asks.answer(card, ChatAsk.DECLINE) } }
                else -> AnswerPair(t(R.string.form_decline), t(if (opened) R.string.kit_done else R.string.link_open_page), { press { asks.answer(card, ChatAsk.DECLINE) } },
                    { if (opened) press { asks.answer(card, ChatAsk.DONE) } else open() }, plainEnabled = ready, mainEnabled = ready, plainTag = "form-decline", mainTag = if (opened) "link-done" else "link-open")
            }
            if (opened) StandingAnswer(t(R.string.link_open_again), "link-again", ready, ::open)
            ToTerminal(room, card, main = false)
        }, content = {
            ServerWords(ask.server, ask.title)
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                if (site != null) NameText(site.authority, Modifier.testTag("link-host"), style = Type.heading)
                SelectionContainer { Text(site?.url ?: visible(ask.url.take(2_000), breaks = false), Modifier.testTag("link-whole"), color = ink.muted, style = Type.code) }
            }
        })
}
