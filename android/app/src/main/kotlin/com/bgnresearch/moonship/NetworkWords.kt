package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.NetworkAsk

/** What is said of "this phone", as a tablet says it of itself. */
@Composable
@StringRes
internal fun here(@StringRes phone: Int, @StringRes tablet: Int): Int =
    if ((LocalContext.current.applicationContext as? MoonshipApp)?.phone?.kind == DeviceKind.Tablet) tablet else phone

/** "studio", "studio and pc", "studio, mac-mini and pc". */
@Composable
internal fun inWords(names: List<String>): String =
    if (names.size < 2) names.firstOrNull().orEmpty() else t(R.string.net_and, names.dropLast(1).joinToString(", "), names.last())

/** What a device is drawn as. */
internal val DeviceKind.sign: G get() = when (this) {
    DeviceKind.Laptop -> G.Laptop
    DeviceKind.Desktop -> G.Monitor
    DeviceKind.Server -> G.Server
    DeviceKind.Phone -> G.Smartphone
    DeviceKind.Fold -> G.Columns2
    DeviceKind.Tablet -> G.Tablet
}

/** What a computer is. Until one has said so its name may tell. */
internal val Profile.device: DeviceKind get() = kind ?: if (listOf("book", "laptop").any { name.contains(it, ignoreCase = true) }) DeviceKind.Laptop else DeviceKind.Desktop

/** The way a computer is reached over another one. */
@Composable
internal fun Computer.through(): String? = hop?.let { t(R.string.net_through, visibleText(it.profile.name)) }

/** It is reached over another computer and is a Mac, whose screens this phone would see if it reached it directly: they do not go through another one. */
internal val Computer.hidesScreens: Boolean get() {
    val between = hop?.takeIf { !profile.own || link?.through != null } ?: return false
    val row = between.neighbours.answer?.known?.computers?.firstOrNull { row -> profile.through.any { it.leads(between.id, row.name) } }
    return row?.system?.startsWith("macOS") == true
}

/** What tells two computers of one name apart: the account and address of one that is reached by itself, and else the way there. */
@Composable
internal fun Computer.where(): String = if (profile.own) profile.endpoint.account else through().orEmpty()

/** That this computer does not answer, under its name, for those that are reached through it: it is said here, once, and not of each of them. */
@Composable
internal fun Fleet.behind(host: Computer): String? {
    val waiting = if (host.silent) network.waiting(host) else emptyList()
    return when (waiting.size) {
        0 -> null
        1 -> t(R.string.net_silent_one, visibleText(waiting.single().profile.name))
        else -> t(R.string.net_silent_more, waiting.size)
    }
}

/** What an agent asks for, in as many sentences as it has parts. This phone is "this phone" on itself, another one goes by its name; and several computers have sentences of
 * their own, for some languages say it with other words. */
@Composable
internal fun NetworkAsk.sentences(): List<String> {
    val adds = adds.map(::visibleText)
    val leaves = leaves.map(::visibleText)
    fun several(names: List<String>) = arrayOf(names.dropLast(1).joinToString(", "), names.last())
    return listOfNotNull(
        when {
            all && adds.isEmpty() -> say(R.string.net_ask_all, R.string.net_ask_all_tablet, R.string.net_ask_all_other)
            all -> say(R.string.net_ask_named, R.string.net_ask_named_tablet, R.string.net_ask_named_other, inWords(adds))
            adds.isEmpty() -> null
            adds.size == 1 -> say(R.string.net_ask_add, R.string.net_ask_add_tablet, R.string.net_ask_add_other, adds.single())
            else -> say(R.string.net_ask_add_more, R.string.net_ask_add_more_tablet, R.string.net_ask_add_more_other, *several(adds))
        },
        when (leaves.size) {
            0 -> null
            1 -> say(R.string.net_ask_leave, R.string.net_ask_leave_tablet, R.string.net_ask_leave_other, leaves.single())
            else -> say(R.string.net_ask_leave_more, R.string.net_ask_leave_more_tablet, R.string.net_ask_leave_more_other, *several(leaves))
        },
    )
}

@Composable
private fun NetworkAsk.say(@StringRes phone: Int, @StringRes tablet: Int, @StringRes other: Int, vararg computers: String): String =
    if (you) t(here(phone, tablet), *computers) else t(other, visibleText(this.phone), *computers)
