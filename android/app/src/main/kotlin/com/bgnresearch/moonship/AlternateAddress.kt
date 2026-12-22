package com.bgnresearch.moonship

import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.SSH
import com.bgnresearch.moonship.bridge.validAddress

internal val Profile.supportsAlternate get() = simpleRoute &&
    (endpoint.fingerprints.isNotEmpty() || access?.address == "")

internal class AlternateAddress(val host: Computer, initial: String = host.profile.alternate) : TaskPanel() {
    private val identity = AddressReview(host)
    val original = host.profile
    var field by mutableStateOf(initial)
    val address get() = field.trim().removeSurrounding("[", "]")
    val direct get() = original.route != Route.SSH && original.access?.address == ""
    val valid get() = original.supportsAlternate && validAddress(address) &&
        address.addressKey() != original.endpoint.host.addressKey() &&
        address.addressKey() != original.alternate.addressKey()

    /** An SSH probe never receives a password or private key. A Direct probe
     * authenticates the existing TLS pin and uses only the latency channel. */
    fun save(fleet: Fleet, reviewed: String) {
        if (reviewed != address || !valid) return
        run(onError = { error ->
            problem = when (error.failure()) {
                Failure.Identity, Failure.HostKey -> R.string.alternate_untrusted
                Failure.Conflict -> R.string.pair_saved_changed
                else -> error.failure().message()
            }
        }) {
            identity.check(fleet, this)
            if (direct) {
                Direct(reviewed, checkNotNull(original.access).ticket).ping()
            } else {
                val endpoint = original.endpoint.copy(host = reviewed)
                if (endpoint.fingerprints.isEmpty() || SSH.fingerprint(endpoint) !in endpoint.fingerprints)
                    throw LinkException(Failure.Identity)
            }
            identity.check(fleet, this)
            if (address != reviewed) throw LinkException(Failure.Conflict)
            host.change(host.profile.copy(alternate = reviewed))
            fleet.close(this)
        }
    }

    fun remove(fleet: Fleet) {
        if (busy || original.alternate.isEmpty()) return
        try {
            identity.check(fleet, this)
            host.change(host.profile.copy(alternate = ""))
            fleet.close(this)
        } catch (_: LinkException) {
            problem = R.string.pair_saved_changed
        }
    }
}

@Composable
internal fun AlternateAddressScreen(fleet: Fleet, form: AlternateAddress) {
    val local = localNetwork()
    var removing by remember(form) { mutableStateOf(false) }
    val original = form.original
    Page(t(R.string.address_alt), fleet::back, original.name, max = 540.dp) {
        Group {
            Detail(original.endpoint.account, subtitle = t(R.string.alternate_original), icon = G.Laptop)
            if (original.alternate.isNotEmpty()) {
                Rule()
                Detail(original.alternate, subtitle = t(R.string.address_alt), icon = G.Network)
            }
        }
        CopyText(t(R.string.alternate_explainer))
        Field(form.field, t(R.string.address_alt), Modifier.testTag("alternate-field"), G.Network,
            keyboard = KeyboardType.Uri, enabled = !form.busy,
        ) { form.field = it; form.problem = null }
        CopyText(t(if (form.direct) R.string.alternate_direct else R.string.alternate_ssh))
        ErrorNote(form.problem?.let { t(it) })
        Action(t(R.string.alternate_verify), Modifier.testTag("alternate-save"), G.ShieldCheck,
            enabled = form.valid, busy = form.busy,
        ) {
            val reviewed = form.address
            if (likelyLocal(reviewed)) local { form.save(fleet, reviewed) }
            else form.save(fleet, reviewed)
        }
        if (original.alternate.isNotEmpty()) {
            Action(t(R.string.alternate_remove), Modifier.testTag("alternate-remove"), G.Trash,
                enabled = !form.busy, secondary = true,
            ) { removing = true }
            if (removing) Confirm(t(R.string.alternate_remove), original.alternate, t(R.string.remove),
                { removing = false }, danger = true) {
                removing = false
                form.remove(fleet)
            }
        }
    }
}
