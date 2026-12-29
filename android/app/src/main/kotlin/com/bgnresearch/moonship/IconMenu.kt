package com.bgnresearch.moonship

import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.drawable.Icon
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import kotlinx.coroutines.delay

/** What a press on the app's icon in the home screen leads to: new work, or a conversation. */
internal sealed interface IconLead {
    data object NewWork : IconLead
    /** [chat] is what the conversation is known by: a Terminal's number may be another one's by then. */
    data class Talk(val computer: String, val terminal: Int, val chat: String, /** What was written for it outside of the app and did not go: it is in its field then. */ val words: String = "",
        /** Where nobody told what the conversation is known by: the computer as it was started when the Terminal had this number. */ val keeper: String = "") : IconLead
    /** What another app shared, or was put together there: a person says where it goes, unless [to] is a conversation they chose in the system's own sheet. */
    data class Shared(val what: SharedIn, val to: Talk? = null) : IconLead
    /** A link that fills in the page of new work. */
    data class Link(val address: String) : IconLead
}

/** One that the icon's menu can name. */
internal data class IconTalk(val lead: IconLead.Talk, val title: String, val wrote: Long)

/** The last ones a person wrote in, the newest first. */
internal fun iconTalks(all: List<IconTalk>) = all.filter { it.title.isNotBlank() }.sortedByDescending { it.wrote }.take(3)

internal const val SHARE_TARGET = "com.bgnresearch.moonship.SHARE"
private const val NEW = "com.bgnresearch.moonship.NEW_WORK"
private const val TALK = "com.bgnresearch.moonship.CONVERSATION"

internal fun Intent.iconLead(): IconLead? = when (action) {
    NEW -> IconLead.NewWork
    TALK -> getStringExtra("computer")?.let { computer -> getIntExtra("terminal", 0).takeIf { it > 0 }?.let { IconLead.Talk(computer, it, getStringExtra("chat").orEmpty(), getStringExtra("words").orEmpty(), getStringExtra("keeper").orEmpty()) } }
    Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE -> SharedIn.of(this)?.let { IconLead.Shared(it, getStringExtra(Intent.EXTRA_SHORTCUT_ID)?.let(::talkOf)) }
    Intent.ACTION_VIEW -> dataString?.takeIf(NewLink::isOne)?.let(IconLead::Link)
    else -> null
}

/** The way into the one window of the app, wherever it is: a second one would connect to every computer once more. */
internal fun Context.into(action: String): Intent = Intent(this, MainActivity::class.java).setAction(action)
    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)

internal fun Context.newWorkIntent() = into(NEW)
internal fun Context.talkIntent(talk: IconLead.Talk): Intent = into(TALK).putExtra("computer", talk.computer).putExtra("terminal", talk.terminal).putExtra("chat", talk.chat)
    .apply {
        if (talk.words.isNotEmpty()) putExtra("words", talk.words)
        if (talk.keeper.isNotEmpty()) putExtra("keeper", talk.keeper)
    }

/** A shortcut of a conversation is called so that the system's sheet, which hands over nothing but this, leads there. */
internal fun shortcutOf(talk: IconLead.Talk) = "talk-${talk.computer}-${talk.terminal}-${talk.chat}"
internal fun talkOf(shortcut: String): IconLead.Talk? {
    val rest = shortcut.removePrefix("talk-").takeIf { it != shortcut && it.length > 37 } ?: return null
    val number = rest.substring(37).substringBefore('-')
    return IconLead.Talk(rest.take(36), number.toIntOrNull() ?: return null, rest.substring(37 + number.length).removePrefix("-"))
}

/** The icon's menu as things stand while the app is left. Where the app is locked no conversation is named outside of it. */
internal fun Fleet.tellsIcon(context: Context) {
    val manager = context.getSystemService(ShortcutManager::class.java) ?: return
    fun named(id: String, name: String, icon: Int, intent: Intent, rank: Int, talks: Boolean = false) =
        ShortcutInfo.Builder(context, id).setShortLabel(name.take(40)).setLongLabel(name.take(80)).setIcon(Icon.createWithResource(context, icon)).setIntent(intent).setRank(rank)
            .apply {
                // The system's sheet offers it for what another app shares, which goes into its field.
                if (talks) setCategories(setOf(SHARE_TARGET)).apply { if (Build.VERSION.SDK_INT >= 29) setLongLived(true) }
            }.build()
    val talks = if (settings.locked) emptyList() else iconTalks(saved.flatMap { host ->
        val wrote = host.board.marks?.wrote?.terminals.orEmpty()
        host.sessions.values.mapNotNull { session ->
            val chat = host.sidebar.chats[session.id] ?: host.sidebar.talks[session.id] ?: return@mapNotNull null
            IconTalk(IconLead.Talk(host.id, session.id, chat), visibleText(session.tabTitle), wrote[session.id]?.wrote ?: 0)
        }
    })
    // A launcher may refuse them, or take only so many in a while: the icon keeps those it has then.
    try {
        // None were known yet: what stands there from before still leads.
        if (talks.isEmpty() && !settings.locked && saved.isNotEmpty() && saved.none { it.interactive }) return
        manager.dynamicShortcuts = listOf(named("new", context.getString(R.string.shortcut_new), R.mipmap.ic_launcher, context.newWorkIntent(), 0)) + talks.mapIndexed { at, talk ->
            named(shortcutOf(talk.lead), talk.title, R.mipmap.ic_launcher, context.talkIntent(talk.lead), at + 1, talks = true)
        }
    } catch (_: IllegalArgumentException) {} catch (_: IllegalStateException) {}
}

/** Goes where the icon's menu was pressed for, once the app is open and that computer has told what it has. */
@Composable
internal fun LeadsFromIcon(fleet: Fleet) {
    LinkOverWords(fleet)
    val lead = fleet.fromIcon ?: return
    val locked = fleet.locked
    LaunchedEffect(lead, locked) {
        if (locked) return@LaunchedEffect
        when (lead) {
            IconLead.NewWork -> fleet.newWork()
            is IconLead.Link -> fleet.opensLink(lead.address)
            is IconLead.Shared -> if (lead.to == null) fleet.open(ShareInSheet(fleet, lead.what)) else fleet.gives(lead.what, lead.to)
            is IconLead.Talk -> if (lead.words.isNotEmpty()) fleet.gives(SharedIn(lead.words), lead) else fleet.saved.firstOrNull { it.id == lead.computer }?.let { host ->
                fleet.show(host)
                val spot = fleet.spot
                var left = 100
                while (left-- > 0 && fleet.spot == spot) {
                    if (lead.terminal in host.sessions && host.interactive) {
                        val chat = host.sidebar.chats[lead.terminal] ?: host.sidebar.talks[lead.terminal]
                        if (if (lead.chat.isEmpty()) lead.keeper == host.profile.keeper else chat == lead.chat) host.select(lead.terminal) else host.notice = R.string.kin_gone
                        break
                    }
                    delay(200)
                }
            }
        }
        fleet.fromIcon = null
    }
}
