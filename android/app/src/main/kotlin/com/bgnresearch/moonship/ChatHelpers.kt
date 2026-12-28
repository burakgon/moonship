package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import org.json.JSONObject

/** A type of sub-agent: what it is for, and the file that says it. */
internal data class SubAgentType(val name: String, val about: String, val path: String, val shown: String, val place: Place, val model: String?, val tools: String?,
    /** Where it leads, for a link out of the folder it stands in; empty for one that leads nowhere. */
    val link: String?) {
    enum class Place(@param:StringRes val words: Int) { Project(R.string.helpers_project), Yours(R.string.helpers_yours), Own(R.string.helpers_own) }

    /** Only a file of its own opens from here: no link out of its folder, and nothing that the agent has built in. */
    val opens: Boolean get() = link == null && path.startsWith("/")

    companion object {
        fun all(told: JSONObject): List<SubAgentType> = told.optJSONArray("agents").objects(300).mapNotNull { type ->
            val name = type.text("name", 200).ifBlank { return@mapNotNull null }
            SubAgentType(name, type.text("about", 2_000).trim(), type.text("path"), type.text("shown"), when (type.text("kind")) {
                "project" -> Place.Project
                "user" -> Place.Yours
                else -> Place.Own
            }, type.text("model", 200).ifBlank { null }, type.text("tools", 1_000).ifBlank { null }, type.opt("link") as? String)
        }
    }
}

/** What an agent tells of the types it may start here, beside the types themselves. */
internal class SubAgentTypes(told: JSONObject, folder: String) {
    val all = SubAgentType.all(told)
    /** It does not say which sub-agents work now. */
    val untold = told.opt("untold") == true
    /** Whether one can be made from here. */
    val new = told.opt("new") != false
    /** Why none can, where that is told. */
    val why = told.text("why", 1_000).takeIf { !new }?.ifBlank { null }
    /** Where a new one goes, from the conversation's [folder] on. */
    val where = told.text("folder").let { whole -> if (folder.isNotEmpty()) whole.removePrefix(folder.trimEnd('/') + "/") else whole }
}

/** The field's words with a sub-agent's type named before them ([begin]), to be told what it shall do. */
internal fun usedIn(begin: String, written: String): String = begin.trimEnd() + " " + written.trimStart()

/** The sub-agents of a conversation: the [helpers] at work, each with what it does and its stop, those that [ended] beside them, and the types the agent may hand work to here, the project's, the person's and
 * its own. A type is a file, which opens over this; a new one is made in the project, where it is known where one goes. */
@Composable
internal fun AboutAgents(fleet: Fleet, session: Session, room: ChatRoom, helpers: List<ChatItem>, ended: List<ChatItem>, leave: (() -> Unit)?, back: () -> Unit) {
    val told = room.tells.types
    val shows = prefs.chatSteps
    LaunchedEffect(room) { told.read() }
    val last = told.last
    val folder = room.hello?.folder.orEmpty()
    val types = remember(last, folder) { last?.let { SubAgentTypes(it, folder) } }
    val resources = LocalResources.current
    val use: (SubAgentType) -> Unit = { type ->
        room.writing.write(usedIn(resources.getString(R.string.helpers_use_words, type.name), room.writing.draft))
        room.writing.call()
        back()
        leave?.invoke()
    }
    val show: (ChatItem) -> Unit = { item ->
        back()
        leave?.invoke()
        room.show(item, shows)
    }
    Column(Modifier.fillMaxSize().tagged("panel-agents")) {
        PageHead(t(R.string.helpers_title), back = back, tag = "about-inside")
        AboutBody(fleet, room, helperRows(room, helpers, ended, told, types, { fleet.open(FileBrowser.of(room.host, session, it.path)) }, use, show), "about-agents-rows", leave == null, told)
    }
}

@Composable
private fun helperRows(room: ChatRoom, helpers: List<ChatItem>, ended: List<ChatItem>, told: Told, types: SubAgentTypes?, open: (SubAgentType) -> Unit, use: (SubAgentType) -> Unit, show: (ChatItem) -> Unit): List<AboutRow> {
    val waiting = remember(room.items) { thatAsk(room.items) }
    val name = room.agentName()
    return buildList {
        fun row(key: String, content: @Composable () -> Unit) { add(AboutRow(key, content)) }
        if (helpers.isNotEmpty()) {
            row("now") { AboutTitle(t(R.string.helpers_now), "agents-now") }
            goingRows(room, helpers, ended, waiting, show = show)
        } else if (types?.untold == true) row("untold") { Quiet(t(R.string.helpers_untold, name), "agents-untold") }
        row("types") { AboutTitle(t(R.string.helpers_types)) }
        when {
            types != null -> {
                if (types.all.isEmpty()) row("none") { Quiet(t(R.string.helpers_none), "agents-none") }
                for (place in SubAgentType.Place.entries) {
                    val here = types.all.filter { it.place == place }
                    if (here.isNotEmpty()) row("at-$place") {
                        NameText(t(place.words), Modifier.semantics { heading() }.padding(horizontal = Measure.margin).padding(top = 14.dp, bottom = 2.dp), style = Type.second.copy(fontWeight = FontWeight.Medium))
                    }
                    here.forEachIndexed { at, type -> row("type-$place-$at") { TypeRow(room, type, { open(type) }) { use(type) } } }
                }
                if (types.new) {
                    row("new") { NewType(room, types.where) }
                    row("make") {
                        val silent = t(R.string.about_unanswered, name)
                        WordRow(t(R.string.helpers_new), "agents-new", room.there, busy = room.tells.making) { room.tells.make(silent) }
                    }
                } else if (types.why != null) row("why") { Quiet(saidSentences(types.why), "agents-why") }
            }
            told.failed -> row("silent") {
                RuledRow {
                    WordsAndEnd(Type.body, Modifier.weight(1f), end = { WordAction(t(R.string.kit_try_again), "agents-again") { told.read() } }) {
                        NameText(unanswered(room, told), Modifier.tagged("agents-silent"), color = ink.danger, style = Type.body)
                    }
                }
            }
            else -> row("asking") {
                RuledRow(sign = { TurningRing(size = 18.dp.grown(), tint = ink.muted) }) { NameText(t(R.string.helpers_asking, name), Modifier.weight(1f), color = ink.muted, style = Type.body) }
            }
        }
    }
}

/** A line that only says something. */
@Composable
private fun Quiet(words: String, tag: String) =
    NameText(words, Modifier.padding(horizontal = Measure.margin, vertical = 10.dp).tagged(tag), color = ink.muted, style = Type.body)

/** What a new one is, and what became of the last. */
@Composable
private fun NewType(room: ChatRoom, where: String) = Column(Modifier.padding(horizontal = Measure.margin).padding(top = 22.dp, bottom = 4.dp), Arrangement.spacedBy(Measure.gap)) {
    val tells = room.tells
    val made = tells.made
    tells.unmade?.let { NameText(saidSentences(it), Modifier.tagged("agents-refused"), color = ink.danger, style = Type.body) }
        ?: made?.let { NameText(t(R.string.helpers_made, visibleText(it)), Modifier.tagged("agents-made"), style = Type.body) }
    if (where.isNotEmpty()) NameText(t(R.string.helpers_new_line, visibleText(where)), color = ink.muted, style = Type.second)
}

@Composable
private fun TypeRow(room: ChatRoom, type: SubAgentType, open: () -> Unit, use: () -> Unit) = RuledRow(Modifier.tagged("agent-${type.name}")) {
    val name = visibleText(type.name)
    Column(Modifier.weight(1f)) {
        WordsAndEnd(Type.body, gap = Measure.margin, end = {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                if (type.opens) WordAction(t(R.string.open), "agent-open-${type.name}", room.host.interactive && room.host.canUseFiles, name, open)
                WordAction(t(R.string.helpers_use), "agent-use-${type.name}", room.writes && !room.ended, name, use)
            }
        }) { NameText(name, style = Type.body.copy(fontWeight = FontWeight.Medium)) }
        if (type.shown.isNotEmpty()) NameText(visibleText(type.shown), color = ink.muted, style = Type.code)
        type.link?.let { NameText(if (it.isEmpty()) t(R.string.helpers_link_nowhere) else t(R.string.helpers_link, visibleText(it)), color = ink.muted, style = Type.second) }
        if (type.about.isNotEmpty()) NameText(visibleText(type.about), Modifier.padding(top = 2.dp), color = ink.muted, style = Type.second)
        val more = listOfNotNull(type.model?.let { t(R.string.helpers_model, visibleText(it)) }, type.tools?.let { t(R.string.helpers_tools, visibleText(it)) }).joinToString(" · ")
        if (more.isNotEmpty()) NameText(more, Modifier.padding(top = 2.dp), color = ink.muted, style = Type.second)
    }
}
