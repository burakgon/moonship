package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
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
import com.bgnresearch.moonship.bridge.BeginOrder
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.RepositoryPlace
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
    /** What it is for where that is no project of the list: then there is no [source]. */
    val aim: StartAim? = null,
    /** The branch or the pull request that the address of the project was about. */
    val about: StartAbout? = null,
    /** What a new project is called. */
    val name: String = "",
    /** What was written for an agent while a Terminal only is chosen, which has a name in its place, and that name while an agent is. */
    val aside: String = "",
    /** Files that lie on its computer already, by their paths there: those of a clone that did not come. */
    val there: List<String> = emptyList(),
) {
    val empty get() = files.isEmpty() && there.isEmpty() && words.isBlank()

    /** The same words and files, for the same project, with the same chosen for them. */
    fun same(other: StartAsk) = words == other.words && files.map { it.file } == other.files.map { it.file } && there == other.there && computer == other.computer &&
        source?.root == other.source?.root && agent == other.agent && chat == other.chat && model == other.model && place == other.place && ticks == other.ticks &&
        aim == other.aim && about == other.about && name == other.name

    fun json(): JSONObject = JSONObject().put("words", words).put("files", JSONArray(files.map { it.json() })).putOpt("computer", computer)
        .putOpt("source", source?.kept()).putOpt("row", row?.kept()).putOpt("agent", agent).putOpt("chat", chat)
        .putOpt("model", model?.let { JSONObject().put("id", it.id).put("effort", it.effort) }).putOpt("place", place?.kept).putOpt("found", found?.json())
        .putOpt("ticks", ticks?.json()).putOpt("aim", aim?.json()).putOpt("about", about?.json()).putOpt("name", name.ifEmpty { null }).putOpt("aside", aside.ifEmpty { null })
        .putOpt("there", if (there.isEmpty()) null else JSONArray(there))

    companion object {
        fun of(json: JSONObject) = StartAsk(json.optString("words"), json.optJSONArray("files").objects().map(ChatFile::of), json.opt("computer") as? String,
            json.optJSONObject("source")?.let(::workspace), json.optJSONObject("row")?.let(::workspace), json.opt("agent") as? String,
            json.opt("chat") as? Boolean, json.optJSONObject("model")?.let { ModelPick(it.optString("id"), it.optString("effort")) },
            StartPlace.of(json.opt("place") as? String), json.optJSONObject("found")?.let(StartFound::of), json.optJSONObject("ticks")?.let(StartTicks::of),
            StartAim.of(json.optJSONObject("aim")), StartAbout.of(json.optJSONObject("about")), json.optString("name"), json.optString("aside"),
            json.optJSONArray("there")?.let { all -> (0 until all.length()).mapNotNull { all.opt(it) as? String } }.orEmpty())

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
    /** The files and conversations among them, each drawn as one thing. */
    val pieces = FieldPieces(this.field)
    /** Talking into it instead of typing. */
    val talk = Talk(field, scope)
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
    /** What it is for where that is no project of its computer's list: then there is no [source]. */
    var aim by mutableStateOf(ask.aim)
        private set
    /** The branch or the pull request that the address of its project was about. */
    var about by mutableStateOf(ask.about)
    /** What a new project is called: its folder is spelled after it. */
    val name = TextFieldState(ask.name)
    private var aside = ask.aside
    var there by mutableStateOf(ask.there)
        private set

    val kind get() = when (aim) {
        is StartAim.New -> StartKind.New
        is StartAim.Loose -> StartKind.None
        else -> StartKind.Project
    }
    /** What its words wait under while its page shows others. */
    val key get() = StartKey.of(computer, source?.root, aim)

    /** The start its words went with, until that is known to have come about. */
    var start by mutableStateOf<Starting?>(null)
    /** The page that shows it now. */
    var page by mutableStateOf<StartPage?>(null)
    /** Why no tab opened for it, or what there is to say of a file, and what it was said of. */
    private var said by mutableStateOf<Pair<String, StartAsk>?>(null)
    /** What stopped its last start: gone with the next change. */
    val problem: String? get() = start?.failure?.takeIf { unchanged } ?: said?.takeIf { ask.same(it.second) }?.first
    /** It is as it went with its last start. */
    val unchanged get() = reading.isEmpty() && start?.let { ask.same(it.order.ask) } == true

    /** Its last start did not come about, or nobody knows, and there is no project in whose rows it could stand: its page is the one place where that is told. */
    val stray get() = start?.let { it.failure != null && (it.order.begin != null || it.order.loose != null) } == true

    /** Nothing is written, and nothing is on its way here. */
    val empty by derivedStateOf { files.isEmpty() && this.there.isEmpty() && reading.isEmpty() && field.text.isBlank() }
    /** The words are more than an agent is started with. */
    val long by derivedStateOf { StartOrder.long(field.text) }
    /** There is something to be kept of it. */
    val holds get() = !empty || missing.isNotEmpty() || shot != null

    /** The names after "@" that were files of where these words were to go. */
    var names = emptySet<String>()

    val ask get() = StartAsk(words, files, computer, source, row, agent, chat, model, place, found, ticks, aim, about, name.text.toString(), aside, there)

    // The words and their files.

    /** The keys whose places stand in its words, and whether its computer takes such with a start (0.54). */
    val keys = PastedKeys()
    var takesKeys = false

    override fun insert(words: String) = edit {
        val said = (if (takesKeys) keys.place(words, KeyPlace.names(asCharSequence().toString())) else null) ?: words
        val at = selection.min
        replace(at, selection.max, said)
        selection = TextRange(at + said.length)
    }

    /** Whether a key came among the words by this [change]: its place stands there instead, and the key goes beside them. */
    fun pasted(change: TextFieldBuffer): Boolean {
        if (!takesKeys || change.length < KeyForms.LEAST) return false
        val new = ChatPasted.new(change.originalText, change.asCharSequence())
        val place = keys.place(new.text, KeyPlace.names(change.originalText.toString())) ?: return false
        change.revertAllChanges()
        change.replace(new.at, new.at + new.over, place)
        change.selection = TextRange(new.at + place.length)
        return true
    }

    /** Other words stand in the field, and the caret in them. */
    fun write(words: String, caret: Int = words.length) = edit {
        replace(0, length, words)
        selection = TextRange(caret)
    }

    private fun edit(change: TextFieldBuffer.() -> Unit) {
        this.field.edit(change)
        pieces.put(words)
    }

    /** The words were taken out of the field, by whichever way: those files that were missed for them are missed no more. */
    fun emptied() { if (field.text.isEmpty()) missing = emptyList() }

    override fun take(name: String?, failed: () -> Unit, read: suspend () -> ChatFile) = comes(ChatReadingFile(name) { one -> reads(one, failed) { read() } })

    override fun fetch(failed: () -> Unit, read: suspend (named: (String) -> Unit) -> ChatFile) = comes(ChatReadingFile(null) { one -> reads(one, failed) { read { one.name = it } } })

    private fun comes(one: ChatReadingFile) {
        reading.add(one)
        one.begin()
    }

    private fun reads(one: ChatReadingFile, failed: () -> Unit, read: suspend () -> ChatFile) = scope.launch {
        try {
            val file = read()
            files = files + file
            missing = emptyList()
            file.said?.let(::refused)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (never: NoFile) {
            refused(never.message)
        } catch (_: Exception) {
            failed()
        } finally {
            reading.remove(one)
        }
    }

    override fun let(one: ChatReadingFile) {
        one.end()
        reading.remove(one)
    }

    fun remove(file: ChatFile) {
        files = files - file
        file.file.delete()
    }

    fun remove(path: String) { there = there - path }

    /** What [other] has is in it too, before what is written here: of two for the same place none is written over. The one of before is of no use then. */
    fun join(other: StartDraft) {
        val mine = words
        if (other.words.isNotBlank() && other.words != mine) write(if (mine.isBlank()) other.words else other.words + "\n\n" + mine)
        files = other.files.map { file ->
            val target = File(folder.apply { mkdirs() }, file.file.name)
            if (file.file.renameTo(target)) ChatFile(file.name, file.type, file.size, target, file.image) else file
        } + files
        there = (other.there + there).distinct()
        missing = (other.missing + missing).distinct()
        if (name.text.isBlank()) name.setTextAndPlaceCursorAtEnd(other.name.text.toString())
    }

    /** All that was written and chosen for a clone which did not come about, as its computer gave it back, with the files that never got there by their names. What was written
     * here for the same one meanwhile comes after it. */
    fun back(ask: StartAsk, lost: List<String> = emptyList()) {
        write(listOf(ask.words, words).filter(String::isNotBlank).distinct().joinToString("\n\n") { it.trim() })
        there = (ask.there + there).distinct()
        missing = (missing + lost.filter { name -> files.none { it.name == name } }).distinct()
        start = null
        name.setTextAndPlaceCursorAtEnd(ask.name)
        computer = ask.computer
        source = ask.source
        row = ask.row
        aim = ask.aim
        about = ask.about
        agent = ask.agent
        chat = ask.chat
        model = ask.model
        place = ask.place
        base = null
        ticks = ask.ticks
    }

    // What is chosen for them.

    /** The project the words are for from now on, opened from [item]'s row. Where it starts was chosen for the one before it. */
    fun choose(item: WorkspaceInfo?, on: String) {
        if (aim != null || source != null && (computer != on || source?.id != item?.id)) anew()
        goes(on)
        source = item
        row = item?.takeIf { it.folder != it.root }
        aim = null
    }

    /** The words are for what is no project of the list from now on, on the computer [on]. */
    fun choose(aim: StartAim, on: String?) {
        val before = this.aim
        // A repository stays the one it is on another computer.
        if (before == null || StartKey.of(on, null, before) != StartKey.of(on, null, aim)) {
            anew()
            // A pull request is for a branch of its own.
            if (aim is StartAim.Repository && aim.place.pull != null) place = StartPlace.Main
        }
        goes(on)
        source = null
        row = null
        this.aim = aim
    }

    /** What lies on one computer is on no other: those files are missed there. */
    private fun goes(on: String?) {
        if (on != computer && there.isNotEmpty()) {
            missing = (missing + there.map { it.leaf }).distinct()
            there = emptyList()
        }
        computer = on
    }

    /** Where it starts was chosen for what it was for before. */
    /** What these words are for is the project [item] by now: a repository came with what its address was [about], but for the branch it stands on. */
    fun came(item: WorkspaceInfo, on: String, about: StartAbout? = (aim as? StartAim.Repository)?.let { StartAbout.of(it.place) }) {
        val branch = place.takeIf { aim is StartAim.Repository }
        choose(item, on)
        name.clearText()
        this.about = about?.takeIf { !it.isOn(item.branch) }
        place = branch
    }

    /** That project: it is that very repository, where that was to go, or the only one there is of it where no folder was chosen; or it stands in the folder that was none yet. */
    fun came(listing: ProjectListing): WorkspaceInfo? = when (val aim = aim) {
        is StartAim.Repository -> aim.put.let { put ->
            val same = listing.primaries().filter { RepositoryPlace.same(it.origin, aim.place.origin) }
            if (put.parent != null && put.leaf != null) same.firstOrNull { it.root == inFolder(put.parent, put.leaf) } else if (put.own) null else same.singleOrNull()
        }
        is StartAim.Folder -> listing.primary(aim.folder)
        else -> null
    }

    private fun anew() {
        place = null
        base = null
        ticks = null
        about = null
    }

    /** The work goes in the project's own folder, or on a new branch: from the one that was chosen for it before, else from the default one. */
    fun choose(folder: Boolean) {
        if (folder) {
            (place as? StartPlace.From)?.let { base = it }
            place = StartPlace.Folder
        } else place = base ?: StartPlace.Main
    }

    /** Who does it, in place of [before]. Another agent starts with its own model. */
    fun choose(agent: String, before: String? = this.agent) {
        if (agent != this.agent) model = null
        // What an agent should do is no name for a Terminal, nor is that name a task: each comes back with what it was written for.
        if (before != null && before.isEmpty() != agent.isEmpty()) {
            val words = words
            write(aside)
            aside = words
        }
        this.agent = agent
    }

    /** Who was shown for the words, and in which form, does them wherever they go. */
    fun stay(agent: String, chat: Boolean?) {
        this.agent = agent
        this.chat = this.chat ?: chat
    }

    /** Who was chosen on the page before goes along to these words, which take its place there; not where one of the two is a name for a Terminal. */
    fun follows(before: StartDraft) {
        val agent = before.agent ?: return
        if (!empty && agent.isEmpty() != this.agent.isNullOrEmpty()) return
        this.agent = agent
        model = before.model
        chat = before.chat
    }

    /** The same on another computer, where nothing is chosen for it to be for. */
    fun move(on: String) {
        anew()
        goes(on)
        source = null
        row = null
    }

    /** The model and effort [agent] is to start with, which is then the one chosen. */
    fun choose(agent: String, model: ModelPick, before: String? = this.agent) {
        choose(agent, before)
        this.model = model
    }

    /** The page shows the words for a project nobody chose, the one in front as it opened: from now on they are for that one, whatever comes in front meanwhile.
     * So it is with what the project starts with. */
    fun hold(now: StartNow) {
        val there = now.there ?: return
        if (!there.known || now.gone) return
        if (aim == null) {
            val source = now.source ?: return
            if (computer != there.id || this.source?.root != source.root) choose(source, there.id) else if (this.source != source) this.source = source
        }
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
        aim = ask.aim
        said = null
    }

    fun refused(why: String?) { said = why?.let { it to ask } }

    private var asked: Pair<String, String>? = null

    /** What [order] is asked under: the same for as long as nobody told what became of it, so that a press after a lost line, or after the app was closed, does nothing twice. */
    fun key(order: BeginOrder): String {
        val told = order.json().toString()
        asked?.takeIf { it.first == told }?.let { return it.second }
        return UUID.randomUUID().toString().replace("-", "").also { asked = told to it }
    }

    fun answered() { asked = null }

    // Kept while the app is closed.

    fun json(): JSONObject = JSONObject().put("id", id).put("ask", ask.json()).put("missing", JSONArray(missing)).putOpt("base", base?.kept)
        .putOpt("shot", shot?.path).putOpt("start", start?.json()).putOpt("asked", asked?.let { JSONArray(it.toList()) }).putOpt("names", if (names.isEmpty()) null else JSONArray(names))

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
            draft.asked = json.optJSONArray("asked")?.let { all -> (all.opt(0) as? String)?.let { order -> (all.opt(1) as? String)?.let { order to it } } }
            draft.names = json.optJSONArray("names")?.let { all -> (0 until all.length()).mapNotNullTo(HashSet()) { all.opt(it) as? String } }.orEmpty()
            return draft
        }
    }
}

/** What each of the three kinds was on when another one was looked at, or its page was left: nothing of it is lost by that, whether or not something is written there. What
 * is written has a draft of its own. */
@Stable
internal class StartKept {
    /** The project, the folder or the repository chosen last, with its computer. */
    var project by mutableStateOf<StartAsk?>(null)
        private set
    /** The new project that is not made yet: its name, its computer where one was chosen or its name was written there, and where its folder goes. */
    var name by mutableStateOf("")
        private set
    var newOn by mutableStateOf<String?>(null)
        private set
    var put by mutableStateOf(StartPut())
        private set
    /** Where work without a project was to go. */
    var looseOn by mutableStateOf<String?>(null)
        private set
    var loose by mutableStateOf<String?>(null)
        private set

    /** What [draft] is on is what its kind is on from now on. One that nothing was chosen or written in goes by the computer of the page. */
    fun take(draft: StartDraft) {
        when (val aim = draft.aim) {
            is StartAim.New -> {
                name = draft.name.text.toString()
                put = aim.put
                if (name.isNotBlank() || aim.put != StartPut()) newOn = draft.computer
            }
            is StartAim.Loose -> {
                loose = aim.folder
                if (aim.folder != null) looseOn = draft.computer
            }
            else -> if (draft.source != null || aim != null) project = StartAsk(computer = draft.computer, source = draft.source, row = draft.row, place = draft.place, aim = aim, about = draft.about)
        }
    }

    /** The computer of [draft] was chosen for its kind. */
    fun touched(draft: StartDraft) {
        when (draft.aim) {
            is StartAim.New -> newOn = draft.computer
            is StartAim.Loose -> looseOn = draft.computer
            else -> return
        }
        take(draft)
    }

    /** A new project is to be called [name], on a [computer]. */
    fun named(name: String, computer: String?) {
        this.name = name
        newOn = computer
        put = StartPut()
    }

    /** What was begun is there: another one of its [kind] begins with nothing. */
    fun used(kind: StartKind) {
        if (kind == StartKind.New) {
            name = ""
            newOn = null
            put = StartPut()
        }
        if (kind == StartKind.None) {
            loose = null
            looseOn = null
        }
    }

    fun json(): JSONObject = JSONObject().putOpt("project", project?.json()).put("name", name).putOpt("newOn", newOn).put("put", put.json()).putOpt("looseOn", looseOn).putOpt("loose", loose)

    companion object {
        fun of(text: String?): StartKept = StartKept().apply {
            val json = try { text?.let(::JSONObject) } catch (_: JSONException) { null } ?: return@apply
            project = json.optJSONObject("project")?.let(StartAsk::of)
            name = json.optString("name")
            newOn = json.opt("newOn") as? String
            put = StartPut.of(json.optJSONObject("put"))
            looseOn = json.opt("looseOn") as? String
            loose = json.opt("loose") as? String
        }
    }
}

/** Where new work that has not gone lies on this phone. */
internal interface StartShelf {
    var rows: String?
    /** What each of the three kinds was on. */
    var kinds: String?
    /** Comes back once what was put here is on the disk. */
    suspend fun settle()
}

internal class StartPreferences(context: Context) : StartShelf {
    private val file = context.getSharedPreferences("new-work", Context.MODE_PRIVATE)
    override var rows: String?
        get() = file.getString(DRAFTS, null)
        set(value) = file.edit { if (value == null) remove(DRAFTS) else putString(DRAFTS, value) }
    override var kinds: String?
        get() = file.getString(KINDS, null)
        set(value) = file.edit { if (value == null) remove(KINDS) else putString(KINDS, value) }

    // A change that is waited for comes after all those that are not yet on the disk, also where nothing is in it.
    override suspend fun settle() = withContext(Dispatchers.IO) { file.edit(commit = true) {} }

    private companion object {
        const val DRAFTS = "drafts"
        const val KINDS = "kinds"
    }
}

/** All new work that is written on this phone and not known to have started, the one that was left last at the end. All windows of the app have the same, and it
 * is on the phone too, for when the system ends the app. Nothing here lets go of what was written: that is the computer's to take, or the person's. */
internal class StartDrafts(private val shelf: StartShelf, private val folder: File, private val scope: CoroutineScope) {
    private var written = shelf.rows
    private val all = mutableStateListOf<StartDraft>()
    val kept = StartKept.of(shelf.kinds)

    init {
        val rows = try { written?.let { JSONArray(it) } } catch (_: JSONException) { null }
        rows.objects(1_000).mapNotNullTo(all) { StartDraft.of(it, folder, scope) }
        // Files of words that are gone.
        val kept = all.mapTo(HashSet()) { it.id }
        folder.listFiles()?.filter { it.name !in kept }?.forEach { it.deleteRecursively() }
    }

    /** Writes down what is written, a moment after it was: for as long as the app runs. */
    fun follow() = scope.launch {
        snapshotFlow { rows() to kept.json().toString() }.collect { (rows, kinds) ->
            write(rows)
            shelf.kinds = kinds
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

    fun keep() {
        write(rows())
        shelf.kinds = kept.json().toString()
    }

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
    fun waiting(computer: String? = null, root: String? = null): StartDraft? = waits { (computer == null || it.computer == computer) && (root == null || it.source?.root == root) }

    /** The same for what goes by [key]. */
    fun waiting(key: String): StartDraft? = waits { it.key == key }

    /** The same for the clone into [folder] of [computer], whichever branch it was about. */
    fun cloning(computer: String, folder: String): StartDraft? =
        waits { it.computer == computer && (it.aim as? StartAim.Repository)?.put?.let { put -> put.parent != null && put.leaf != null && inFolder(put.parent, put.leaf) == folder } == true }

    /** The same for work without a project on [computer], in whichever folder. */
    fun loose(computer: String): StartDraft? = waits { it.computer == computer && it.aim is StartAim.Loose }

    private fun waits(which: (StartDraft) -> Boolean) = all.lastOrNull { it.page == null && (it.start == null || it.stray) && it.holds && which(it) }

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

    /** The computer told its list. Words that wait for a repository on its way there, or for a folder that was no project, are its project's once that is there: on that one's page they are
     * looked for. */
    fun listed(computer: String, listing: ProjectListing) {
        names.removeAll { held -> held.computer == computer && listing.workspaces.any { it.root == held.root && it.name.lowercase() == held.name } }
        val came = all.filter { it.page == null && it.start == null && it.computer == computer }.mapNotNull { draft -> draft.came(listing)?.let { draft to it } }
        for ((draft, item) in came) {
            val last = kept.project?.let { StartKey.of(it.computer, it.source?.root, it.aim) } == draft.key
            draft.came(item, computer)
            if (last) kept.take(draft)
            all.firstOrNull { it !== draft && it.page == null && it.start == null && it.key == draft.key }?.let { join(draft, it) }
        }
        if (came.isNotEmpty()) keep()
    }

    /** Both are for the same: none is written over. */
    private fun join(draft: StartDraft, before: StartDraft) {
        draft.join(before)
        all.remove(before)
        before.folder.deleteRecursively()
    }

    /** The names in a project, in small letters, that are not in the computer's list and yet some other start's than [besides]. */
    fun named(computer: String, root: String, besides: Starting): Set<String> {
        val now = System.currentTimeMillis()
        names.removeAll { it.until < now }
        return names.filter { it.computer == computer && it.root == root }.mapTo(HashSet()) { it.name } + all.mapNotNull { it.start }
            .filter { it !== besides && it.waits && it.order.computer == computer && it.order.source.root == root }.mapNotNull { it.called?.lowercase() }
    }

    /** Its page is gone, or shows another. It waits for the next time where something is written in it, together with what waits already for the same: none is written over. */
    fun left(draft: StartDraft) {
        // One that has come about is no longer among them, and its kind begins with nothing again.
        if (draft.start == null && draft in all) kept.take(draft)
        draft.page = null
        if (!all.remove(draft)) return
        if (draft.holds || draft.start != null) {
            draft.refused(null)
            draft.start?.renamed()
            if (draft.start == null) waiting(draft.key)?.let { join(draft, it) }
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
internal fun StartDraft.begin(words: String) { if (field.text.isEmpty()) write(words) }
