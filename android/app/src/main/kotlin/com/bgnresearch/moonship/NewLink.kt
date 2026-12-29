package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.Type
import java.net.URLDecoder
import java.net.URLEncoder

/** A link that opens the page of new work with its fields filled in: `moonship://new?prompt=…&agent=…&model=…&project=…`. It fills in, and does nothing more: nothing is
 * started, sent, attached or fetched by it, and what a person chose before stays. */
internal data class NewLink(val words: String, val agent: String = "", val model: String = "", val project: String = "", /** So many letters that nobody sees were taken out of it. */ val hidden: Int = 0) {
    /** It is not opened, and why: a sentence of the app. */
    class Refused(val why: Int) : Exception()

    fun address(): String = "moonship://new?" + listOf("prompt" to words, "agent" to agent, "model" to model.takeIf { agent.isNotEmpty() }.orEmpty(), "project" to project)
        .filter { it.second.isNotEmpty() }.joinToString("&") { (name, value) -> name + "=" + URLEncoder.encode(value, "UTF-8").replace("+", "%20") }

    companion object {
        const val MOST = 8_000
        private val ONE = Regex("(?i)^moonship:(//)?new/?(\\?.*)?$", RegexOption.DOT_MATCHES_ALL)

        fun isOne(address: String) = ONE.matches(address.trim())

        fun read(address: String): NewLink {
            val query = address.trim().substringBefore('#').substringAfter('?', "")
            val told = HashMap<String, String>()
            for (part in query.split('&')) {
                val name = part.substringBefore('=')
                if (name in setOf("prompt", "agent", "model", "project") && name !in told) told[name] = try { URLDecoder.decode(part.substringAfter('=', ""), "UTF-8") } catch (_: IllegalArgumentException) { "" }
            }
            val raw = told["prompt"].orEmpty().replace("\r\n", "\n").replace('\r', '\n')
            if (raw.isBlank()) throw Refused(R.string.new_link_empty)
            if (raw.codePointCount(0, raw.length) > MOST) throw Refused(R.string.new_link_long)
            val hidden = HiddenCharacters.count(raw)
            val words = HiddenCharacters.removed(raw)
            if (words.isBlank()) throw Refused(R.string.new_link_hidden)
            fun name(key: String) = HiddenCharacters.removed(told[key].orEmpty()).trim().take(200)
            val agent = name("agent").lowercase()
            return NewLink(words, agent, if (agent.isEmpty()) "" else name("model"), name("project"), hidden)
        }
    }
}

/** What the page says over the field as long as the words of a link stand in it. */
internal data class FilledByLink(val hidden: Int, val project: String?, val agent: String?)

/** Opens [address] on the page of new work. Words that stand there are asked about first. */
internal fun Fleet.opensLink(address: String) {
    if (locked) return
    val link = try { NewLink.read(address) } catch (refused: NewLink.Refused) {
        notice = refused.why
        return
    }
    newWork(keyboard = false)
    val page = newWork ?: return
    if (page.draft.words.isNotBlank() && page.draft.words != link.words) linked = link else fillIn(link)
}

internal fun Fleet.fillIn(link: NewLink) {
    linked = null
    val page = newWork ?: return
    val draft = page.draft
    val hosts = listOfNotNull(draft.computer?.let(::lookup)) + saved
    val place = if (link.project.isEmpty()) null else hosts.distinct().firstNotNullOfOrNull { host ->
        host.projects.listing.primaries().firstOrNull { it.project.equals(link.project, ignoreCase = true) }?.let { host to it }
    }
    if (place != null) draft.choose(place.second, place.first.id)
    val there = draft.computer?.let(::lookup)?.projects?.listing
    val agents = there?.profiles?.filter { !it.hidden }?.map { it.id } ?: there?.agents.orEmpty()
    // While its computer has not told what it has, the page itself says that it lacks the agent.
    val agent = if (link.agent.isEmpty()) null else agents.firstOrNull { it.equals(link.agent, ignoreCase = true) } ?: link.agent.takeIf { agents.isEmpty() && AgentProgram.named(it) != null }
    if (agent != null) if (link.model.isEmpty()) draft.choose(agent) else draft.choose(agent, ModelPick(link.model, ""))
    draft.write(link.words)
    page.filled = FilledByLink(link.hidden, link.project.takeIf { it.isNotEmpty() && place == null }, link.agent.takeIf { it.isNotEmpty() && agent == null })
    page.wake()
}

/** The lines over the field of a page that a link filled in. */
@Composable
internal fun FilledNote(page: NewWork) {
    val filled = page.filled ?: return
    if (page.sent != null || page.draft.words.isEmpty()) return
    val lines = listOfNotNull(t(R.string.new_link_filled), filled.hidden.takeIf { it > 0 }?.let { LocalResources.current.getQuantityString(R.plurals.new_link_removed, it, it) },
        filled.project?.let { t(R.string.new_link_no_project, visibleText(it)) }, filled.agent?.let { t(R.string.new_link_no_agent, visibleText(it)) })
    Column(Modifier.padding(horizontal = 14.dp, vertical = 6.dp).testTag("filled-by-link")) { for (line in lines) Text(line, color = ink.muted, style = Type.second) }
}

/** Words stand on the page already: they are not written over unasked. */
@Composable
internal fun LinkOverWords(fleet: Fleet) {
    val link = fleet.linked ?: return
    AskBeside(t(R.string.new_link_over), listOf(Answer(t(R.string.new_link_replace), "new-link-replace") { fleet.fillIn(link) },
        Answer(t(R.string.new_link_keep), "new-link-keep", danger = false) { }), { if (fleet.linked === link) fleet.linked = null },
        tag = "new-link-over", lines = listOf(t(R.string.new_link_over_line)))
}

/** What else the words of a message are good for: other work that begins with them, and, of one's own, a link that fills the page of new work with them. */
internal fun MenuGroup.newWorkWith(fleet: Fleet, room: ChatRoom, item: ChatItem, context: Context) {
    val own = item.kind == "user"
    val words = if (own) item.text else item.copied
    if (words.isBlank()) return
    item(context.getString(R.string.new_work_with), G.SquarePen, "chat-new-work-with") { fleet.newWorkWith(room.host, room.terminal, words) }
    if (own) room.linkOf(words)?.let { link -> item(context.getString(R.string.new_link_copy), G.Link, "new-link-copy") { context.copy(link.address()) } }
}

/** With the agent of this chat, its model and the name of its project, and never where that is; none of more words than a link takes. */
private fun ChatRoom.linkOf(words: String): NewLink? {
    if (words.codePointCount(0, words.length) > NewLink.MOST) return null
    val agent = ChatStart.agent(host.facts[terminal], hello?.agent)?.command.orEmpty()
    return NewLink(words, agent, state?.option("model")?.value.orEmpty(), host.projects.listing.workspaces.firstOrNull { terminal in it.terminals }?.project.orEmpty())
}

/** What stands on the page of new work, as a link that fills it with the same; none where there are no words, or more than a link takes. */
internal fun StartDraft.link(now: StartNow): NewLink? {
    val words = words
    if (words.isBlank() || words.codePointCount(0, words.length) > NewLink.MOST) return null
    return NewLink(words, now.profile?.agent ?: now.agent, model?.id.orEmpty(), now.source?.takeIf { kind == StartKind.Project }?.project.orEmpty())
}

/** The page of new work with [words] of a conversation of [host] quoted in it, in that conversation's project, and the caret under them. */
internal fun Fleet.newWorkWith(host: Computer, terminal: Int, words: String) {
    if (locked) return
    val item = host.projects.listing.workspaces.firstOrNull { terminal in it.terminals }
    val quoted = words.trim().lineSequence().joinToString("\n") { "> $it".trimEnd() } + "\n\n"
    if (item != null) openProject(host, item, asked = true) else newWork(host)
    val draft = newWork?.draft ?: return
    draft.write(if (draft.words.isBlank()) quoted else draft.words.trimEnd() + "\n\n" + quoted)
    newWork?.wake()
}
