package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.clearText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.BeginOrder
import com.bgnresearch.moonship.bridge.Begun
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.ComingNow
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LastStart
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.RepositoryPlace
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.Shell
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.begin
import com.bgnresearch.moonship.bridge.beginFile
import com.bgnresearch.moonship.bridge.coming
import com.bgnresearch.moonship.bridge.comingDone
import com.bgnresearch.moonship.bridge.comingStop
import com.bgnresearch.moonship.bridge.startKeys
import com.bgnresearch.moonship.bridge.without
import com.bgnresearch.moonship.kit.Notice
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/* What the button does where the list does not have the project yet. The whole order goes to the computer it is for, which makes, brings or adds the project and starts in it what
 * was written, once, whether or not this phone is still there. A line that was lost is no answer: the computer is asked again under the same key, and tells what became of it. */

/** Sends what stands on [page], as [view] has it. The page stays in front and goes over into the session once that is there, or stands on what was only made. */
internal fun Fleet.send(page: NewWork, view: StartView) {
    val host = view.there?.let { lookup(it.id) } ?: return
    if (locked || !view.ready || page.sent != null || page.opening) return
    val order = view.order(ChatRoom.deviceName(app)) ?: return
    page.quiet()
    val begin = order.begin
    when {
        begin == null && order.loose == null -> send(page, view.now)
        begin?.kind == BeginOrder.Kind.Add && !host.projects.listing.begins -> addFirst(page, begin.folder, starts = view.verb.starts, host)
        begin != null && begin.start == null -> make(page, begin, host)
        else -> {
            remembers(view.now, page.draft, host)
            begin(page, order, host)
        }
    }
}

/** Asks [host] for [order] until it answers. */
private suspend fun Fleet.ask(order: BeginOrder, key: String, host: Computer, until: Long = System.currentTimeMillis() + Starting.LONGEST): Begun = untilTold(host, until) { begin(key, order) }

/** Asks [host] for something that it does once for its key, until it answers: a line that was lost is no answer, and the next one asks again. */
internal suspend fun <T> Fleet.untilTold(host: Computer, until: Long, ask: suspend ProjectDirectory.() -> T): T {
    var went = false
    while (host in saved && System.currentTimeMillis() < until) {
        if (host.interactive) try {
            return ProjectDirectory(host::answerTo).ask()
        } catch (error: LinkException) {
            when (error.failure) {
                Failure.Remote -> throw StartRefused(error.remoteWords().orEmpty())
                Failure.Overflow -> throw StartRefused(app.getString(R.string.new_work_long))
                Failure.Offline, Failure.Ended, Failure.Timeout, Failure.Channel -> went = true
                else -> throw error
            }
        }
        withTimeoutOrNull(1_000) { snapshotFlow { host.interactive }.first { !it } }
        withTimeoutOrNull(5_000) { snapshotFlow { host.interactive || host !in saved }.first { it } }
    }
    throw if (went) StartUnsure() else LinkException(Failure.Offline)
}

/** Makes, brings or adds a project and starts nothing: the page stays, on what is there then. */
private fun Fleet.make(page: NewWork, order: BeginOrder, host: Computer) {
    val draft = page.draft
    val on = draft.key
    // Something else may be on the page by then: this is no answer to that.
    fun stands() = page.draft === draft && draft.key == on && page.sent == null
    page.opening = true
    draft.refused(null)
    host.scope.launch {
        try {
            val begun = ask(order, draft.key(order), host)
            draft.answered()
            finds.changed(host.id)
            if (begun.warning.isNotBlank()) warn(begun.warning)
            if (begun.coming) {
                if (stands()) page.cloning(begun.folder)
                host.projects.refresh()
            } else host.listed(begun.folder)?.let { if (stands()) page.made(host.id, it, begun.note(order.kind)) }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            val why = saidOf(error)
            if (error !is StartUnsure) draft.answered()
            if (stands()) draft.refused(why) else startRefused(why)
        } finally {
            page.opening = false
        }
    }
}

/** On a computer of before orders a folder is added by itself, and what [starts] in it is started as in any other project. */
private fun Fleet.addFirst(page: NewWork, folder: String, starts: Boolean, host: Computer) {
    val draft = page.draft
    val on = draft.key
    page.opening = true
    draft.refused(null)
    host.scope.launch {
        try {
            val before = host.projects.listing.workspaces.mapTo(HashSet()) { it.id }
            val listing = ProjectDirectory(host::answerTo).add(folder)
            host.projects.take(listing)
            val item = added(listing, before, folder) ?: throw LinkException(Failure.Invalid)
            if (page.draft !== draft || draft.key != on) return@launch
            page.made(host.id, item, StartNote.Added)
            page.opening = false
            if (starts) send(page, page.view)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            val why = saidOf(error)
            if (page.draft === draft && draft.key == on) draft.refused(why) else startRefused(why)
        } finally {
            page.opening = false
        }
    }
}

/** The project that the folder at [path] became: a row that was not there [before]; or where it was one already, the row whose folder ends as was typed, the shortest of several. */
internal fun added(listing: ProjectListing, before: Set<String>, path: String): WorkspaceInfo? {
    val rows = listing.workspaces.filter { it.id.isNotEmpty() }
    rows.firstOrNull { it.id !in before }?.let { return it }
    // A home folder is known there alone: what stands behind its sign is the end of the folder.
    val typed = path.trim().trimEnd('/').removePrefix("~").ifEmpty { "/" }
    return rows.filter { (it.folder.trimEnd('/') + "/").endsWith(typed.trimEnd('/') + "/") }.minByOrNull { it.folder.length }
}

/** The project in [folder] as the computer lists it, once it does. */
internal suspend fun Computer.listed(folder: String): WorkspaceInfo? {
    fun its() = projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.folder == it.root && it.root == folder }
    its()?.let { return it }
    try {
        ProjectDirectory(::answerTo).list()?.let(projects::take)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        projects.refresh()
    }
    return withTimeoutOrNull(5_000) { snapshotFlow { its() }.first { it != null } }
}

private fun Begun.note(kind: BeginOrder.Kind) = when (kind) {
    BeginOrder.Kind.New -> if (!git) StartNote.MadePlain else if (commit) StartNote.Made else StartNote.MadeBare
    BeginOrder.Kind.Clone -> StartNote.Cloned
    BeginOrder.Kind.Add -> StartNote.Added
}

// With what starts in it.

/** Sends [order] with what was written. Its words and files stay on this phone until the computer has them. */
private fun Fleet.begin(page: NewWork, order: StartOrder, host: Computer) {
    val draft = page.draft
    draft.start?.let(::giveUp)
    val start = Starting(draft, order, host.open(order.loose))
    start.key = order.begin?.let(draft::key)
    start.watched = this
    draft.sent(order.ask)
    draft.start = start
    page.sent = start
    app.starts.keep()
    page.went(start)
    host.scope.launch { if (order.loose != null) without(start, order.loose, host) else bring(start, host) }
}

/** The Terminals that are open in a folder without a project. */
private fun Computer.open(loose: String?): Set<String> = if (loose == null) emptySet() else projects.listing.temps.filter { it.folder == loose }.flatMap { it.terminals }.mapTo(HashSet()) { it.toString() }

private suspend fun Fleet.bring(start: Starting, host: Computer, until: Long = System.currentTimeMillis() + Starting.LONGEST) {
    val order = start.order.begin ?: return
    try {
        // On the phone first: the app may be ended before the answer is here.
        app.starts.settle()
        // The keys that its words name are there first: said once more after a line that was lost they do nothing twice.
        start.order.keys?.let { keys -> untilTold(host, until) { startKeys(keys.token, keys.all) } }
        val begun = ask(order, start.key ?: return, host, until)
        start.draft.answered()
        finds.changed(host.id)
        val terminal = begun.terminal ?: return stands(start, begun, host)
        start.taken = true
        if (begun.warning.isNotBlank()) warn(begun.warning) else said(begun, order, host)?.let { notices.say(Notice(it, tag = "new-work-made")) }
        entered(start, terminal, host)
        files(start, host)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        fell(start, error)
        if (start.unsure) host.scope.launch {
            // As soon as it is reached it tells what became of it.
            snapshotFlow { !start.unsure || host.interactive }.first { it }
            if (start.unsure) bring(start, host)
        } else host.projects.refresh()
    }
}

/** The project stands, and what was to start in it does not: its page is on that project from now on, with all that was written and why. */
private suspend fun Fleet.stands(start: Starting, begun: Begun, host: Computer) {
    val draft = start.draft
    val item = host.listed(begun.folder)
    val page = draft.page
    if (item != null && draft.start === start) {
        if (start.draft.aim is StartAim.New) app.starts.kept.used(StartKind.New)
        draft.name.clearText()
        if (page != null) page.made(host.id, item, begun.note(start.order.begin?.kind ?: BeginOrder.Kind.Add)) else draft.choose(item, host.id)
    }
    fell(start, StartRefused(inWords(visibleText(begun.warning)).ifEmpty { app.getString(R.string.start_stands) }))
    // Its words are for that project now: another try is one of its own there.
    if (draft.start === start) {
        draft.start = null
        draft.refused(start.failure)
        app.starts.keep()
    }
}

/** What was made or added for what starts there, said in passing over the session. */
private fun Fleet.said(begun: Begun, order: BeginOrder, host: Computer): String? {
    val words = when (order.kind) {
        BeginOrder.Kind.New -> if (!begun.git) R.string.start_made_plain else if (begun.commit) R.string.start_made else R.string.start_made_bare
        BeginOrder.Kind.Add -> R.string.start_added
        BeginOrder.Kind.Clone -> return null
    }
    return app.getString(words, visibleText(abbreviate(begun.folder)), BranchWords.on(visibleText(host.profile.name), app.resources.configuration.locales[0].language == "tr"))
}

/** It is there: its page goes over into it, and what was written is its computer's now. */
private fun Fleet.entered(start: Starting, terminal: Int, host: Computer) {
    start.failure = null
    start.unsure = false
    start.made = terminal
    start.draft.keys.went(if (start.draft.unchanged) "" else start.draft.words)
    when {
        start.draft.aim is StartAim.New -> app.starts.kept.used(StartKind.New)
        start.draft.aim is StartAim.Loose -> app.starts.kept.used(StartKind.None)
    }
    tellsStarted(start, terminal, host)
    host.scope.launch { host.projects.refresh() }
    host.scope.launch { enter(start, terminal, host) }
}

/** It did not start, or nobody knows: the words are in the field of their page again, with why. Who has gone on to something else is told in passing. */
private fun Fleet.fell(start: Starting, error: Exception) {
    val seen = start.draft.page?.takeIf { it.sent === start }
    start.unsure = error is StartUnsure
    start.failure = saidOf(error)
    seen?.sent = null
    app.starts.keep()
    if (seen == null || panel !== seen) startRefused(start.failure.orEmpty())
}

/** Brings the files of a first message, which waits for them there. They stay on this phone until the computer has them. */
private suspend fun Fleet.files(start: Starting, host: Computer) {
    val key = start.key
    val order = start.order
    if (key != null) for ((name, file) in order.names.zip(order.files)) {
        var tries = 0
        while (true) {
            if (host !in saved) return
            snapshotFlow { host.interactive || host !in saved }.first { it }
            try {
                val files = host.files()
                val path = withContext(Dispatchers.IO) { file.file.inputStream().use { stream -> withContext(Dispatchers.Main.immediate) { files.upload(stream, file.size, name) } } }
                ProjectDirectory(host::answerTo).beginFile(key, name, path)
                break
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                // A line that is down is waited for; what the computer refuses three times it does not take.
                if (host.interactive && ++tries >= 3) {
                    notices.say(Notice(app.getString(R.string.start_file_lost, visibleText(name), visibleText(host.profile.name), saidOf(error)), failed = true, tag = "new-work-file"))
                    break
                }
                delay(1_000)
            }
        }
    }
    if (start.draft.start === start) start.draft.start = null
    app.starts.end(start.draft)
}

// Without a project.

/** Work in a [folder] that is no project's: an agent with what was written for it, or a Terminal. */
private suspend fun Fleet.without(start: Starting, folder: String, host: Computer) {
    val order = start.order
    try {
        val task = firstTask(order, host)
        // It is known again by the one Terminal that is new there.
        start.asks(order.name)
        app.starts.settle()
        var went = false
        val started = try {
            ProjectDirectory { request ->
                val bridge = host.bridge?.takeIf { host.interactive } ?: throw LinkException(Failure.Offline)
                went = true
                bridge.request(request)
            }.without(folder, order.program.ifEmpty { null }, order.choice, task)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            if (!went) {
                start.called = null
                throw error
            }
            throw error.remoteWords()?.let(::StartRefused) ?: StartUnsure()
        }
        if (started.warning.isNotBlank()) warn(started.warning)
        // Where no agent takes the words they are its name.
        if (!order.asks && order.words.isNotBlank()) host.bridge?.submit(Request.rename(started.terminal, WorkName.of(order.words)))
        app.starts.kept.used(StartKind.None)
        came(start, started.terminal, host)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        fell(start, error)
        if (start.unsure) watch(start, host) else host.projects.refresh()
    }
}

/** The orders nobody saw the end of, of the last time the app ran: the computer is asked what became of each, or gets the files it still waits for. */
internal fun Fleet.resume(start: Starting, host: Computer) {
    start.watched = this
    when {
        start.taken -> host.scope.launch { files(start, host) }
        start.order.begin != null -> host.scope.launch { bring(start, host, Long.MAX_VALUE) }
        start.unsure -> {
            start.failure = app.getString(R.string.new_work_unsure)
            watch(start, host)
        }
    }
}

// A clone.

/** Stop beside "Cloning…". It is done once the computer says so; one that comes too late changes nothing. */
internal fun Fleet.stop(page: NewWork, coming: Coming, host: Computer) {
    if (!finds.stop(host.id, coming.id)) return
    host.scope.launch {
        try {
            val late = ProjectDirectory(host::answerTo).comingStop(coming.id)
            if (!late) {
                page.stopped()
                // Everything that was written for it is on the page still.
                ProjectDirectory(host::answerTo).comingDone(coming.id)
            }
            finds.changed(host.id)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            startRefused(saidOf(error))
        } finally {
            finds.stopped(host.id, coming.id)
            host.projects.refresh()
        }
    }
}

/** The clone that the chat waits for, as its computer's list tells of it. */
internal val ChatRoom.coming: Coming? get() = host.projects.listing.coming.firstOrNull { it.terminal == terminal }

/** Stop in the chat that waits for its clone. The page it was begun on is there again, with all that was written since; where the list does not tell of the clone its own program stops it. */
internal fun Fleet.stop(room: ChatRoom) {
    val host = room.host
    val coming = room.coming ?: return room.halt()
    if (!finds.stop(host.id, coming.id)) return
    host.scope.launch {
        try {
            val late = ProjectDirectory(host::answerTo).comingStop(coming.id)
            finds.changed(host.id)
            if (!late) back(coming, host)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            startRefused(saidOf(error))
        } finally {
            finds.stopped(host.id, coming.id)
            host.projects.refresh()
        }
    }
}

/** A clone in the list was pressed: its chat, or the page that waits for it. One that did not come gives its page back, with all that was written for it. */
internal fun Fleet.open(coming: Coming, host: Computer) {
    if (locked || host !in saved) return
    val terminal = coming.terminal
    if (coming.state == Coming.State.Failed) {
        host.scope.launch { back(coming, host) }
        return
    }
    if (terminal != null) return show(host, terminal)
    val aim = (StartWorld.thing(host.id, coming) as? StartThing.Repository)?.aim ?: return
    val draft = newWork?.draft?.takeIf { it.start == null && it.computer == host.id && it.key == StartKey.of(aim.place) }
        ?: app.starts.cloning(host.id, coming.folder) ?: app.starts.waiting(StartKey.of(aim.place)) ?: app.starts.begin()
    if ((draft.aim as? StartAim.Repository)?.place?.origin != aim.place.origin) draft.choose(aim, host.id)
    present(draft, keyboard = false)
}

/** The clone that a person stands at, in its chat or where its Terminal is to be. */
internal class StandsAt {
    private var at: Pair<Int, String>? = null

    /** [front] is the Terminal one looks at, of those that are [there]. The clone that did not come although nobody stopped it: its Terminal is gone, and its page is to stand there again. Whoever
     * stops one has its page, and nobody else. */
    fun sees(front: Int?, there: Set<Int>, coming: List<Coming>): Coming? {
        coming.firstOrNull { it.terminal != null && it.terminal == front && it.state != Coming.State.Failed }?.let {
            at = it.terminal!! to it.id
            return null
        }
        val (terminal, id) = at ?: return null
        val one = coming.firstOrNull { it.id == id }
        val failed = one?.takeIf { it.state == Coming.State.Failed }
        // Over for them too where they went elsewhere while it was there, or it goes on in its folder.
        if (failed != null || terminal in there && (front != terminal || one == null)) at = null
        return failed?.takeIf { !it.stopped }
    }
}

/** Brings the page of such a clone back by itself, with all that was written. */
@Composable
internal fun WatchClones(fleet: Fleet, host: Computer) {
    val stands = remember(host) { StandsAt() }
    val coming = host.projects.listing.coming
    val front = host.selected.takeIf { host.visible }
    val there = host.sessions.keys.toSet()
    LaunchedEffect(coming, front, there) { stands.sees(front, there, coming)?.let { host.scope.launch { fleet.back(it, host) } } }
}

/** The page of that very clone, with its address, its branch and everything that was written since, in order. Only once it is on this phone does the computer let go of it. */
internal suspend fun Fleet.back(coming: Coming, host: Computer, front: Boolean = true) {
    val told = try {
        ProjectDirectory(host::answerTo).coming(coming.id)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        return startRefused(saidOf(error))
    }
    val draft = app.starts.back(newWork, coming, told, startWorld(), host.id) ?: return
    if (draft.page == null && front) present(draft, keyboard = false)
    app.starts.settle()
    try {
        ProjectDirectory(host::answerTo).comingDone(coming.id)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        // It is told once more, and is the same then.
    }
    host.projects.refresh()
}

/** What was asked for with a clone that did not come [on] its computer, and all that was written for it, as a draft of that very repository: the one on the [page] where that waited for
 * it, or whichever has words for the same. What the page has for something else is left alone. */
internal fun StartDrafts.back(page: StartPage?, coming: Coming, told: ComingNow, world: StartWorld, on: String): StartDraft? {
    val ask = StartAsk.of(coming, told, on, world.site(on)?.listing?.profiles.orEmpty()) { name -> world.sites.firstOrNull { it.name == name }?.id } ?: return null
    val key = StartKey.of(on, null, ask.aim)
    val shown = page?.draft?.takeIf { it.start == null && page.sent == null && (it.key == key || it.clones(on, coming.folder)) }
    val draft = shown ?: cloning(on, coming.folder) ?: waiting(key) ?: begin()
    draft.back(ask, told.order?.start?.awaits.orEmpty().map { it.name })
    if (shown != null) page.stopped()
    return draft
}

/** Whether these words are for the clone into [folder]. */
internal fun StartDraft.clones(on: String, folder: String) =
    computer == on && (aim as? StartAim.Repository)?.put?.let { put -> put.parent != null && put.leaf != null && inFolder(put.parent, put.leaf) == folder } == true

/** What was asked for with a clone that did not come, and what was written for it, as its computer tells it. [named]: which of this phone's computers is called so. */
internal fun StartAsk.Companion.of(coming: Coming, told: ComingNow, on: String, profiles: List<AgentProfile>, named: (String) -> String?): StartAsk? {
    val order = told.order
    val address = order?.address?.ifEmpty { null } ?: coming.address
    val place = (RepositoryPlace.pasted(address) ?: RepositoryPlace.of(coming.address) ?: return null)
        .let { it.copy(branch = order?.branch?.ifEmpty { null } ?: it.branch, pull = order?.pull ?: it.pull) }
    val start = order?.start
    val agent = start?.agent
    val profile = profiles.firstOrNull { one -> agent == AgentStarts.program(one, true) || agent == AgentStarts.program(one, false) }
    val aim = StartAim.Repository(place, address.takeIf { it != "https://${place.origin}.git" && it != place.origin }.orEmpty(), StartPut(coming.folder.over, coming.folder.leaf),
        order?.from?.let { from -> named(from.computer)?.let { StartFrom(it, from.root) } }, told.why.ifEmpty { coming.why }, told.detail.ifEmpty { coming.detail })
    return StartAsk(words = told.said.ifEmpty { listOfNotNull(start?.words) }.filter(String::isNotBlank).joinToString("\n\n") { it.trim() }.ifEmpty { start?.name.orEmpty() }, computer = on,
        agent = agent?.let { profile?.id ?: it.removePrefix("chat:").removePrefix("agent:") }, chat = agent?.takeIf(String::isNotEmpty)?.startsWith("chat:"),
        model = start?.takeIf { it.model.isNotEmpty() || it.effort.isNotEmpty() || it.plain }?.let { ModelPick(it.model, it.effort) },
        place = if (order?.place == LastStart.Place.Branch) StartPlace.Main else if (order?.place == LastStart.Place.Folder) StartPlace.Folder else null, aim = aim, there = (start?.files.orEmpty() + told.files).distinct())
}

// What is said of it.

internal fun Fleet.warn(words: String) = notices.say(Notice(inWords(visibleText(words)), failed = true, tag = "new-work-warning"))
internal fun Fleet.startRefused(words: String) = notices.say(Notice(inWords(words), failed = true, tag = "new-work-refused"))
