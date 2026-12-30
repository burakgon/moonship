package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd

/** It was tried and is not reached, and nothing waits for the person first. One that is only reached over another computer is not meant while that one is away: that one
 * says what is the matter. */
internal val Computer.unreached: Boolean get() = !online && failure != null && first === this && wayBack == WayBack.Connect

/** The way to the page that says why; where several of these [names] are not reached, first which. */
@Composable
internal fun WhyRow(names: List<String>, open: (Int) -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Detail(t(R.string.net_why), Modifier.testTag("computers-why"), icon = G.CircleQuestionMark, end = if (names.size < 2) null else ({
        Glyph(G.ChevronsUpDown, tint = ink.quiet, size = 17.dp)
        Menu(menu, { menu = false }) {
            names.forEachIndexed { at, name -> DropdownMenuItem({ NameText(name) }, { menu = false; open(at) }, Modifier.testTag("computers-why-$at")) }
        }
    })) { if (names.size < 2) open(0) else menu = true }
}

/** What something is, and at its end what it is now; under it where the two have no room beside each other. */
@Composable
internal fun Fact(title: String, value: String, modifier: Modifier = Modifier, icon: G? = null, onClick: (() -> Unit)? = null) =
    Row(modifier.fillMaxWidth().defaultMinSize(minHeight = 56.dp).then(if (onClick == null) Modifier else Modifier.clickable(role = Role.Button, onClick = onClick))
        .semantics(mergeDescendants = true) {}.padding(horizontal = 17.dp, vertical = 11.dp), verticalAlignment = Alignment.CenterVertically) {
        if (icon != null) {
            Glyph(icon, size = 22.dp)
            Spacer(Modifier.width(15.dp))
        }
        WordsAndEnd(Type.body, Modifier.weight(1f), gap = 12.dp, end = { NameText(value, color = ink.muted, style = Type.second) }) {
            NameText(title, style = Type.body.copy(fontWeight = FontWeight.Medium))
        }
    }

/** Why a computer is not reached: what was tried, what answered, and what to look at there. */
@Composable
internal fun Why(fleet: Fleet, host: Computer) {
    val p = host.profile
    val back = waysBack(fleet)
    // Where one is written, it alone is tried by the code.
    val coded = p.access != null && p.route != Route.SSH
    val signs = p.own && (p.endpoint.fingerprints.isNotEmpty() || p.login != null)
    val tried = buildList {
        if (!p.own) add(t(R.string.connection) to host.through().orEmpty())
        else {
            add(t(R.string.net_address) to p.endpoint.host + if (p.endpoint.port == 22 || p.endpoint.port == 0) "" else ":${p.endpoint.port}")
            add(t(R.string.connection) to if (p.isBridge) t(R.string.net_directly) else p.mode.label)
            p.access?.address?.takeIf { coded && it.isNotEmpty() }?.let { add(t(R.string.net_why_direct) to it) }
            if (p.alternate.isNotEmpty()) add(t(R.string.address_alt) to p.alternate)
            add(t(R.string.panel_account) to p.endpoint.user)
            if (coded) add(t(R.string.net_why_sign_in) to t(R.string.net_why_code))
        }
    }
    val look = buildList {
        add(t(if (p.isBridge) R.string.net_why_open else R.string.net_why_awake))
        if (!p.own) host.hop?.let { add(t(R.string.net_has_it, visibleText(it.profile.name))) }
        else {
            add(t(here(R.string.net_why_near, R.string.net_why_near_tablet)))
            if (p.isBridge && (p.access != null || p.link != null)) add(t(here(R.string.net_why_listed, R.string.net_why_listed_tablet)))
            if (signs) add(t(R.string.net_why_login))
        }
    }
    val failure = host.failure
    val said = host.refusal
    val answered = when {
        host.online -> t(R.string.connected)
        failure == Failure.Refused && said != null -> saidSentences(said)
        failure?.silent == true -> t(R.string.net_why_silent)
        failure != null -> t(failure.message())
        else -> host.status()
    }
    WhyView(visibleText(p.name), fleet::back, tried, answered, host.status().takeIf { host.connecting && failure != null }, look, {
        if (p.own && p.simpleRoute && host.unreached && failure?.silent == true)
            TailnetOffer(fleet, p.addresses + p.directAddresses, Modifier.padding(start = 17.dp, end = 17.dp, bottom = 14.dp))
    }, if (host.online) null else ({
        // While it is reached for again and again a press does so at once.
        if (host.connecting) host.start() else back(host)
    }))
}

/** The page as it is seen: what was [tried], what [answered] and what [goes] on, with [offer] where another way leads there, and what to [look] at. */
@Composable
internal fun WhyView(name: String, back: () -> Unit, tried: List<Pair<String, String>>, answered: String, goes: String?, look: List<String>,
    offer: @Composable () -> Unit = {}, again: (() -> Unit)?) =
    Page(t(R.string.net_why), back, name) {
        Section(t(R.string.net_why_tried))
        Group(Modifier.testTag("why-tried")) {
            tried.forEachIndexed { at, (what, value) ->
                if (at > 0) Rule(17.dp)
                Fact(what, value)
            }
        }
        Section(t(R.string.net_why_answered))
        Group(Modifier.testTag("why-answered")) {
            Detail(answered, subtitle = goes, hint = false)
            offer()
        }
        Section(t(R.string.net_why_look))
        Group(Modifier.testTag("why-look")) {
            look.forEachIndexed { at, point ->
                if (at > 0) Rule()
                Detail(point, icon = G.Circle, tone = ink.quiet, hint = false)
            }
        }
        if (again != null) Action(t(R.string.retry), Modifier.testTag("why-again"), G.RefreshCw, onClick = again)
    }
