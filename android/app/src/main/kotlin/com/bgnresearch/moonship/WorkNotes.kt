package com.bgnresearch.moonship

import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.graphics.drawable.Icon
import android.os.Build
import com.bgnresearch.moonship.bridge.Facts

/** The agents at work as one line of the system says them while the app is out of sight, on the lock screen too: what they do and since when. Where Android has live updates it is one. It
 * says when it was true last as soon as its computer is not heard any more, and goes by itself where nobody can say more. */
internal class WorkNotes(private val app: MoonshipApp) {
    private val manager = app.getSystemService(NotificationManager::class.java)

    /** What stands there: [since] in seconds, 0 where nobody told. */
    data class Said(val title: String, val text: String, val since: Long, val asks: Int, val old: Long?)

    fun show(all: Collection<Lookout>) {
        if (!app.settings.agentsAtWork) return clear()
        val working = all.flatMap { one -> one.hearing.working().map { one to it } }
        if (working.isEmpty()) return clear()
        val first = working.first()
        val said = said(working.map { (one, facts) -> Triple(facts, one.hearing.sidebar.since[facts.id] ?: 0L, one.last.takeIf { !one.heard }) }, all.sumOf { one -> one.hearing.facts.values.count { AlertKind.of(it, null) == AlertKind.Asks } })
        val chat = first.first.hearing.sidebar.run { chats[first.second.id] ?: talks[first.second.id].orEmpty() }
        val opens = if (working.size == 1 && chat.isNotEmpty()) app.talkIntent(IconLead.Talk(first.first.id, first.second.id, chat)) else app.packageManager.getLaunchIntentForPackage(app.packageName)
        val built = Notification.Builder(app, AgentAlerts.WORK).setSmallIcon(R.drawable.moonship_mono).setContentTitle(said.title).setContentText(said.text)
            .setContentIntent(PendingIntent.getActivity(app, 1, checkNotNull(opens), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            .setOngoing(true).setOnlyAlertOnce(true).setCategory(Notification.CATEGORY_PROGRESS).setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(Notification.Builder(app, AgentAlerts.WORK).setSmallIcon(R.drawable.moonship_mono).setContentTitle(app.getString(R.string.app_name)).setContentText(count(working.size)).build())
            // The next look renews it; where none comes nobody knows how it goes.
            .setTimeoutAfter(AwayReceiver.EVERY + 6 * 60_000)
        if (said.old == null && said.since > 0) built.setWhen(said.since * 1000).setShowWhen(true).setUsesChronometer(true) else built.setShowWhen(false)
        if (Build.VERSION.SDK_INT >= 36) {
            if (said.old == null) built.setStyle(Notification.ProgressStyle().setProgressIndeterminate(true).setProgressTrackerIcon(Icon.createWithResource(app, R.drawable.moonship_mono)))
            // Asks the system to have it stand where a call or a way home does; a person can refuse that in the system's settings.
            built.extras.putBoolean("android.requestPromotedOngoing", true)
        }
        manager.notify(NOTE, built.build())
    }

    fun said(working: List<Triple<Facts, Long, Long?>>, asks: Int): Said {
        val (facts, since, _) = working.first()
        val old = if (working.all { it.third != null }) working.maxOf { it.third!! } else null
        val more = if (asks > 0) app.resources.getQuantityString(R.plurals.work_asks, asks, asks) else null
        val time = old?.let { app.getString(R.string.as_of, android.text.format.DateFormat.getTimeFormat(app).format(java.util.Date(it))) }
        if (app.settings.locked) return Said(app.getString(R.string.app_name), listOfNotNull(count(working.size), more, time).joinToString(" · "), since, asks, old)
        val does = visibleText(app.engineWords(facts.message.summaryLine())).ifEmpty { app.getString(R.string.work_doing) }
        return if (working.size == 1) Said(visibleText(facts.label), listOfNotNull(more, does, time).joinToString(" · "), since, asks, old)
        else Said(count(working.size), listOfNotNull(more, working.take(4).joinToString(", ") { visibleText(it.first.label) }, time).joinToString(" · "), working.minOf { if (it.second > 0) it.second else Long.MAX_VALUE }.takeIf { it < Long.MAX_VALUE } ?: 0, asks, old)
    }

    private fun count(of: Int) = app.resources.getQuantityString(R.plurals.work_count, of, of)

    fun clear() = manager.cancel(NOTE)

    private companion object {
        const val NOTE = 3
    }
}
