package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.text.TextRange
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.io.File
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** What a project starts with where nothing is chosen, as its page showed it: its defaults and its computer's. Under words nothing changes by
 * itself, whatever is started elsewhere meanwhile. */
internal data class StartFound(
    val computer: String,
    val root: String?,
    /** The agents in turn, to begin with the first that is still there. */
    val agents: List<String> = emptyList(),
    /** One that can be talked with starts as a chat. */
    val chat: Boolean = true,
    val place: StartPlace? = null,
) {
    fun json(): JSONObject = JSONObject().put("computer", computer).putOpt("root", root).put("agents", JSONArray(agents)).put("chat", chat).putOpt("place", place?.kept)

    companion object {
        fun of(json: JSONObject) = StartFound(json.optString("computer"), json.opt("root") as? String,
            json.optJSONArray("agents")?.let { all -> (0 until all.length()).mapNotNull { all.opt(it) as? String } }.orEmpty(),
            json.optBoolean("chat", true), StartPlace.of(json.opt("place") as? String))
    }
}

/** What is asked of new work, whole, as it stands at one moment: the words, the files that go with them, and what was chosen for them. */
internal data class StartAsk(
    val words: String = "",
    val files: List<ChatFile> = emptyList(),
    /** The computer it is for, by its id, */
    val computer: String? = null,
    /** and the project there. */
    val source: WorkspaceInfo? = null,
    /** The row its page was opened from, where that has a folder of its own. */
    val row: WorkspaceInfo? = null,
    /** Who does it, as [StartNow.agent]; "" for a Terminal only, null where nobody was chosen. */
    val agent: String? = null,
    /** As a chat, or in its Terminal; null: as this phone starts them. */
    val chat: Boolean? = null,
    /** The model and effort chosen for the agent; null: its own. */
    val model: ModelPick? = null,
    /** Null: where the project's work goes by itself. */
    val place: StartPlace? = null,
    val found: StartFound? = null,
    /** Of several repositories, which get a new branch and where it starts in each; null: as the project has them. */
    val ticks: StartTicks? = null,
) {
    val empty get() = files.isEmpty() && words.isBlank()

    /** The same words and files, for the same project, with the same chosen for them. */
    fun same(other: StartAsk) = words == other.words && files.map { it.file } == other.files.map { it.file } && computer == other.computer &&
        source?.root == other.source?.root && agent == other.agent && chat == other.chat && model == other.model && place == other.place && ticks == other.ticks

    fun json(): JSONObject = JSONObject().put("words", words).put("files", JSONArray(files.map { it.json() })).putOpt("computer", computer)
        .putOpt("source", source?.kept()).putOpt("row", row?.kept()).putOpt("agent", agent).putOpt("chat", chat)
        .putOpt("model", model?.let { JSONObject().put("id", it.id).put("effort", it.effort) }).putOpt("place", place?.kept).putOpt("found", found?.json())
        .putOpt("ticks", ticks?.json())

    companion object {
        fun of(json: JSONObject) = StartAsk(json.optString("words"), json.optJSONArray("files").objects().map(ChatFile::of), json.opt("computer") as? String,
            json.optJSONObject("source")?.let(::workspace), json.optJSONObject("row")?.let(::workspace), json.opt("agent") as? String,
            json.opt("chat") as? Boolean, json.optJSONObject("model")?.let { ModelPick(it.optString("id"), it.optString("effort")) },
            StartPlace.of(json.opt("place") as? String), json.optJSONObject("found")?.let(StartFound::of), json.optJSONObject("ticks")?.let(StartTicks::of))

        private fun WorkspaceInfo.kept(): JSONObject = JSONObject().put("id", id).put("project", project).put("root", root).put("name", name).put("folder", folder)
            .put("branch", branch).put("git", hasGit)

        private fun workspace(json: JSONObject) = WorkspaceInfo(json.optString("id"), json.optString("project"), json.optString("root"), json.optString("name"),
            json.optString("folder"), json.optString("branch"), emptyList(), json.optBoolean("git"))
    }
}

/** New work as it is being written: the words with the files that go with them, the project it is for and what was chosen. It is not the page's that shows
 * it: that can be left at any time, and what was written stays here until its computer has it or the person takes it away. */
@Stable
internal class StartDraft(
    /** Its own name on this phone, by which a file that is being chosen finds it, also after the app was closed over it. */
    val id: String,
    /** Its files lie here, and no other one's. */
    override val folder: File,
    private val scope: CoroutineScope,
    ask: StartAsk = StartAsk(),
    missing: List<String> = emptyList(),
    base: StartPlace.From? = null,
    shot: File? = null,
) : TakesFiles {
    val field = TextFieldState(ask.words)
    // In a getter the bare name would be the property's own field.
    val words: String get() = this.field.text.toString()
    var files by mutableStateOf(ask.files)
        private set
    /** Files that are being read for it: it goes once they are here. */
    val reading = mutableStateListOf<ChatReadingFile>()
    /** Those of its files, by name, that are not on this device any more: said until the words are sent or gone, or another is chosen. */
    var missing by mutableStateOf(missing)
        private set
    var computer by mutableStateOf(ask.computer)
        private set
    var source by mutableStateOf(ask.source)
        private set
    var row by mutableStateOf(ask.row)
        private set
    var agent by mutableStateOf(ask.agent)
        private set
    var chat by mutableStateOf(ask.chat)
    var model by mutableStateOf(ask.model)
        private set
    var place by mutableStateOf(ask.place)
    /** Which of several repositories get a new branch, and where it starts in each. It stays so while the work goes in the project's folder instead. */
    var ticks by mutableStateOf(ask.ticks)
    /** The branch chosen for a new one, kept while the work goes in the project's folder instead. */
    private var base by mutableStateOf(base)
    var found by mutableStateOf(ask.found)
        private set
    override var shot by mutableStateOf(shot)

    /** The start its words went with, until that is known to have come about. */
    var start by mutableStateOf<Starting?>(null)
    /** The page that shows it now. */
    var page by mutableStateOf<NewWork?>(null)
    /** Why no tab opened for it, or what there is to say of a file, and what it was said of. */
    private var said by mutableStateOf<Pair<String, StartAsk>?>(null)
    /** What stopped its last start: gone with the next change. */
    val problem: String? get() = start?.failure?.takeIf { unchanged } ?: said?.takeIf { ask.same(it.second) }?.first
    /** It is as it went with its last start. */
    val unchanged get() = reading.isEmpty() && start?.let { ask.same(it.order.ask) } == true

    /** Nothing is written, and nothing is on its way here. */
    val empty by derivedStateOf { files.isEmpty() && reading.isEmpty() && field.text.isBlank() }
    /** The words are more than an agent is started with. */
    val long by derivedStateOf { StartOrder.long(field.text) }
    /** There is something to be kept of it. */
    val holds get() = !empty || missing.isNotEmpty() || shot != null

    val ask get() = StartAsk(words, files, computer, source, row, agent, chat, model, place, found, ticks)

    // The words and their files.

    override fun insert(words: String) = field.edit {
        val at = selection.min
        replace(at, selection.max, words)
        selection = TextRange(at + words.length)
    }

    /** Other words stand in the field, and the caret in them. */
    fun write(words: String, caret: Int) = field.edit {
        replace(0, length, words)
        selection = TextRange(caret)
    }

    /** The words were taken out of the field, by whichever way: those files that were missed for them are missed no more. */
    fun emptied() { if (field.text.isEmpty()) missing = emptyList() }

    override fun take(name: String?, failed: () -> Unit, read: suspend () -> ChatFile) {
        val one = ChatReadingFile(name, null)
        reading.add(one)
        scope.launch {
            try {
                val file = read()
                files = files + file
                missing = emptyList()
                file.said?.let(::refused)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                failed()
            } finally {
                reading.remove(one)
            }
        }
    }

    fun remove(file: ChatFile) {
        files = files - file
        file.file.delete()
    }

    // What is chosen for them.

    /** The project the words are for from now on, opened from [item]'s row. Where it starts was chosen for the one before it. */
    fun choose(item: WorkspaceInfo?, on: String) {
        if (source != null && (computer != on || source?.id != item?.id)) {
            place = null
            base = null
            ticks = null
        }
        computer = on
        source = item
        row = item?.takeIf { it.folder != it.root }
    }

    /** The work goes in the project's own folder, or on a new branch: from the one that was chosen for it before, else from the default one. */
    fun choose(folder: Boolean) {
        if (folder) {
            (place as? StartPlace.From)?.let { base = it }
            place = StartPlace.Folder
        } else place = base ?: StartPlace.Main
    }

    /** Who does it. Another agent starts with its own model. */
    fun choose(agent: String) {
        if (agent != this.agent) model = null
        this.agent = agent
    }

    /** The model and effort [agent] is to start with, which is then the one chosen. */
    fun choose(agent: String, model: ModelPick) {
        this.agent = agent
        this.model = model
    }

    /** The page shows the words for a project nobody chose, the one in front as it opened: from now on they are for that one, whatever comes in front meanwhile.
     * So it is with what the project starts with. */
    fun hold(now: StartNow) {
        val there = now.there ?: return
        val source = now.source ?: return
        if (!there.known || now.gone) return
        if (computer != there.id || this.source?.root != source.root) choose(source, there.id) else if (this.source != source) this.source = source
        // Where nothing was started yet it is the first agent offered, and that can be another one once the plans are read.
        found = now.last.let { if (now.agent in it.agents) it else it.copy(agents = it.agents + now.agent) }
    }

    /** What went out: from now on what was shown is what was chosen, so that a start that failed is written anew as it was. */
    fun sent(ask: StartAsk) {
        agent = ask.agent
        chat = ask.chat
        model = ask.model
        place = ask.place
        ticks = ask.ticks
        source = ask.source
        computer = ask.computer
        said = null
    }

    fun refused(why: String?) { said = why?.let { it to ask } }

    // Kept while the app is closed.

    fun json(): JSONObject = JSONObject().put("id", id).put("ask", ask.json()).put("missing", JSONArray(missing)).putOpt("base", base?.kept)
        .putOpt("shot", shot?.path).putOpt("start", start?.json())

    companion object {
        /** One of before the app was closed, with its files in [folder] of all of them. */
        fun of(json: JSONObject, folder: File, scope: CoroutineScope): StartDraft? {
            val id = json.optString("id").ifEmpty { return null }
            val ask = json.optJSONObject("ask")?.let(StartAsk::of) ?: return null
            val (there, gone) = ask.files.partition { it.file.isFile }
            val missed = json.optJSONArray("missing")?.let { all -> (0 until all.length()).mapNotNull { all.opt(it) as? String } }.orEmpty()
            val draft = StartDraft(id, File(folder, id), scope, ask.copy(files = there), missed + gone.map { it.name },
                StartPlace.of(json.opt("base") as? String) as? StartPlace.From, (json.opt("shot") as? String)?.let(::File))
            draft.start = json.optJSONObject("start")?.let { Starting.of(it, draft) }
            return draft
        }
    }
}

/** Where new work that has not gone lies on this phone. */
internal interface StartShelf {
    var rows: String?
    /** Comes back once what was put here is on the disk. */
    suspend fun settle()
}

internal class StartPreferences(context: Context) : StartShelf {
    private val file = context.getSharedPreferences("new-work", Context.MODE_PRIVATE)
    override var rows: String?
        get() = file.getString(DRAFTS, null)
        set(value) = file.edit { if (value == null) remove(DRAFTS) else putString(DRAFTS, value) }

    // A change that is waited for comes after all those that are not yet on the disk, also where nothing is in it.
    override suspend fun settle() = withContext(Dispatchers.IO) { file.edit(commit = true) {} }

    private companion object {
        const val DRAFTS = "drafts"
    }
}

/** All new work that is written on this phone and not known to have started, the one that was left last at the end. All windows of the app have the same, and it
 * is on the phone too, for when the system ends the app. Nothing here lets go of what was written: that is the computer's to take, or the person's. */
internal class StartDrafts(private val shelf: StartShelf, private val folder: File, private val scope: CoroutineScope) {
    private var written = shelf.rows
    private val all = mutableStateListOf<StartDraft>()

    init {
        val rows = try { written?.let { JSONArray(it) } } catch (_: JSONException) { null }
        rows.objects(1_000).mapNotNullTo(all) { StartDraft.of(it, folder, scope) }
        // Files of words that are gone.
        val kept = all.mapTo(HashSet()) { it.id }
        folder.listFiles()?.filter { it.name !in kept }?.forEach { it.deleteRecursively() }
    }

    /** Writes down what is written, a moment after it was: for as long as the app runs. */
    fun follow() = scope.launch {
        snapshotFlow { rows() }.collect {
            write(it)
            delay(300)
        }
    }

    /** One whose page is open is among them with nothing in it too: the app may be ended while it shows the phone's photos. */
    private fun rows(): String? = all.filter { it.holds || it.start != null || it.page != null }.map { it.json() }.ifEmpty { null }?.let { JSONArray(it).toString() }

    private fun write(rows: String?) {
        if (rows == written) return
        written = rows
        shelf.rows = rows
    }

    fun keep() = write(rows())

    /** The same, and it is on the disk by the time this comes back. */
    suspend fun settle() {
        keep()
        shelf.settle()
    }

    /** An empty one. */
    fun begin(): StartDraft {
        val id = UUID.randomUUID().toString()
        return StartDraft(id, File(folder, id), scope).also(all::add)
    }

    /** The words left last that wait, no start took and no page shows: for the project at [root] of [computer], or of any where none is named. */
    fun waiting(computer: String? = null, root: String? = null): StartDraft? = all.lastOrNull {
        it.page == null && it.start == null && it.holds && (computer == null || it.computer == computer) && (root == null || it.source?.root == root)
    }

    fun byId(id: String): StartDraft? = all.firstOrNull { it.id == id }

    /** The starts nobody saw the end of, of windows that are gone and of the last time the app ran. */
    fun lost(): List<Starting> = all.mapNotNull { it.start }.filter { it.watched == null }

    /** A name that is some start's of a project until the computer's list has it; or [until] then, where nobody knows whether anything came of it. */
    private class Name(val computer: String, val root: String, val name: String, val until: Long)
    private val names = ArrayList<Name>()

    /** What [start] was called is its own: the computer said so, or it may still come up under it after it was given up. */
    fun holds(start: Starting) {
        val name = start.called?.lowercase() ?: return
        names += Name(start.order.computer, start.order.source.root, name, if (start.made != null) Long.MAX_VALUE else start.asked + Starting.LONGEST)
    }

    /** The computer told its list. */
    fun listed(computer: String, listing: ProjectListing) {
        names.removeAll { held -> held.computer == computer && listing.workspaces.any { it.root == held.root && it.name.lowercase() == held.name } }
    }

    /** The names in a project, in small letters, that are not in the computer's list and yet some other start's than [besides]. */
    fun named(computer: String, root: String, besides: Starting): Set<String> {
        val now = System.currentTimeMillis()
        names.removeAll { it.until < now }
        return names.filter { it.computer == computer && it.root == root }.mapTo(HashSet()) { it.name } + all.mapNotNull { it.start }
            .filter { it !== besides && it.waits && it.order.computer == computer && it.order.source.root == root }.mapNotNull { it.called?.lowercase() }
    }

    /** Its page is gone, or shows another. It waits for the next time where something is written in it. */
    fun left(draft: StartDraft) {
        draft.page = null
        if (!all.remove(draft)) return
        if (draft.holds || draft.start != null) {
            draft.refused(null)
            draft.start?.renamed()
            all.add(draft)
        } else draft.folder.deleteRecursively()
        keep()
    }

    /** What was written is where it was meant to go. */
    fun end(draft: StartDraft) {
        draft.start = null
        all.remove(draft)
        draft.folder.deleteRecursively()
        keep()
    }

    /** The person takes it away. It can come back with [again], so its files stay until the app runs anew. */
    fun drop(draft: StartDraft) {
        all.remove(draft)
        keep()
    }

    fun again(draft: StartDraft) {
        if (draft !in all) all.add(draft)
        keep()
    }
}

/** Puts [words] where nothing is written yet: those a person typed in the app of before, in its one field for all projects. */
internal fun StartDraft.begin(words: String) { if (field.text.isEmpty()) field.setTextAndPlaceCursorAtEnd(words) }
