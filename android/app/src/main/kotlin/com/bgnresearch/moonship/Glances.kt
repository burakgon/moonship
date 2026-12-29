package com.bgnresearch.moonship

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.text.format.DateFormat
import android.view.View
import android.widget.RemoteViews
import java.io.File
import java.util.Date
import java.util.TimeZone
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** A conversation as a widget says it. */
internal data class GlanceTalk(val computer: String, val terminal: Int, val chat: String, val title: String, val state: String, val at: Long)

/** What is left of one window of a plan. */
internal data class GlancePlan(val name: String, val window: String, val left: Int, val resets: Long, val read: Long)

/** What the widgets of the home screen show, as it was true when the app or a service of its own knew it last, with that time. While the app is locked no name is kept here. */
internal data class Glance(val talks: List<GlanceTalk> = emptyList(), val plans: List<GlancePlan> = emptyList(), /** When each computer was heard last, in ms. */ val heard: Map<String, Long> = emptyMap()) {
    /** As old as the oldest part of it. */
    val at get() = heard.values.minOrNull() ?: 0L

    fun of(state: String) = talks.filter { it.state == state }

    /** The rows a widget with room for [most] has: those that wait first, then those at work, then those that are done. */
    fun rows(most: Int): List<GlanceTalk> = ORDER.flatMap { state -> of(state).sortedByDescending { it.at } }.take(most)

    /** The same with what one [computer] says now in the place of what it said before. */
    fun with(computer: String, talks: List<GlanceTalk>, at: Long) = copy(talks = this.talks.filter { it.computer != computer } + talks, heard = heard + (computer to at))
    fun only(computers: Set<String>) = copy(talks = talks.filter { it.computer in computers }, heard = heard.filterKeys { it in computers })

    fun json(): String = JSONObject().put("talks", JSONArray(talks.map { JSONArray(listOf(it.computer, it.terminal, it.chat, it.title, it.state, it.at)) }))
        .put("plans", JSONArray(plans.map { JSONArray(listOf(it.name, it.window, it.left, it.resets, it.read)) })).put("heard", JSONObject(heard as Map<*, *>)).toString()

    companion object {
        const val WAITS = "waits"
        const val WORKS = "works"
        const val DONE = "done"
        val ORDER = listOf(WAITS, WORKS, DONE)

        fun of(text: String): Glance = try {
            val json = JSONObject(text)
            fun rows(name: String) = json.optJSONArray(name).let { all -> (0 until (all?.length() ?: 0)).mapNotNull { all?.optJSONArray(it) } }
            val heard = json.optJSONObject("heard") ?: JSONObject()
            Glance(rows("talks").map { GlanceTalk(it.getString(0), it.getInt(1), it.getString(2), it.getString(3), it.getString(4), it.getLong(5)) },
                rows("plans").map { GlancePlan(it.getString(0), it.getString(1), it.getInt(2), it.getLong(3), it.getLong(4)) }, heard.keys().asSequence().associateWith { heard.getLong(it) })
        } catch (_: JSONException) { Glance() }

        /** Which of the three it is; none for one that rests. */
        fun state(kind: AlertKind?, status: String, unseen: Boolean): String? = when {
            kind == AlertKind.Done -> DONE.takeIf { unseen }
            kind != null -> WAITS
            status == "working" -> WORKS
            else -> null
        }
    }
}

/** Keeps the [Glance] and has the widgets drawn anew. Nothing is kept as long as nobody put one on their home screen. */
internal class Glances(private val app: MoonshipApp) {
    private val file = File(app.noBackupFilesDir, "glance.json")
    private val manager = AppWidgetManager.getInstance(app)
    private var last = ""

    private fun ids(of: Class<*>) = try { manager?.getAppWidgetIds(ComponentName(app, of)) } catch (_: RuntimeException) { null } ?: IntArray(0)
    private val wanted get() = ids(TalksWidget::class.java).isNotEmpty() || ids(PlansWidget::class.java).isNotEmpty()

    fun read(): Glance = try { Glance.of(file.readText()) } catch (_: java.io.IOException) { Glance() }

    private fun keep(glance: Glance) {
        val computers = app.profiles.value?.map { it.id }?.toSet() ?: return
        val next = glance.only(computers).let { if (app.settings.locked) it.copy(talks = it.talks.map { talk -> talk.copy(title = "", chat = "") }) else it }
        // The time alone draws nothing anew but once a minute.
        val text = next.copy(heard = next.heard.mapValues { it.value / 60_000 * 60_000 }).json()
        if (text == last) return
        last = text
        try { file.writeText(text) } catch (_: java.io.IOException) { return }
        draw()
    }

    /** What the app itself knows, as it is left. */
    fun seen(computers: List<Computer>) {
        if (!wanted) return
        var glance = read()
        val now = System.currentTimeMillis()
        for (host in computers) {
            if (!host.profile.isBridge || !host.online) continue
            glance = glance.with(host.id, host.sessions.values.mapNotNull { session ->
                val facts = host.facts[session.id] ?: return@mapNotNull null
                val state = Glance.state(AlertKind.of(facts, host.sidebar.list?.plans?.get(facts.id)), facts.status, facts.id in host.sidebar.unseen) ?: return@mapNotNull null
                if (!Tab.isAgent(facts) || facts.id in host.sidebar.parents) return@mapNotNull null
                GlanceTalk(host.id, facts.id, host.sidebar.chats[facts.id] ?: host.sidebar.talks[facts.id].orEmpty(), visibleText(session.tabTitle), state, host.sidebar.since[facts.id] ?: 0)
            }, now)
        }
        val words: Words = { id, values -> if (values.isEmpty()) app.getString(id) else app.getString(id, *values) }
        val plans = computers.filter { it.online }.flatMap { host ->
            UsageList.shown(host.agentProfiles.orEmpty(), host.plans).flatMap { profile ->
                val reading = host.plans[profile.usageOf] ?: return@flatMap emptyList()
                // Times of another computer's clock are said by this phone's.
                reading.ordered.take(2).map { GlancePlan(profile.title, PlanWords.name(it, words), it.left, it.resets?.let { at -> at - host.clockAhead } ?: 0, reading.read?.let { at -> at - host.clockAhead } ?: now / 1000) }
            }
        }.distinctBy { it.name to it.window }
        keep(if (plans.isEmpty()) glance else glance.copy(plans = plans))
    }

    /** What is heard while the app is out of sight. */
    fun heard(all: Collection<Lookout>) {
        if (!wanted) return
        var glance = read()
        for (one in all) {
            if (one.last == 0L) continue
            val list = one.hearing.sidebar
            glance = if (!one.heard) glance.copy(heard = glance.heard + (one.id to one.last)) else glance.with(one.id, one.hearing.facts.values.mapNotNull { facts ->
                val state = Glance.state(AlertKind.of(facts, list.list?.plans?.get(facts.id)), facts.status, facts.id in list.unseen) ?: return@mapNotNull null
                if (!Tab.isAgent(facts) || facts.id in list.parents) return@mapNotNull null
                GlanceTalk(one.id, facts.id, list.chats[facts.id] ?: list.talks[facts.id].orEmpty(), visibleText(facts.label), state, list.since[facts.id] ?: 0)
            }, one.last)
        }
        keep(glance)
    }

    fun draw() {
        for (id in ids(TalksWidget::class.java)) manager?.updateAppWidget(id, talks(manager.getAppWidgetOptions(id)))
        for (id in ids(PlansWidget::class.java)) manager?.updateAppWidget(id, plans(manager.getAppWidgetOptions(id)))
    }

    private fun high(options: Bundle?) = options?.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT)?.takeIf { it > 0 } ?: 120

    private fun shell(title: Int, at: Long): RemoteViews = RemoteViews(app.packageName, R.layout.widget).apply {
        setTextViewText(R.id.widget_title, app.getString(title))
        setTextViewText(R.id.widget_time, if (at <= 0) "" else app.getString(R.string.as_of, moment(at)))
        removeAllViews(R.id.widget_rows)
        setOnClickPendingIntent(R.id.widget, PendingIntent.getActivity(app, 2, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE))
    }

    /** The hour, and the day where that is not today. */
    private fun moment(at: Long): String {
        val time = DateFormat.getTimeFormat(app).format(Date(at))
        return if (android.text.format.DateUtils.isToday(at)) time else DateFormat.getDateFormat(app).format(Date(at)) + " " + time
    }

    private fun row(title: String, end: String, ink: Int = R.color.widget_muted) = RemoteViews(app.packageName, R.layout.widget_row).apply {
        setTextViewText(R.id.widget_name, title)
        setTextViewText(R.id.widget_end, end)
        setTextColor(R.id.widget_end, app.getColor(ink))
    }

    private fun plain(words: Int) = RemoteViews(app.packageName, R.layout.widget_line).apply { setTextViewText(R.id.widget_line, app.getString(words)) }

    fun talks(options: Bundle?): RemoteViews {
        val glance = read()
        val out = shell(R.string.widget_talks, glance.at)
        val room = ((high(options) - 44) / 30).coerceIn(1, 12)
        fun word(state: String) = when (state) { Glance.WAITS -> R.string.widget_waits; Glance.WORKS -> R.string.widget_works; else -> R.string.widget_done }
        fun ink(state: String) = if (state == Glance.WAITS) R.color.widget_asks else R.color.widget_muted
        if (app.settings.locked) {
            for (state in Glance.ORDER.take(room)) out.addView(R.id.widget_rows, row(app.getString(word(state)), glance.of(state).size.toString(), ink(state)))
            if (room > 3) out.addView(R.id.widget_rows, plain(R.string.widget_locked))
            return out
        }
        val rows = glance.rows(room)
        if (rows.isEmpty()) out.addView(R.id.widget_rows, plain(if (glance.at == 0L) R.string.widget_open else R.string.widget_none))
        for (talk in rows) out.addView(R.id.widget_rows, row(talk.title, app.getString(word(talk.state)), ink(talk.state)).apply {
            if (talk.chat.isNotEmpty()) setOnClickPendingIntent(R.id.widget_row, PendingIntent.getActivity(app, 0,
                app.talkIntent(IconLead.Talk(talk.computer, talk.terminal, talk.chat)).setData(Uri.fromParts("moonship-widget", talk.computer + "/" + talk.terminal, null)), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
        })
        return out
    }

    fun plans(options: Bundle?): RemoteViews {
        val glance = read()
        val out = shell(R.string.widget_plans, (glance.plans.minOfOrNull { it.read } ?: 0) * 1000)
        val room = ((high(options) - 44) / 40).coerceIn(1, 10)
        if (glance.plans.isEmpty()) out.addView(R.id.widget_rows, plain(R.string.widget_open))
        val now = System.currentTimeMillis()
        for (plan in glance.plans.take(room)) out.addView(R.id.widget_rows, RemoteViews(app.packageName, R.layout.widget_plan).apply {
            val locale = app.resources.configuration.locales[0]
            // What began anew since it was read has more left than this knows.
            val anew = plan.resets in 1..now / 1000
            setTextViewText(R.id.widget_name, plan.name + " · " + plan.window)
            setTextViewText(R.id.widget_end, if (anew) app.getString(R.string.widget_renewed) else if (plan.resets > 0) app.getString(R.string.widget_left_until, plan.left, ResetWords.at(plan.resets, now, TimeZone.getDefault(), locale, ending = false)) else app.getString(R.string.widget_left, plan.left))
            setProgressBar(R.id.widget_bar, 100, if (anew) 0 else plan.left, false)
            setViewVisibility(R.id.widget_bar, if (anew) View.INVISIBLE else View.VISIBLE)
        })
        return out
    }
}

/** The conversations that wait, are at work or are done. */
class TalksWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = (context.applicationContext as MoonshipApp).glances.draw()
    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle?) = (context.applicationContext as MoonshipApp).glances.draw()
}

/** What the plans have left. */
class PlansWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = (context.applicationContext as MoonshipApp).glances.draw()
    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle?) = (context.applicationContext as MoonshipApp).glances.draw()
}
