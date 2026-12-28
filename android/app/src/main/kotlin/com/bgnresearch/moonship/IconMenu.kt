package com.bgnresearch.moonship

import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.drawable.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import kotlinx.coroutines.delay

/** What a press on the app's icon in the home screen leads to: new work, or a conversation. */
internal sealed interface IconLead {
    data object NewWork : IconLead
    /** [chat] is what the conversation is known by: a Terminal's number may be another one's by then. */
    data class Talk(val computer: String, val terminal: Int, val chat: String) : IconLead
}

/** One that the icon's menu can name. */
internal data class IconTalk(val lead: IconLead.Talk, val title: String, val wrote: Long)

/** The last ones a person wrote in, the newest first. */
internal fun iconTalks(all: List<IconTalk>) = all.filter { it.title.isNotBlank() }.sortedByDescending { it.wrote }.take(3)

private const val NEW = "com.bgnresearch.moonship.NEW_WORK"
private const val TALK = "com.bgnresearch.moonship.CONVERSATION"

internal fun Intent.iconLead(): IconLead? = when (action) {
    NEW -> IconLead.NewWork
    TALK -> getStringExtra("computer")?.let { computer -> getIntExtra("terminal", 0).takeIf { it > 0 }?.let { IconLead.Talk(computer, it, getStringExtra("chat").orEmpty()) } }
    else -> null
}

/** The icon's menu as things stand while the app is left. Where the app is locked no conversation is named outside of it. */
internal fun Fleet.tellsIcon(context: Context) {
    val manager = context.getSystemService(ShortcutManager::class.java) ?: return
    fun intent(action: String) = Intent(context, MainActivity::class.java).setAction(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    fun named(id: String, name: String, icon: Int, intent: Intent, rank: Int) =
        ShortcutInfo.Builder(context, id).setShortLabel(name.take(40)).setLongLabel(name.take(80)).setIcon(Icon.createWithResource(context, icon)).setIntent(intent).setRank(rank).build()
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
        manager.dynamicShortcuts = listOf(named("new", context.getString(R.string.shortcut_new), R.mipmap.ic_launcher, intent(NEW), 0)) + talks.mapIndexed { at, talk ->
            named("talk-${talk.lead.computer}-${talk.lead.terminal}", talk.title, R.mipmap.ic_launcher,
                intent(TALK).putExtra("computer", talk.lead.computer).putExtra("terminal", talk.lead.terminal).putExtra("chat", talk.lead.chat), at + 1)
        }
    } catch (_: IllegalArgumentException) {} catch (_: IllegalStateException) {}
}

/** Goes where the icon's menu was pressed for, once the app is open and that computer has told what it has. */
@Composable
internal fun LeadsFromIcon(fleet: Fleet) {
    val lead = fleet.fromIcon ?: return
    val locked = fleet.locked
    LaunchedEffect(lead, locked) {
        if (locked) return@LaunchedEffect
        when (lead) {
            IconLead.NewWork -> fleet.newWork()
            is IconLead.Talk -> fleet.saved.firstOrNull { it.id == lead.computer }?.let { host ->
                fleet.show(host)
                val spot = fleet.spot
                var left = 100
                while (left-- > 0 && fleet.spot == spot) {
                    if (lead.terminal in host.sessions && host.interactive) {
                        val chat = host.sidebar.chats[lead.terminal] ?: host.sidebar.talks[lead.terminal]
                        if (chat == lead.chat) host.select(lead.terminal) else host.notice = R.string.kin_gone
                        break
                    }
                    delay(200)
                }
            }
        }
        fleet.fromIcon = null
    }
}
