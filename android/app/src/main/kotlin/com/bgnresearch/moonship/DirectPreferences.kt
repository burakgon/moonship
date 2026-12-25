package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.validAddress
import java.text.DateFormat
import java.util.Date
import kotlin.math.roundToLong

internal fun Profile.withTransport(mode: Route, preferred: String): Profile? {
    val access = access ?: return null
    if (!canEnroll && mode != Route.Direct || mode != Route.SSH && !access.ticket.valid) return null
    val entered = if (mode == Route.SSH) access.address else preferred.trim()
    if (entered.isNotEmpty() && !validAddress(entered)) return null
    val address = entered.removeSurrounding("[", "]")
    return copy(direct = access.copy(address = address), route = mode).takeIf { it.valid }
}

internal class DirectPreferences(val host: Computer) : TaskPanel(), PrivatePanel {
    val original = host.profile
    val access = checkNotNull(original.access)
    var mode by mutableStateOf(if (original.canEnroll) original.route else Route.Direct)
        private set
    var preferred by mutableStateOf(access.address)
        private set
    var measurement by mutableStateOf<Pair<String, Double>?>(null)
        private set
    val candidate get() = original.withTransport(mode, preferred)
    val available get() = original.sameConfiguration(host.profile) && !host.background && !host.revoking
    val activePorts get() = mode == Route.Direct && host.browser.ports.any { !it.direct }
    val unchanged get() = host.interactive && original.route == mode &&
        access.address == candidate?.access?.address && if (mode == Route.SSH) host.link?.login != null else host.link?.direct != null

    fun edit(mode: Route = this.mode, address: String = preferred) {
        if (busy) return
        this.mode = mode
        preferred = address
        problem = null
        measurement = null
    }

    private fun current(fleet: Fleet, reviewed: Profile): Boolean =
        fleet.panel === this && !fleet.locked && fleet.lookup(host.id) === host && available && candidate == reviewed

    fun check(fleet: Fleet, reviewed: Profile) {
        if (!current(fleet, reviewed) || reviewed.route == Route.SSH) return
        measurement = null
        run {
            val result = firstRoute(reviewed.directAddresses, 65, stopOnRejection = true) { address ->
                val endpoint = Direct(address, access.ticket)
                ServiceSnapshot(endpoint.ping(), endpoint)
            }
            if (!current(fleet, reviewed)) throw LinkException(Failure.Conflict)
            measurement = result.path.host to result.value
        }
    }

    fun apply(fleet: Fleet, reviewed: Profile) {
        if (!current(fleet, reviewed) || busy || unchanged || activePorts) return
        if (mode == Route.SSH && !host.hasLogin) {
            fleet.open(SignIn(reviewed.keepActivity(host.profile), host))
            return
        }
        run(onError = {
            problem = if (it.failure() == Failure.Conflict) R.string.direct_changed else it.failure().message()
        }) {
            host.applyTransport(original, mode, preferred) { current(fleet, reviewed) }
            fleet.show(host)
        }
    }

    override fun hide() {
        cancelTask()
        measurement = null
    }
}

@Composable
private fun Route.title() = t(when (this) {
    Route.Automatic -> R.string.route_auto
    Route.Direct -> R.string.route_direct
    Route.SSH -> R.string.route_ssh
})

@Composable
internal fun DirectSummary(fleet: Fleet, host: Computer) {
    val profile = host.profile
    val access = profile.access ?: return
    val title = if (!access.ticket.valid) t(R.string.direct_expired)
        else if (profile.canEnroll) profile.route.title() else t(R.string.route_direct)
    Detail("Moonship Direct", Modifier.testTag("manage-route"), icon = G.Radio,
        subtitle = title + " · " + t(R.string.direct_checks), enabled = !host.revoking,
    ) { if (host.profile.access === access) fleet.open(DirectPreferences(host)) }
}

@Composable
internal fun DirectSettings(fleet: Fleet, form: DirectPreferences) {
    val host = form.host
    val original = form.original
    val access = form.access
    val local = localNetwork()
    val next = form.candidate
    val valid = form.available
    val expired = !access.ticket.valid
    Page("Moonship Direct", fleet::back, original.name, max = 560.dp) {
        Group {
            val path = host.link
            Detail(host.status(), subtitle = path?.takeIf { it.through == null }?.let { "${it.carrier} · ${it.host}" } ?: original.endpoint.account,
                icon = G.Laptop, tone = host.indicator())
            Rule()
            val expires = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(access.ticket.expires * 1_000))
            Detail(t(if (expired) R.string.direct_expired else R.string.direct_paired),
                subtitle = t(R.string.direct_expires, expires), icon = G.ShieldCheck, tone = if (expired) ink.warning else ink.tint)
        }
        if (expired) {
            Action(t(R.string.pair_scan), Modifier.testTag("direct-renew"), G.ScanQrCode) {
                fleet.open(Pairing(scanner = true))
            }
        }
        if (original.canEnroll) {
            Section(t(R.string.connection_route))
            Group {
                for (mode in Route.entries) {
                    if (mode != Route.Automatic) Rule()
                    val note = when (mode) {
                        Route.Automatic -> R.string.route_auto_hint
                        Route.Direct -> R.string.direct_only_note
                        Route.SSH -> R.string.direct_ssh_note
                    }
                    Detail(mode.title(), Modifier.testTag("direct-mode-${mode.name}"),
                        subtitle = t(note), enabled = valid && !form.busy && (!expired || mode == Route.SSH), hint = false,
                        end = { if (mode == form.mode) Glyph(G.Check) },
                    ) { form.edit(mode = mode) }
                }
            }
        }
        if (form.mode != Route.SSH && !expired) {
            val invalid = form.preferred.isNotEmpty() && next == null
            Field(form.preferred, t(R.string.direct_address), Modifier.testTag("direct-address"), G.Network,
                keyboard = KeyboardType.Uri, enabled = valid && !form.busy, invalid = invalid,
            ) { form.edit(address = it) }
            CopyText(t(if (invalid) R.string.direct_address_error else R.string.direct_address_note))
            Action(t(R.string.direct_test), Modifier.testTag("direct-check"), G.Radio,
                secondary = true, enabled = valid && next != null && !form.busy,
            ) {
                if (next != null) {
                    if (next.directAddresses.any(::likelyLocal)) local { form.check(fleet, next) } else form.check(fleet, next)
                }
            }
            form.measurement?.let { (address, latency) ->
                CopyText(t(R.string.direct_response, address, t(R.string.time_ms, latency.roundToLong())),
                    Modifier.testTag("direct-result"), color = ink.tint)
            }
        }
        if (form.activePorts) {
            ErrorNote(t(R.string.direct_ports))
            Action(t(R.string.web_forwarding), Modifier.testTag("direct-ports"), G.Cable, secondary = true,
                enabled = valid && !form.busy) { fleet.open(BrowserPage(host)) }
        }
        if (!valid) ErrorNote(t(R.string.direct_changed))
        ErrorNote(form.problem?.let { t(it) })
        if (form.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (original.canEnroll || !expired) {
            Action(t(R.string.direct_apply), Modifier.testTag("direct-apply"), G.Check,
                enabled = valid && next != null && !form.activePorts && !form.unchanged && !form.busy && !host.connecting,
            ) {
                if (next != null) {
                    if (next.needsLan()) local { form.apply(fleet, next) } else form.apply(fleet, next)
                }
            }
        }
        CopyText(t(R.string.direct_apply_note))
    }
}
