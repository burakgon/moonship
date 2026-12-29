package com.bgnresearch.moonship

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Type

/** The rows of alerts by push on the page of alerts, with how they stand at each computer. A build that has no such alerts shows none of it. */
@Composable
internal fun PushedAlerts(fleet: Fleet) {
    val push = fleet.app.push
    if (!push.able) return
    Section(t(R.string.push_title))
    Group {
        Toggle(t(R.string.push_switch), push.on, Modifier.testTag("alerts-pushed"), subtitle = t(R.string.push_about), icon = G.Bell) { push.turn(it, fleet.saved.toList()) }
        if (push.on) for (host in fleet.saved) {
            if (!host.profile.isBridge) continue
            Rule()
            val stand = push.stands[host.id]
            val says = when {
                stand == null -> t(if (host.interactive) R.string.push_asking else R.string.push_later)
                stand.why != null -> fleet.app.engineWords(stand.why)
                stand.word != null -> t(stand.word)
                stand.test == "sending" -> t(R.string.push_sending)
                stand.since != null -> t(R.string.push_no_answer)
                stand.test != null -> t(when (stand.test) { "sent" -> R.string.push_test_sent; "slow down" -> R.string.push_test_slow; "none" -> R.string.push_no_answer; else -> R.string.push_ended })
                stand.quiet -> t(R.string.push_quiet)
                else -> t(R.string.push_on)
            }
            Toggle(visibleText(host.profile.name), stand?.on == true, Modifier.testTag("alerts-pushed-${host.id}"), subtitle = says, enabled = host.interactive) { push.turn(host, it) }
            if (stand?.on == true && host.interactive) {
                Rule()
                Detail(t(R.string.push_test), Modifier.testTag("alerts-test-${host.id}"), enabled = stand.test != "sending", hint = false) { push.tests(host) }
            }
        }
    }
    val lacks = if (push.lacks) R.string.push_no_google else if (push.silent) R.string.push_no_answer else null
    if (push.on && lacks != null) Text(t(lacks), color = ink.muted, style = Type.second, modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp).testTag("alerts-pushed-lacks"))
}
