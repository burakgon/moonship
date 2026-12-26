package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.Tailnet
import com.bgnresearch.moonship.bridge.Tailnet.Stands

/** What a person has to do before the network lets this phone reach anything: nothing at all, most of the time. */
internal enum class TailnetNeed {
    /** Somebody who runs the network has to let it in. */
    Approval,
    /** A computer that may sign has to. */
    Signature,
    /** The sign-in has run out. */
    SignIn,
    /** It did not begin. */
    Again,
}

/** How this phone stands to the person's Tailscale network, as its pages say it: what the network tells of it, and what a person did here ([PhoneTailnet]). */
internal data class TailnetStand(
    val state: Tailnet.State = Tailnet.State(),
    val signingIn: Boolean = false,
    val paused: Boolean = false,
    @param:StringRes val broken: Int? = null,
    val leaving: Boolean = false,
) {
    val signedIn get() = state.signedIn
    val used get() = signedIn && !paused
    val on get() = state.stands == Stands.On

    val need: TailnetNeed? get() = when {
        !used || on -> null
        state.stands == Stands.Approval -> TailnetNeed.Approval
        state.stands == Stands.Locked -> TailnetNeed.Signature
        state.stands == Stands.Expired -> TailnetNeed.SignIn
        state.stands == Stands.Failed || broken != null -> TailnetNeed.Again
        else -> null
    }

    /** It waits for a person. */
    val asks get() = need != null && need != TailnetNeed.Again

    /** How it stands, beside its name. */
    @get:StringRes val words: Int get() = when {
        signingIn -> R.string.sign_in_waits
        !signedIn -> R.string.not_signed_in
        paused -> R.string.panel_off
        on -> R.string.panel_on
        else -> when (need) {
            TailnetNeed.Approval -> R.string.tailscale_waits_approval
            TailnetNeed.Signature -> R.string.tailscale_waits_signature
            TailnetNeed.SignIn -> R.string.tailscale_waits_sign_in
            TailnetNeed.Again -> R.string.not_connected
            null -> R.string.home_connecting
        }
    }

    /** What its button says: it opens the page that signs in. */
    @get:StringRes val signIn: Int get() = when {
        signingIn -> R.string.tailscale_signing_in
        need == TailnetNeed.SignIn -> R.string.tailscale_sign_in_again
        else -> R.string.tailscale_sign_in
    }

    /** Why it did not begin, in the phone's words; what the network's own library said to it stands in [Tailnet.State.why]. */
    @get:StringRes val trouble: Int? get() = broken ?: R.string.tailscale_unreached.takeIf { state.stands == Stands.Failed }
}

/** The computers to choose one from, those that are online first. While the phone is not in the network it knows of none. */
internal val Tailnet.State.choices: List<Tailnet.Machine> get() = if (stands == Stands.On) computers.sortedBy { !it.online } else emptyList()

/** By what a computer is reached: its name in the network stays where its address does not. */
internal val Tailnet.Machine.at: String get() = host.ifEmpty { address }

/** Whether one of these [addresses] leads to it. The network knows a computer by the first part of its name, too. */
internal fun Tailnet.Machine.isAt(addresses: List<String>): Boolean {
    val own = listOf(address, host, host.substringBefore('.')).filter(String::isNotEmpty).map { it.addressKey() }
    return addresses.any { it.addressKey() in own }
}

/** How a computer of the network stands in the list; [here]: it is on this phone. */
@StringRes internal fun Tailnet.Machine.words(here: Boolean): Int =
    if (here) R.string.tailscale_here else if (online) R.string.tailscale_online else R.string.tailscale_not_online
