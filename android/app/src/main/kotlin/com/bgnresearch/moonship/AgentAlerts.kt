package com.bgnresearch.moonship

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationChannelGroup
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.PlanStop
import java.util.TimeZone
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The words of an alert, in the phone's language, whoever heard it, and what else waits ([more]). */
internal data class AlertWords(val title: String, val text: String, val more: String = "")

/** What the system shows of agents while the app is out of sight: that one waits, is done, failed or is stopped by its plan, each kind on a channel of its own. An alert of the same
 * conversation takes the place of the one before, however it came here. */
internal class AgentAlerts(private val app: MoonshipApp) {
    private val manager = app.getSystemService(NotificationManager::class.java)

    fun channel(kind: AlertKind) = "agents-${kind.word}"

    /** They stand in the system's settings from the first time a person opens the page of alerts. */
    fun channels() {
        manager.createNotificationChannelGroup(NotificationChannelGroup(GROUP, app.getString(R.string.alerts_group)))
        for ((kind, name) in NAMES) manager.createNotificationChannel(NotificationChannel(channel(kind), app.getString(name),
            if (kind == AlertKind.Done) NotificationManager.IMPORTANCE_DEFAULT else NotificationManager.IMPORTANCE_HIGH).apply { group = GROUP })
        manager.createNotificationChannel(NotificationChannel(WORK, app.getString(R.string.alerts_work), NotificationManager.IMPORTANCE_LOW).apply { group = GROUP; setShowBadge(false) })
        manager.createNotificationChannel(NotificationChannel(STANDING, app.getString(R.string.alerts_standing), NotificationManager.IMPORTANCE_MIN).apply { setShowBadge(false) })
    }

    /** The system shows them. */
    val allowed get() = manager.areNotificationsEnabled()
    fun off(kind: AlertKind) = manager.getNotificationChannel(channel(kind))?.importance == NotificationManager.IMPORTANCE_NONE

    private fun say(text: String) = app.engineWords(text)

    fun words(alert: AgentAlert): AlertWords {
        if (app.settings.locked) return AlertWords(app.getString(R.string.app_name), app.getString(NEUTRAL.getValue(alert.kind)))
        val facts = alert.facts
        val line = when (alert.kind) {
            AlertKind.Asks -> Tab.wanted(facts, ::say).ifEmpty { if (facts.openAsyncQuestions > 0) "" else visibleText(say(facts.message.summaryLine())) }.ifEmpty { app.getString(R.string.alert_asks) }
            AlertKind.Done -> visibleText(say(facts.message.summaryLine())).ifEmpty { app.getString(R.string.alert_done) }
            AlertKind.Failed -> visibleText(say(facts.message.summaryLine())).ifEmpty { app.getString(R.string.alert_failed) }
            AlertKind.Limit -> limit(alert.plan)
        }
        return AlertWords(visibleText(facts.label).take(120), line.take(600))
    }

    private fun limit(plan: PlanStop?): String {
        val until = plan?.until?.takeIf { it > System.currentTimeMillis() / 1000 } ?: return app.getString(R.string.alert_limit)
        val locale = app.resources.configuration.locales[0]
        return app.getString(R.string.alert_limit_until, ResetWords.at(until, System.currentTimeMillis(), TimeZone.getDefault(), locale, ending = false))
    }

    /** Shows [alert], with what can be done about it there: [deed]. */
    fun show(alert: AgentAlert, computer: String?, deed: AlertDeed) =
        post(alert.place.tag, alert.kind, words(alert), computer, IconLead.Talk(alert.place.computer, alert.place.terminal, alert.place.chat), alert.place, deed, silent = false)

    /** Shows what a computer sent by push. */
    fun pushed(tag: String, news: PushNews, kind: AlertKind, computer: String?, lead: IconLead.Talk, place: AlertPlace, deed: AlertDeed, quiet: Boolean) {
        val title = if (news.agent.isEmpty()) say(news.title) else app.getString(when (kind) {
            AlertKind.Asks -> if (news.why == "permission") R.string.push_approval else R.string.push_asks
            AlertKind.Done -> R.string.push_done
            AlertKind.Failed -> R.string.push_failed
            AlertKind.Limit -> R.string.push_limit
        }, news.agent)
        val more = if (news.more > 0) app.resources.getQuantityString(R.plurals.push_more, news.more, news.more) else ""
        post(tag, kind, AlertWords(visibleText(title), say(news.words).lines().joinToString("\n", transform = ::visibleText), more), listOfNotNull(computer, news.project.ifEmpty { null }, news.row.ifEmpty { null }).joinToString(" · ").ifEmpty { null }, lead, place, deed, silent = quiet)
    }

    /** Words of the app alone, with nothing in them of an agent, a computer or a project. */
    fun plain(tag: String, text: String, quiet: Boolean) {
        channels()
        manager.notify(tag, NOTE, Notification.Builder(app, channel(AlertKind.Asks)).setSmallIcon(R.drawable.moonship_mono).setContentTitle(app.getString(R.string.app_name)).setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text)).setAutoCancel(true).setContentIntent(starts()).hushed(quiet).build())
    }

    private fun starts() = PendingIntent.getActivity(app, 0, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE)

    /** It comes without a sound: the head of its group would ring, and there is none. */
    private fun Notification.Builder.hushed(quiet: Boolean) = apply { if (quiet) setGroup("quiet").setGroupAlertBehavior(Notification.GROUP_ALERT_SUMMARY) }

    private fun post(tag: String, kind: AlertKind, said: AlertWords, beside: String?, lead: IconLead.Talk, place: AlertPlace, deed: AlertDeed, silent: Boolean) {
        channels()
        val locked = app.settings.locked
        val opens = if (lead.terminal > 0) opens(lead, tag) else starts()
        val decide = (deed as? AlertDeed.Decide)?.takeIf { !locked }
        fun withMore(text: String) = if (said.more.isEmpty()) text else "$text\n${said.more}"
        val built = Notification.Builder(app, channel(kind)).setSmallIcon(R.drawable.moonship_mono).setContentTitle(said.title).setContentText(withMore(decide?.line(app.engineWords()) ?: said.text))
            .setContentIntent(opens).setAutoCancel(true).setCategory(if (kind == AlertKind.Done) Notification.CATEGORY_STATUS else Notification.CATEGORY_MESSAGE)
            .setWhen(System.currentTimeMillis()).setShowWhen(true).setVisibility(Notification.VISIBILITY_PRIVATE).hushed(silent)
            .setPublicVersion(Notification.Builder(app, channel(kind)).setSmallIcon(R.drawable.moonship_mono).setContentTitle(app.getString(R.string.app_name))
                .setContentText(app.getString(NEUTRAL.getValue(kind))).build())
        if (beside != null && !locked) built.setSubText(visibleText(beside))
        built.setStyle(Notification.BigTextStyle().bigText(withMore(decide?.whole(app.engineWords()) ?: said.text)))
        if (!locked && place.chat.isNotEmpty()) when (deed) {
            is AlertDeed.Decide -> {
                built.addAction(action(say(deed.yesName), acts(place, "yes") { putExtra(ASK, deed.ask).putExtra(CHOICE, deed.yes).putExtra(WORDS, deed.shown) }))
                built.addAction(action(say(deed.noName), acts(place, "no") { putExtra(ASK, deed.ask).putExtra(CHOICE, deed.no).putExtra(WORDS, deed.shown) }))
            }
            AlertDeed.Reply -> built.addAction(action(app.getString(R.string.alert_reply), acts(place, "reply", fills = true) { putExtra(KEY, UUID.randomUUID().toString()) },
                RemoteInput.Builder(REPLY).setLabel(app.getString(R.string.alert_reply_to, said.title.take(40))).build()))
            AlertDeed.Open -> Unit
        }
        built.addAction(action(app.getString(R.string.alert_open), opens))
        manager.notify(tag, NOTE, built.build())
    }

    fun take(tag: String) = manager.cancel(tag, NOTE)

    /** All of them go: the app is in front, where the list and the bell have them. */
    fun clear() {
        for (one in try { manager.activeNotifications } catch (_: RuntimeException) { return }) if (one.id == NOTE && one.tag != null) manager.cancel(one.tag, one.id)
    }

    /** What became of what was pressed in an alert; it goes by itself where it went well. */
    fun told(place: AlertPlace, title: String, text: String, well: Boolean, words: String = "") {
        val lead = IconLead.Talk(place.computer, place.terminal, place.chat, words)
        manager.notify(place.tag, NOTE, Notification.Builder(app, channel(AlertKind.Asks)).setSmallIcon(R.drawable.moonship_mono).setContentTitle(title).setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(if (words.isEmpty()) text else "$text\n$words")).setOnlyAlertOnce(true).setAutoCancel(true).setVisibility(Notification.VISIBILITY_PRIVATE)
            .setContentIntent(opens(lead, place.tag + words.hashCode())).apply { if (well) setTimeoutAfter(4_000) }.build())
    }

    private fun opens(lead: IconLead.Talk, tag: String): PendingIntent =
        PendingIntent.getActivity(app, 0, app.talkIntent(lead).setData(Uri.fromParts("moonship-alert", tag, null)), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    /** What fills in words must be open to them; the rest of it nobody can change. */
    private fun acts(place: AlertPlace, what: String, fills: Boolean = false, more: Intent.() -> Intent): PendingIntent =
        PendingIntent.getBroadcast(app, 0, Intent(app, AlertDeedReceiver::class.java).setAction(what).setData(Uri.fromParts("moonship-alert", place.tag + "/" + what, null))
            .putExtra("computer", place.computer).putExtra("terminal", place.terminal).putExtra("chat", place.chat).more(),
            PendingIntent.FLAG_UPDATE_CURRENT or if (!fills) PendingIntent.FLAG_IMMUTABLE else if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)

    private fun action(name: String, leads: PendingIntent, input: RemoteInput? = null) = Notification.Action.Builder(Icon.createWithResource(app, R.drawable.moonship_mono), name, leads)
        .apply {
            if (input != null) addRemoteInput(input).setAllowGeneratedReplies(false)
            // On a locked phone its own unlock comes first.
            if (Build.VERSION.SDK_INT >= 31) setAuthenticationRequired(true)
        }.build()

    companion object {
        const val GROUP = "agents"
        const val WORK = "agents-work"
        const val STANDING = "away"
        const val NOTE = 7
        const val ASK = "ask"
        const val CHOICE = "choice"
        const val WORDS = "shown"
        const val KEY = "key"
        const val REPLY = "reply"
        val NAMES = listOf(AlertKind.Asks to R.string.alerts_asks, AlertKind.Done to R.string.alerts_done, AlertKind.Failed to R.string.alerts_failed, AlertKind.Limit to R.string.alerts_limit)
        val NEUTRAL = mapOf(AlertKind.Asks to R.string.alert_neutral_asks, AlertKind.Done to R.string.alert_neutral_done, AlertKind.Failed to R.string.alert_neutral_failed, AlertKind.Limit to R.string.alert_neutral_limit)
    }
}

/** The engine's fixed words as this phone says them, for what is told outside of the app's pages; null where it says them as they are. */
internal fun Context.engineWords(): EngineWords? = EngineWords.of(this, resources.configuration.locales[0].language)
internal fun Context.engineWords(text: String): String = if (text.isEmpty()) text else engineWords()?.say(text) ?: text

/** A button of an alert was pressed, or words were written there. */
class AlertDeedReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as MoonshipApp
        val place = AlertPlace(intent.getStringExtra("computer") ?: return, intent.getIntExtra("terminal", 0), intent.getStringExtra("chat") ?: return)
        // Older systems do not ask for the unlock themselves.
        if (Build.VERSION.SDK_INT < 31 && context.getSystemService(KeyguardManager::class.java)?.isDeviceLocked == true)
            return app.alerts.told(place, app.getString(R.string.app_name), app.getString(R.string.alert_unlock), well = false)
        val ends = goAsync()
        CoroutineScope(kotlinx.coroutines.Dispatchers.Main.immediate).launch {
            // The system gives a receiver ten seconds; what takes longer goes on as long as the app is let.
            try { withTimeoutOrNull(9_000) { app.lookouts.does(place, intent).join() } } finally { ends.finish() }
        }
    }
}
