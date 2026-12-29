package com.bgnresearch.moonship

import androidx.compose.runtime.snapshotFlow
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.BaseList
import com.bgnresearch.moonship.bridge.BranchInEach
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.Shell
import com.bgnresearch.moonship.bridge.Started
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.startKeys
import com.bgnresearch.moonship.kit.Notice
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.takeWhile
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/* New work on its way to its computer: sent from its page, followed in the list until it is there or is known not to have come, and gone into
 * where its page still waits for it. Its words and files are the draft's until the computer, or the chat, has them. */

/** What a computer says where a name is another's: nothing was made then. */
private val TAKEN = setOf("That name is already in use here. Choose another workspace name.", "This branch or folder already exists. Choose another name.")
/** The same of one of several repositories, which it names; and what it says behind it where something of the try could not be taken back. */
private const val TAKEN_IN = " already. Write another name"
private const val LEFT = " is still in "
/** What it says where it does not know itself what came of it. */
private val UNSURE = setOf("The result is uncertain. Refresh before trying again.",
    "Could not confirm the change. Refresh and check this computer before trying again.")
/** What it says of the branches of a project that has none yet. */
internal const val NO_COMMIT = "Make the first commit before creating a workspace."

/** The name was another's, and nothing is left of the try: the next one is tried. What is left is said. */
internal fun nameIsTaken(words: String) = words in TAKEN || TAKEN_IN in words && LEFT !in words

/** The name is taken: another one is tried. */
private class NameTaken(val words: String) : Exception(words)
/** Why nothing was started, in words. */
internal class StartRefused(val words: String) : Exception(words)
/** No answer came: it may have started all the same. */
internal class StartUnsure : Exception()

/** Why something was not done: in the computer's own words, else in the app's. */
private fun Fleet.why(error: Exception): String = error.remoteWords()?.let(::visibleText) ?: app.getString(error.projectMessage())

/** The same of a start. */
internal fun Fleet.saidOf(error: Exception): String = when (error) {
    is StartUnsure -> app.getString(R.string.new_work_unsure)
    is StartRefused -> visibleText(error.words)
    else -> why(error)
}

/** The computer's words in this phone's language. */
internal fun Fleet.inWords(words: String): String =
    EngineWords.of(app, app.resources.configuration.locales[0].language)?.sentences(words) ?: words

/** Sends what is written on [page], as it stands [now]. The page stays in front and goes over into the session once that is there; a row stands in the list
 * meanwhile. */
internal fun Fleet.send(page: NewWork, now: StartNow) {
    val draft = page.draft
    val host = now.there?.let { lookup(it.id) } ?: return
    val order = now.order() ?: return
    if (locked || !now.ready || page.sent != null || page.opening) return
    remembers(now, draft, host)
    if (order.tab && now.sharesFolder) return openTab(page, order, host)
    val before = draft.start
    // Sent once more as it was, where nobody knows of the first time: what that one started, if it did, is what this one is for.
    val first = before?.takeIf { it.unsure && order.ask.same(it.order.ask) }
    before?.let(::giveUp)
    val start = Starting(draft, order, first?.before ?: host.projects.listing.workspaces.mapTo(HashSet()) { it.id })
    if (first != null) {
        start.called = first.called
        start.asked = first.asked
    }
    start.watched = this
    draft.sent(order.ask)
    draft.start = start
    page.sent = start
    starts.add(start)
    app.starts.keep()
    page.went(start)
    host.scope.launch { begin(start, first, host) }
}

/** What was started from a page that stayed is there: it is said in passing, with the way to it. */
internal fun Fleet.tellsStarted(start: Starting, terminal: Int, host: Computer) {
    if (!start.stays) return
    start.stays = false
    notices.say(Notice(app.getString(R.string.start_started, visibleText(start.name)), action = app.getString(R.string.open), tag = "start-started") { host.scope.launch { go(host, terminal, start.order.standIn) } })
}

/** How it is started here is how the next one is, where the computer does not say that. */
internal fun Fleet.remembers(now: StartNow, draft: StartDraft, host: Computer) {
    if (now.canChat) draft.chat?.let { opensChats = it }
    if (host.projects.listing.lastStart?.always == null) settings.file.edit { putString(LAST_AGENT + host.id, now.agent) }
}

/** The agent this phone started last on a computer that tells no default, by the computer's id. */
internal const val LAST_AGENT = "agent."

/** Opens what nothing was written for as a tab of its folder. The page stays until the tab is there, and says why where it does not open. */
private fun Fleet.openTab(page: NewWork, order: StartOrder, host: Computer) {
    val draft = page.draft
    draft.start?.let(::giveUp)
    val opening = host.beginOpening() ?: return
    page.opening = true
    host.scope.launch {
        try {
            val item = folder(order, host)
            val terminal = if (order.agent.isEmpty()) ProjectDirectory(host::answerTo).open(item.id) else host.openWords(listOf(order.program) + order.choice, item)
            launch { host.projects.refresh() }
            host.awaitOpened(terminal, order.program.startsWith("chat:"))
            if (panel === page && !locked && opening.current) go(host, terminal, order.standIn)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            val why = why(error)
            if (page.draft === draft && draft.page === page) draft.refused(why)
            else notices.say(Notice(inWords(why), failed = true, tag = "new-work-refused"))
        } finally {
            opening.finish()
            page.opening = false
        }
    }
}

/** Into the session of [terminal], with a word on who started there in another's place. */
private suspend fun Fleet.go(host: Computer, terminal: Int, standIn: StandIn?) {
    show(host)
    host.selectOpened(terminal)
    if (standIn == null) return
    withTimeoutOrNull(5_000) { snapshotFlow { host.selected == terminal }.first { it } }
    say(standIn, host, terminal)
}

private suspend fun Fleet.begin(start: Starting, first: Starting?, host: Computer) {
    val keeper = host.profile.keeper
    try {
        val made = make(start, host)
        // Started anew the computer counts its Terminals from the first again: the list says which one it is.
        if (!has(host, keeper)) throw StartUnsure()
        if (made.warning.isNotBlank()) notices.say(Notice(inWords(visibleText(made.warning)), failed = true, tag = "new-work-warning"))
        came(start, made.terminal, host)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        // Not asked for once more, it may have started the first time still.
        start.unsure = error is StartUnsure || first != null && first.asked == start.asked
        start.failure = saidOf(error)
        if (start.unsure) watch(start, host)
        // Where its page still waits, the words are in the field again, with why.
        start.draft.page?.takeIf { it.sent === start }?.sent = null
        app.starts.keep()
        host.projects.refresh()
    }
}

/** The computer is still this window's, with the Terminals it had. */
private fun Fleet.has(host: Computer, keeper: String?) = host in saved && host.profile.keeper == keeper

/** A failed or uncertain start is another's place now, or nobody's: it leaves the list. One that may have started keeps its name for as long: what comes up under it is
 * no other one's. */
internal fun Fleet.giveUp(start: Starting) {
    starts.remove(start)
    if (start.waits) app.starts.holds(start)
    start.unsure = false
    start.watched = null
    if (start.draft.start === start) start.draft.start = null
}

/** The person takes a start that failed out of the list, and its words with it where they are not on the page. What it gives brings both back; null where it was not there
 * any more. */
internal fun Fleet.dismiss(start: Starting): (() -> Unit)? {
    val at = starts.indexOf(start)
    if (at < 0) return null
    val draft = start.draft
    val unsure = start.unsure
    giveUp(start)
    if (draft.page == null) app.starts.drop(draft)
    return back@{
        // Sent anew from its page meanwhile, it stands there already.
        if (draft.start != null) return@back
        val host = lookup(start.order.computer)
        if (host != null) {
            draft.start = start
            start.watched = this
            starts.add(at.coerceAtMost(starts.size), start)
            if (unsure) {
                start.unsure = true
                watch(start, host)
            }
        }
        app.starts.again(draft)
    }
}

// It is there.

internal suspend fun Fleet.came(start: Starting, terminal: Int, host: Computer, words: Boolean = true) {
    start.failure = null
    start.unsure = false
    start.made = terminal
    if (words) start.draft.keys.went(if (start.draft.unchanged) "" else start.draft.words)
    app.starts.holds(start)
    start.sending = start.order.byLine
    tellsStarted(start, terminal, host)
    host.scope.launch { host.projects.refresh() }
    host.scope.launch { enter(start, terminal, host) }
    host.scope.launch {
        // The words went with it, or go now that its chat is there. Those that were changed since are the person's.
        val said = !start.order.byLine || firstMessage(start, terminal, host, copy = !words)
        start.sending = false
        if (start.draft.start === start) start.draft.start = null
        if (said && words) app.starts.end(start.draft) else app.starts.keep()
    }
    // Its row stands until the list has one for what it started.
    withTimeoutOrNull(2_000) { snapshotFlow { start.stands(host.projects.listing, host.sessions::containsKey) }.first { it } }
    starts.remove(start)
}

private enum class Gate { Waits, Open, Closed, Lost }

/** Goes into what was started where its page still waits for it, once it can be shown as the page shows it, with what was said; while a sheet or another place is in
 * front, or the app is away, once it is not. Who left the page stays where they are. */
internal suspend fun Fleet.enter(start: Starting, terminal: Int, host: Computer) {
    val keeper = host.profile.keeper
    fun page() = start.draft.page?.takeIf { it.sent === start }
    host.awaitOpened(terminal, start.order.program.startsWith("chat:"))
    withTimeoutOrNull(10_000) { snapshotFlow { start.sending && page() != null }.first { !it } }
    val gate = snapshotFlow {
        val page = page()
        when {
            page == null -> Gate.Closed
            !has(host, keeper) -> Gate.Lost
            panel === page && !locked && host.interactive && !host.openingTerminal -> Gate.Open
            else -> Gate.Waits
        }
    }.first { it != Gate.Waits }
    if (gate == Gate.Open) go(host, terminal, start.order.standIn) else page()?.sent = null
}

/** A chat's first message with its files, once the chat is there: said, or left in the chat's own field with why it was not. False where the chat never came or is gone:
 * then the words are still those of new work. A chat found in the list may be another one's of the same name: nothing goes behind what was said in it. With [copy] the
 * draft keeps its files. */
private suspend fun Fleet.firstMessage(start: Starting, terminal: Int, host: Computer, copy: Boolean): Boolean {
    val order = start.order
    val room = room(terminal, host)
    val refused = room?.refused
    if (room == null || refused != null) {
        start.draft.page?.takeIf { it.sent === start }?.sent = null
        notSaid(refused ?: app.getString(R.string.new_work_no_chat))
        return false
    }
    val words = order.words.replace("\u0000", "").trim()
    val files = place(order.files, room.writing.folder, copy)
    for ((name, key) in order.keys?.all.orEmpty()) room.writing.keys.gives(name, key)
    // Nobody knows how far they came before the app was closed: they wait in the chat's own field.
    if (order.apart) {
        room.writing.bring(words, files)
        return true
    }
    if (start.found && room.items.any { it.kind == "user" || it.kind == "turn" || !it.turn.isNullOrEmpty() }) {
        room.writing.bring(words, files)
        notSaid(app.getString(R.string.new_work_begun))
        return true
    }
    val mark = room.writing.first(words, files)
    host.scope.launch {
        val left = snapshotFlow { room.outbox.firstOrNull { it.once == mark } }.first { it == null || it.why != null } ?: return@launch
        if (host.chat(terminal) !== room) return@launch
        room.writing.recall(left)
        notSaid(left.why.orEmpty())
    }
    return true
}

private fun Fleet.notSaid(why: String) =
    notices.say(Notice(app.getString(R.string.new_work_not_said, inWords(visibleText(why))), failed = true, tag = "first-message"))

/** The chat that Terminal [terminal] holds, once it is there and says what was said in it. A setup runs in it first, and an agent can be slow to start: a minute and a
 * half, of which only the time counts in which the computer is reached. None where the Terminal is gone, or the computer was started anew. */
private suspend fun Fleet.room(terminal: Int, host: Computer): ChatRoom? {
    val keeper = host.profile.keeper
    var left = COMING
    var seen = false
    while (left > 0) {
        if (!has(host, keeper)) return null
        if (host.interactive) {
            left -= STEP
            if (terminal in host.sessions) seen = true else if (seen) return null
            val room = host.chat(terminal)
            if (room != null) {
                room.attach()
                if (room.ready || room.refused != null) return room
            }
        }
        delay(STEP)
    }
    return null
}

private const val COMING = 90_000L
private const val STEP = 200L

/** The files lie where the chat keeps its own from now on. One that is gone from this phone is left out. */
private suspend fun place(files: List<ChatFile>, folder: File, copy: Boolean): List<ChatFile> = withContext(Dispatchers.IO) {
    files.mapNotNull { file ->
        val target = File(folder.apply { mkdirs() }, UUID.randomUUID().toString() + "-" + file.name.replace('/', '_'))
        try {
            if (copy || !file.file.renameTo(target)) file.file.copyTo(target)
            ChatFile(file.name, file.type, file.size, target, file.image)
        } catch (_: IOException) {
            null
        }
    }
}

// Asking for it.

private suspend fun Fleet.make(start: Starting, host: Computer): Started {
    val order = start.order
    // A computer is taken for one of before 0.16 only once its list has said so: one that is still on its way is waited for, a few seconds at most.
    withTimeoutOrNull(5_000) { snapshotFlow { host.projects.awaited }.first { !it } }
    val shares = host.projects.listing.sharedWorkspaces
    val here = order.place == StartPlace.Folder || order.place == StartPlace.Row
    if (here && !shares) return Started(ProjectDirectory(host::answerTo).open(order.source.id), "", "")
    val task = firstTask(order, host)
    val agent = order.program.ifEmpty { null }
    if (!here && order.source.hasGit) {
        val read = try {
            ProjectDirectory(host::answerTo).bases(order.source.id)
        } catch (error: LinkException) {
            // Without a commit it works in the project's own folder.
            if (error.remoteWords() == NO_COMMIT) BaseList(emptyList()) else throw error
        }
        StartSeveral.of(StartBranches(host.id, order.source, read), order.source, host.projects.listing.primary(order.source.root), order.ask.ticks, order.place)?.let {
            val each = inEach(it, order.ask.ticks?.on != null, host)
            return attempt(start, host) { name -> this.start(order.source.id, name, null, latest = false, agent, task, order.choice, each) }
        }
        val bases = read.bases
        val base = (order.place as? StartPlace.From)?.let { bases.named(it.name) } ?: bases.mainOne().takeIf { order.place == StartPlace.Main }
        if (base != null) return attempt(start, host) { name ->
            this.start(order.source.id, name, base.key, latest = order.tasks, agent, task, order.choice)
        }
        if (bases.isNotEmpty() || !shares) throw StartRefused(app.getString(R.string.new_work_branch_gone))
    }
    val item = folder(order, host)
    return attempt(start, host) { name -> this.start(item.id, name, null, latest = false, agent, task, order.choice) }
}

/** The branch in each of [several] repositories that gets it: which they are, where the start is to say so ([named]), and what it starts from in those where that is not
 * their default branch, as each has its branches now. */
private suspend fun Fleet.inEach(several: StartSeveral, named: Boolean, host: Computer): BranchInEach {
    val from = several.taking.mapNotNull { one ->
        val name = one.chosen ?: return@mapNotNull null
        val base = one.here?.takeIf { it.name == name } ?: ProjectDirectory(host::answerTo).bases(one.asks).bases.named(name)
            ?: throw StartRefused(app.getString(R.string.new_work_branch_gone_in, visibleText(one.name)))
        one.id to base.key
    }
    return BranchInEach(if (named) several.taking.map { it.id } else null, from)
}

/** The workspace whose folder new work shares. Where the list has a project by its branches alone, its own folder is taken into it first. */
private suspend fun folder(order: StartOrder, host: Computer): WorkspaceInfo {
    val source = order.source
    if (order.place != StartPlace.Folder || source.folder == source.root) return source
    fun own() = host.projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.root == source.root && it.folder == source.root }
    own()?.let { return it }
    host.projects.take(ProjectDirectory(host::answerTo).add(source.root))
    return own() ?: throw LinkException(Failure.Invalid)
}

/** The first message as the computer is told it: the words, and for an agent in its Terminal the paths its files got there behind them, as they stand there after a
 * drop. Nothing is made where one does not get there. A chat gets its files with its first message, once it is there. */
internal suspend fun Fleet.firstTask(order: StartOrder, host: Computer): String? {
    if (!order.task || order.byLine) return null
    val words = order.told
    // Its computer has the keys that they name first.
    order.keys?.let { ProjectDirectory(host::answerTo).startKeys(it.token, it.all) }
    if (order.files.isEmpty()) return words
    val paths = try {
        val files = host.files()
        order.files.map { file ->
            val path = withContext(Dispatchers.IO) {
                file.file.inputStream().use { stream -> withContext(Dispatchers.Main.immediate) { files.upload(stream, file.size, file.name) } }
            }
            Shell.pathForPaste(path)
        }
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        throw StartRefused(app.getString(R.string.new_work_nothing_started, inWords(why(error))))
    }
    val whole = (listOf(words).filter(String::isNotEmpty) + paths).joinToString(" ")
    if (StartOrder.long(whole)) throw StartRefused(app.getString(R.string.new_work_long))
    return whole
}

/** Only a name that is taken is tried again: nothing was made then. The name is given here, by the computer's own rule, so that what came of a start without an answer is
 * told from what came of another one. */
private suspend fun Fleet.attempt(start: Starting, host: Computer, ask: suspend ProjectDirectory.(String) -> Started): Started {
    val root = start.order.source.root
    val refused = HashSet<String>()
    var why = TAKEN.first()
    // Sent before without an answer, it goes under the same name: where the computer has that one, it is still at the first, or was.
    start.called?.takeIf { start.named }?.let { name ->
        val since = start.asked
        try {
            return sure(start, name, host, ask)
        } catch (taken: NameTaken) {
            why = taken.words
            turnedUp(start, since, host)?.let { return Started(it, "", "") }
            refused += name.lowercase()
        }
    }
    // Every name in the list, and any that another start here has or may come up under. Others may be sent while this one is asked for.
    fun used() = host.projects.listing.workspaces.filter { it.root == root }.mapTo(HashSet()) { it.name.lowercase() } + app.starts.named(host.id, root, start)
    for (name in WorkName.tries(start.order.words, used() + refused)) {
        if (name.lowercase() in used()) continue
        try {
            return sure(start, name, host, ask)
        } catch (taken: NameTaken) {
            why = taken.words
        }
    }
    throw StartRefused(why)
}

/** Asks for it under [name]. What the computer says is an answer; where the line ended or was silent, it may have started it all the same, and is known again by that
 * name. */
private suspend fun Fleet.sure(start: Starting, name: String, host: Computer, ask: suspend ProjectDirectory.(String) -> Started): Started {
    val (called, asked) = start.called to start.asked
    start.asks(name)
    // On the phone first: the app may be ended before the answer is here.
    app.starts.settle()
    var went = false
    val api = ProjectDirectory { request ->
        val bridge = host.bridge?.takeIf { host.interactive } ?: throw LinkException(Failure.Offline)
        went = true
        bridge.request(request)
    }
    try {
        return api.ask(name)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        if (!went) {
            start.called = called
            start.asked = asked
            throw error
        }
        val words = error.remoteWords() ?: throw StartUnsure()
        throw if (nameIsTaken(words)) NameTaken(words) else if (words in UNSURE) StartUnsure() else StartRefused(words)
    }
}

/** The Terminal of what words sent once more had started the first time, at [since]: their name is taken, and the computer may be at it still. None where it was something
 * else that had the name. */
private suspend fun turnedUp(start: Starting, since: Long, host: Computer): Int? {
    while (true) {
        val listing = try {
            ProjectDirectory(host::answerTo).list()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            null
        } ?: throw StartUnsure()
        host.projects.take(listing)
        start.listed(listing)?.let { item ->
            val terminal = item.terminals.firstOrNull()
            start.found = terminal != null
            return terminal
        }
        if (System.currentTimeMillis() - since > Starting.LONGEST) return null
        delay(2_000)
    }
}

// Where no answer came.

/** A start no answer came to stands in the list as one that failed until the computer lists what it started after all, or does not have it for so long that it did not
 * start. */
internal fun Fleet.watch(start: Starting, host: Computer) {
    host.scope.launch {
        delay((start.asked + Starting.LONGEST + 1_000 - System.currentTimeMillis()).coerceAtLeast(0))
        if (start.unsure) host.projects.refresh()
    }
    host.scope.launch {
        val before = host.projects.told
        var fate: Starting.Fate = Starting.Fate.Open
        snapshotFlow { start.unsure to host.projects.told }.takeWhile { (unsure, told) ->
            // A list from before this one was asked for does not tell that it did not start.
            fate = if (!unsure) Starting.Fate.Open else start.fate(host.projects.listing).takeUnless { it == Starting.Fate.Never && told == before } ?: Starting.Fate.Open
            unsure && fate == Starting.Fate.Open
        }.collect {}
        when (val now = fate) {
            Starting.Fate.Open -> Unit
            Starting.Fate.Never -> {
                start.unsure = false
                start.failure = app.getString(R.string.new_work_never)
                app.starts.keep()
            }
            is Starting.Fate.Came -> {
                // The page that has its words in the field, as they went, goes in.
                val words = start.draft.unchanged
                start.found = true
                if (words) start.draft.page?.sent = start
                came(start, now.terminal, host, words)
            }
        }
    }
}

/** The starts nobody saw the end of, of the last time the app ran or of a window that is gone: they stand in the list again. Without their computer the words are words
 * like any others. */
internal fun Fleet.restoreStarts() {
    for (start in app.starts.lost()) {
        val host = lookup(start.order.computer)
        if (host == null) {
            start.draft.start = null
            continue
        }
        if (start.order.begin != null || start.order.loose != null) {
            resume(start, host)
            continue
        }
        start.watched = this
        if (start.unsure) {
            start.failure = app.getString(R.string.new_work_unsure)
            watch(start, host)
        }
        starts.add(start)
    }
}

/** This window goes: its starts are nobody's until the next one sees them. */
internal fun Fleet.leaveStarts() {
    for (start in starts) start.draft.let { draft -> if (draft.start === start) draft.start = Starting.of(start.json(), draft) }
    starts.clear()
    app.starts.keep()
}

/** The computer [host] is gone, and with it what was on its way there: what was written is there to be sent elsewhere. */
internal fun Fleet.forgetStarts(host: Computer) {
    for (start in starts.filter { it.order.computer == host.id }) {
        starts.remove(start)
        start.unsure = false
        start.draft.page?.takeIf { it.sent === start }?.sent = null
        if (start.draft.start === start) start.draft.start = null
    }
    app.starts.keep()
}
