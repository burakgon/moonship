package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.bridge.AbreastChoice
import com.bgnresearch.moonship.bridge.AbreastOne
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.ChatLast
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ListBook
import com.bgnresearch.moonship.bridge.ListRefusal
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.abreast
import com.bgnresearch.moonship.bridge.choose
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout

/** What several names begin with alike, and how each goes on: "Login fix" of "Login fix · Claude" and "Login fix · Codex". Where one was given another name since, each stays whole and
 * they have no common one. */
internal fun toldApart(names: List<String>): Pair<String?, List<String>> {
    val split = names.map { it.substringBeforeLast(" · ", "") to it.substringAfterLast(" · ") }
    val common = split.firstOrNull()?.first.orEmpty()
    return if (common.isEmpty() || split.any { it.first != common }) null to names else common to split.map { it.second }
}

/** What one of them does while the person may still wait for it. */
internal enum class AbreastAt(val words: Int) {
    Works(R.string.working), Asks(R.string.abreast_asks), Rests(0);

    companion object {
        /** Of the agents in its workspace: one that asks comes first. */
        fun of(all: List<Facts>): AbreastAt = when {
            all.any { it.openAsyncQuestions > 0 || it.status == "blocked" } -> Asks
            all.any { it.status == "working" } -> Works
            else -> Rests
        }
    }
}

/** What came of one task that several agents were given, one under another: what each changed, how its last tests ended and what it said last. From here a person goes to any of them, or
 * keeps the work of one and has the others put away as any workspace is, with nothing of them deleted. */
internal class AbreastPage(val host: Computer, val terminal: Int) : TaskPanel() {
    override val subject get() = listOf("abreast", host, terminal)
    /** What was said last in the chat of one. */
    sealed interface Said {
        data class Told(val last: ChatLast) : Said
        /** Why it is not known, in the computer's words or the app's own. */
        data class Not(val own: Int = 0, val theirs: String = "") : Said
    }

    /** Those that are compared: they stay so while the list of the computer is read anew. */
    var ones by mutableStateOf(emptyList<Pair<String, String>>())
        private set
    /** What each changed, by its id; none until that was counted. */
    var changed by mutableStateOf<Map<String, AbreastOne>?>(null)
        private set
    val said = mutableStateMapOf<String, Said>()
    /** The one that a person wants to keep, until they said so once more. */
    var keeps by mutableStateOf<String?>(null)
    private val asking = HashSet<String>()
    private var choosing by mutableStateOf(false)
    val chooses get() = choosing
    private val directory = ProjectDirectory(host::answerTo)
    private val list = ListBook { host.request(it) }

    init { finds() }

    private fun finds() {
        val listing = host.projects.listing
        val own = listing.workspace(terminal) ?: return
        val all = listing.abreast(own)
        // The one it was asked from stands first.
        if (all.isNotEmpty()) ones = (listOf(own) + (all - own)).map { it.id to it.name }
    }

    /** The conversation there that a person looks at first. */
    fun talk(id: String): Facts? = agents(id).firstOrNull()
    private fun agents(id: String): List<Facts> = host.projects.listing.workspaces.firstOrNull { it.id == id }?.terminals.orEmpty()
        .mapNotNull { host.facts[it] }.filter { AgentProgram.told(it.app, it.program) != null || it.id in host.sidebar.chats || it.id in host.sidebar.talks }
    fun at(id: String) = AbreastAt.of(agents(id))

    /** Counts what they changed; whether that worked. */
    suspend fun counts() {
        try {
            changed = directory.abreast(ones.firstOrNull()?.first ?: return).associateBy { it.id }
            problem = null
        } catch (cancelled: CancellationException) { throw cancelled }
        catch (error: Exception) { if (changed == null) problem = error.failure().message() }
    }

    /** Asks the chat of one what was said last there. */
    fun asks(id: String) {
        val terminal = talk(id)?.id?.takeIf { it in host.sidebar.chats || it in host.sidebar.talks }
        if (terminal == null) {
            said[id] = Said.Not(R.string.abreast_closed)
            return
        }
        if (!asking.add(id)) return
        scope.launch {
            said[id] = try { last(terminal)?.let(Said::Told) ?: Said.Not(R.string.abreast_untold) }
                catch (_: TimeoutCancellationException) { Said.Not(R.string.abreast_silent) }
                catch (cancelled: CancellationException) { throw cancelled }
                catch (refusal: ChatRefusal) { if (refusal.words == NOTHING) Said.Told(ChatLast("", null, false)) else Said.Not(theirs = refusal.words) }
                catch (error: Exception) { Said.Not(error.failure().message()) }
                finally { asking -= id }
        }
    }

    /** Over a line of its own, that lasts as long as the answer takes: that chat is not opened on this phone by it. */
    private suspend fun last(terminal: Int): ChatLast? {
        val bridge = host.bridge?.takeIf { host.interactive } ?: throw LinkException(Failure.Offline)
        val line = ChatLine(terminal, "android ${BuildConfig.VERSION_NAME}", ChatRoom.deviceName(host.app), last = 1, meant = if (terminal in host.sidebar.chats) null else host.sidebar.talks[terminal])
        try {
            line.connect { opening, receive, end -> bridge.chat(terminal, opening, receive, end) }
            return withTimeout(PATIENCE) { ChatLast.of(line.brief()) }
        } catch (error: LinkException) {
            // There is no chat to be had, and the computer said why.
            throw line.refused?.let { ChatRefusal(it, null) } ?: error
        } finally { line.close() }
    }

    /** Keeps the one with this [id]: the others go out of the list, but for one that came to them since and was never named to the person. */
    fun keep(id: String, done: () -> Unit) {
        val name = ones.firstOrNull { it.first == id }?.second ?: return
        val named = ones.map { it.first } - id
        chooses(done) {
            val rows = directory.choose(id, AbreastChoice.Keep).filter { it in named }
            val away = rows.filter { list.archive(it) }
            val words = host.app.resources.getQuantityString(R.plurals.abreast_kept, away.size, visibleText(name), away.size)
            ListFoot.say(if (away.isEmpty()) host.app.getString(R.string.abreast_kept_only, visibleText(name)) else words, {
                host.scope.launch {
                    failing { directory.choose(id, AbreastChoice.Again) }
                    for (row in away) failing { list.restore(ListRow(workspace = row)) }
                    host.projects.refresh(explicit = true)
                }
            }, ofList = false)
        }
    }

    /** All of them stay, and are not compared any more. */
    fun apart(done: () -> Unit) {
        val id = ones.firstOrNull()?.first ?: return
        chooses(done) {
            directory.choose(id, AbreastChoice.Apart)
            ListFoot.say(host.app.getString(R.string.abreast_apart), { host.scope.launch { failing { directory.choose(id, AbreastChoice.Again) }; host.projects.refresh(explicit = true) } }, ofList = false)
        }
    }

    /** One choice at a time, that goes on also where the page is left meanwhile. */
    private fun chooses(done: () -> Unit, work: suspend () -> Unit) {
        if (choosing) return
        choosing = true
        host.scope.launch {
            try { if (failing(work)) done() } finally {
                choosing = false
                host.projects.refresh(explicit = true)
            }
        }
    }

    /** Whether it was done; what was not is said. */
    private suspend fun failing(work: suspend () -> Unit): Boolean = try { work(); true }
        catch (cancelled: CancellationException) { throw cancelled }
        catch (error: Exception) {
            val words = (error as? ListRefusal)?.words ?: error.remoteWords()
            ListFoot.say(words?.let(host.sleeping::say) ?: host.app.getString(error.failure().message()), null, failed = true, ofList = false)
            false
        }

    companion object {
        /** How long a chat may take to tell what was said in it, in ms, and how often what they changed is counted while one of them works. */
        private const val PATIENCE = 90_000L
        const val AGAIN = 8_000L
        private const val NOTHING = "Nothing was said in it yet."
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun AbreastScreen(fleet: Fleet, page: AbreastPage) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val works = page.ones.map { it.first to page.at(it.first) }
    LaunchedEffect(page, lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            do {
                page.counts()
                delay(AbreastPage.AGAIN)
            } while (page.ones.any { page.at(it.first) == AbreastAt.Works } || page.changed == null)
        }
    }
    // Asked as the page opens, once more as a turn ends, for what it said last is something else then, and as the computer is there again.
    val there = page.host.interactive
    for ((id, at) in works) androidx.compose.runtime.key(id) { LaunchedEffect(at == AbreastAt.Works, there) { if (there || page.said[id] == null) page.asks(id); if (at != AbreastAt.Works && page.changed != null) page.counts() } }
    val (common, whos) = toldApart(page.ones.map { it.second })
    val back: () -> Unit = { fleet.back() }
    val leaves: () -> Unit = { if (fleet.panel === page) fleet.back() }
    Page(common?.let(::visibleText) ?: t(R.string.abreast_title), back) {
        page.problem?.let { NameText(t(it), Modifier.testTag("abreast-problem"), color = ink.danger, style = Type.second) }
        for ((n, one) in page.ones.withIndex()) androidx.compose.runtime.key(one.first) {
            Group(Modifier.testTag("abreast-$n")) { OneOfThem(fleet, page, one.first, visibleText(whos[n]), works[n].second) }
        }
        if (page.ones.size > 1) {
            Action(t(R.string.abreast_all), Modifier.testTag("abreast-all"), secondary = true, enabled = page.host.interactive && !page.chooses) { page.apart(leaves) }
            NameText(t(R.string.abreast_all_about), color = ink.muted, style = Type.second)
        }
    }
    page.keeps?.let { id ->
        val counted = page.changed
        val name = page.ones.firstOrNull { it.first == id }?.second.orEmpty()
        val lines = if (counted == null) listOf(t(R.string.abreast_looks)) else page.ones.filter { it.first != id }.map { (other, called) ->
            val holds = t(R.string.abreast_holds, visibleText(called), changedWords(counted[other]))
            when (page.at(other)) {
                AbreastAt.Works -> holds + " " + t(R.string.abreast_works_on)
                AbreastAt.Asks -> holds + " " + t(R.string.abreast_asks_you)
                AbreastAt.Rests -> holds
            }
        } + t(R.string.abreast_stay)
        AskBeside(t(R.string.abreast_keep_ask, visibleText(name)), listOf(Answer(t(R.string.abreast_keep), "abreast-keep", danger = false, enabled = counted != null) { page.keep(id, leaves) }),
            { page.keeps = null }, "abreast-ask", lines)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun OneOfThem(fleet: Fleet, page: AbreastPage, id: String, who: String, at: AbreastAt) = Column(Modifier.fillMaxWidth().padding(horizontal = 17.dp, vertical = 14.dp), Arrangement.spacedBy(8.dp)) {
    val facts = page.talk(id)
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        AgentTile(facts?.let { AgentProgram.told(it.app, it.program) }, 26.dp)
        NameText(who, Modifier.weight(1f).semantics { heading() }, style = Type.body.copy(fontWeight = FontWeight.Medium))
        if (at != AbreastAt.Rests) Text(t(at.words), color = if (at == AbreastAt.Asks) ink.warning else ink.muted, style = Type.second)
    }
    val counted = page.changed
    val said = page.said[id]
    val last = (said as? AbreastPage.Said.Told)?.last
    NameText(if (counted == null) "…" else changedWords(counted[id]), Modifier.testTag("abreast-changed"), color = ink.text, style = Type.second)
    if (said == null) Text("…", color = ink.muted, style = Type.second)
    else if (last != null) NameText(last.ran?.let { said(it) } ?: t(R.string.abreast_no_tests), color = if (last.ran != null && !last.well) ink.danger else ink.muted, style = Type.second)
    val not = said as? AbreastPage.Said.Not
    val words = when {
        not != null -> if (not.own != 0) t(not.own) else saidSentences(not.theirs)
        last == null -> ""
        last.answer.isEmpty() -> if (at == AbreastAt.Rests) t(R.string.abreast_nothing) else ""
        else -> plainWords(last.answer)
    }
    if (words.isNotEmpty()) Text(words, Modifier.testTag("abreast-said"), color = if (not == null && last?.answer?.isEmpty() == false) ink.text else ink.muted, style = Type.second, maxLines = 4, overflow = TextOverflow.Ellipsis)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
        val session = facts?.let { page.host.sessions[it.id] }
        if (session != null) {
            WordButton(t(R.string.abreast_chat), "abreast-chat-$id") {
                page.host.showTalk(session, asChat = true)
                fleet.show(page.host, session.id)
            }
            WordButton(t(R.string.changes), "abreast-changes-$id") {
                fleet.show(page.host, session.id)
                fleet.open(ChangesPage(session))
            }
        }
        WordButton(t(R.string.abreast_keep), "abreast-keep-$id", enabled = page.host.interactive && !page.chooses) { page.keeps = id }
    }
}

/** "2 files · +3 −1"; that nothing changed; or that it cannot be told, as where another branch is checked out. */
@Composable
private fun changedWords(one: AbreastOne?): String {
    val changed = one?.changed ?: return t(R.string.abreast_unknown)
    if (changed.files == 0) return t(R.string.abreast_same)
    return pluralStringResource(R.plurals.chat_files, changed.files, changed.files) + " · +${changed.added} −${changed.removed}"
}

/** An answer as the few lines of a list have it: its words alone, without the signs it is written with. */
internal fun plainWords(answer: String): String = ChatMarkdown.read(answer).joinToString(" ") { block ->
    when (block) {
        is MdBlock.Paragraph -> block.spans.said
        is MdBlock.Heading -> block.spans.said
        is MdBlock.Listing -> block.items.joinToString(" ") { item -> item.blocks.filterIsInstance<MdBlock.Paragraph>().joinToString(" ") { it.spans.said } }
        else -> ""
    }.trim()
}.trim().ifEmpty { answer }.replace(Regex("\\s+"), " ").let(::visibleText)
