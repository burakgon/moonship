package com.bgnresearch.moonship

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Bundle
import android.os.PowerManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Tailnet
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.Notices
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/** A tool may retain its live session while its own local preview is
 * open. Leaving that preview for an unrelated page closes the owner too. */
internal interface PrivatePanel {
    fun hide()
    fun keeps(overlay: Panel?) = false
}

/** A page or a sheet of the app. Its state lives in the class, its screen only draws it: `FramePages.kt` says which screen that is, and
 * how the page stands in the frame. */
internal sealed interface Panel : StackPage {
    data object Computers : Panel { override val subject get() = "computers" }
    data object Tailscale : Panel { override val subject get() = "tailscale" }
    data object Add : Panel
    data object Settings : Panel { override val subject get() = "settings" }
    data object KeyBar : Panel
    data object Alerts : Panel { override val subject get() = "alerts" }
    data object Terms : Panel
    class Manage(val host: Computer) : Panel { override val subject get() = host }
    class Details(val host: Computer) : Panel
    class Why(val host: Computer) : Panel
    class Diagnostics(val host: Computer) : Panel
}

/** A sheet drawn over the screen it was opened from. */
internal interface Overlay : Panel { override val lies get() = true }

internal sealed class TaskPanel : Panel, Closeable {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    var busy by mutableStateOf(false)
        private set
    var problem by mutableStateOf<Int?>(null)
    /** Nothing answered the last time. */
    var silent by mutableStateOf(false)
        private set
    /** And this phone was not in the person's Tailscale network then: once it is, that is tried again ([GoesOn]). */
    var waits = false
    private var operation: kotlinx.coroutines.Job? = null

    fun cancelTask() { operation?.cancel() }

    fun run(onError: (Exception) -> Unit = { problem = it.failure().message() }, block: suspend () -> Unit) {
        if (busy) return
        busy = true
        problem = null
        silent = false
        waits = false
        operation = scope.launch {
            try {
                block()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                silent = error.failure().silent
                onError(error)
            } finally {
                busy = false
            }
        }
    }

    override fun close() { scope.cancel() }
}

/** The host and terminal are pinned when the user opens an action. An ID
 * alone cannot distinguish a replaced computer or a restarted Keeper. */
internal data class Target(val session: Session, val link: Long = session.host.connectionId) {
    val id get() = session.id
    val host get() = session.host
    val valid get() = host.connectionId == link && host.interactive && host.sessions[id] === session && !session.closing
    val selected get() = valid && session.active
    fun check() { if (!valid) throw LinkException(Failure.Conflict) }
}

/** The computers, what is open in each place, and what the person last did. It outlives the activity, which Android makes anew at every
 * turn, fold and change of the theme; what has to outlive the process too goes into [kept]. */
internal class Fleet(application: Application, private val kept: SavedStateHandle) : AndroidViewModel(application) {
    val app = application as MoonshipApp
    val settings get() = app.settings
    val saved = mutableStateListOf<Computer>()
    /** What this phone reaches through its computers. */
    val network = FleetNetwork(this)
    /** Moonship and the agents on them, brought up to date. */
    val updates = FleetUpdates(this)
    /** The MCP servers of their agents, and which computer has which. */
    val mcp = FleetMcp(this)
    private val stacks = PlaceStacks<Panel> { (it as? Closeable)?.close() }
    /** The list of Tasks, made when its place is first chosen and kept from then on. */
    var taskList by mutableStateOf<TasksPage?>(null)
        private set
    /** The place chosen in the bar or the rail. */
    var tab by mutableStateOf(HomeTab.Agents)
        private set
    /** What is in front in this place: a page, or a sheet over it. */
    val panel: Panel? get() = stacks.front(tab)?.page
    /** The page under a sheet. */
    val below: Panel? get() = stacks.page(tab)?.page
    /** The page and the sheet in front as the frame draws them, each under a key of its own; and the keys of all there are. */
    internal val pageEntry get() = stacks.page(tab)
    internal val sheetEntry get() = stacks.front(tab)?.takeIf { it.page.lies }
    internal val pageKeys get() = stacks.keys
    /** A page lies under the one in front, so there is a way back to it. */
    internal val deep get() = stacks.deep(tab)
    /** Whether the page about [subject], or one that was gone to from it, is open in this place. */
    fun shows(subject: Any) = stacks.pages(tab).any { it.subject == subject }
    /** What is open in [place], the one in front last. */
    internal fun pages(place: HomeTab): List<Panel> = stacks.pages(place)
    var search by mutableStateOf("")
    /** The one list of all computers: its order, its drawers, and what each told last. */
    val list = ListStore(this)
    /** The pages that run in the answers of its chats. */
    val drawn = PageDeck()
    /** The computer the list shows alone, by its id; all of them where none. */
    var listOnly by mutableStateOf<String?>(null)
    /** New work on its way, shown in the list from the first moment, and what did not start. */
    val starts = mutableStateListOf<Starting>()
    /** What the page of new work asked the computers, for the next one. */
    val finds = StartFindings()
    /** The computers a person had connected from that page: that it goes on is said there at once. */
    val dialed = mutableStateListOf<String>()
    /** Counts what the user did, so a start only takes them along if nothing else happened. */
    var moves = 0L
        private set
    /** The list was put away from beside a session, and the rail with it. It stays as it was left, over a fold, a turn and an end of the app, and so does the
     * column at the other side ([panelOpen]), which nobody sees before it was opened once, and what that shows ([panelOf]). */
    var listAway by mutableStateOf(settings.file.getBoolean("listAway", false))
        private set
    /** The list is away now: with no session in front it is there, whatever was left. */
    val alone get() = listAway && selected != null && tab.holdsWork
    private var column by mutableStateOf(settings.file.getBoolean("panelOpen", false))
    var panelOpen: Boolean
        get() = column
        set(value) {
            if (value == column) return
            column = value
            settings.file.edit { putBoolean("panelOpen", value) }
        }
    var panelFiles by mutableStateOf(false)
    private var columnOf by mutableStateOf(settings.file.getString("panelOf", null) ?: "changes")
    /** What a wide screen's third column shows (0.31): changes, pull, about or files. */
    var panelOf: String
        get() = columnOf
        set(value) {
            if (value == columnOf) return
            columnOf = value
            settings.file.edit { putString("panelOf", value) }
        }
    /** How the frame divides the window now. */
    var frame by mutableStateOf(FramePlan())
    /** What the app has to say in passing, in one line over the foot of whatever is open. */
    val notices = Notices()
    var searchFocus by mutableStateOf(false)
    var selected by mutableStateOf<Computer?>(null)
        private set
    /** The one in front, or in the list the one whose session was left last: what a person begins there goes on from that. */
    val latest get() = selected ?: left?.takeIf { it in saved }
    private var left by mutableStateOf<Computer?>(null)
    var loaded by mutableStateOf(false)
        private set
    var notice by mutableStateOf<Int?>(null)
    /** Words for an agent, while the person is asked which one gets them. */
    var handed by mutableStateOf<WordsForAgent?>(null)
    var locked by mutableStateOf(settings.locked)
        private set
    private var visible = false
    private var allowAutomatic = true
    private var lastNetwork: Network? = null
    private val connectivity = application.getSystemService(ConnectivityManager::class.java)
    private val power = application.getSystemService(PowerManager::class.java)
    private val listener = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = changed()
        override fun onLost(network: Network) = changed()
        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) = changed()
        /** Android keeps the network from an app that is out of sight, and gives it back a moment after the app is in front again. */
        override fun onBlockedStatusChanged(network: Network, blocked: Boolean) {
            if (!blocked) changed()
        }
        private fun changed() {
            viewModelScope.launch { refreshNetwork() }
        }
    }
    private val battery = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == PowerManager.ACTION_POWER_SAVE_MODE_CHANGED) refreshNetwork()
        }
    }
    private val conserving get() = connectivity?.isActiveNetworkMetered == true || power?.isPowerSaveMode == true
    /** What was in front as Android let the app go, until the computers are read. */
    private var before: Bundle? = null
    /** The computer that was in front then, and was connected. */
    private var again: Computer? = null
    /** Computers that another one put on this phone since, and that have yet to be connected. */
    private val came = mutableListOf<Computer>()

    private fun refreshNetwork() {
        val next = connectivity?.activeNetwork
        val changed = next != lastNetwork
        lastNetwork = next
        app.tailnet.network(connectivity?.getLinkProperties(next)?.interfaceName.orEmpty())
        if (changed) app.moved(away = false)
        val limited = conserving
        saved.forEach { it.network(next != null, limited, changed) }
    }

    init {
        settings.file.settleForm()
        before = kept.get<Bundle>(KEPT)
        kept.setSavedStateProvider(KEPT, ::keep)
        viewModelScope.launch {
            app.profiles.collect { values ->
                if (values == null) return@collect
                val old = saved.toList()
                for (host in old) if (values.none { it.id == host.id }) {
                    gone(host)
                    host.close()
                    saved.remove(host)
                }
                for (item in values) {
                    val host = lookup(item.id)
                    if (host != null) host.adopt(item) else add(item).let { if (loaded) came += it }
                }
                // Without a computer there is one page, whatever place its last one was removed in.
                if (old.isNotEmpty() && values.isEmpty()) home()
                if (!loaded) {
                    // Some computers are reached that way alone.
                    app.tailnet.begin()
                    loaded = true
                    restoreStarts()
                }
                restore()
                automatic()
            }
        }
        // Once the app is in the person's Tailscale network, nobody waits for the next try.
        viewModelScope.launch {
            Tailnet.state.map { it.stands == Tailnet.Stands.On }.distinctUntilChanged().collect { there ->
                if (there) saved.forEach { it.network(connectivity?.activeNetwork != null, conserving, true) }
            }
        }
        connectivity?.registerDefaultNetworkCallback(listener)
        ContextCompat.registerReceiver(application, battery, IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED),
            ContextCompat.RECEIVER_NOT_EXPORTED)
    }

    private var lastAlert = 0L

    /** A short sound, never speech, when an agent waits or is done while the app is in front. */
    private fun alert(host: Computer, facts: com.bgnresearch.moonship.bridge.Facts) {
        val now = android.os.SystemClock.elapsedRealtime()
        // Out of sight the system says it, for as long as Android lets the app hear; where that is heard for good, [Lookouts] tell it.
        if (settings.alerts && !visible && !app.lookouts.listening) {
            val plan = host.sidebar.list?.plans?.get(facts.id)
            val kind = AlertKind.of(facts, plan) ?: return
            if (kind == AlertKind.Done && facts.id in host.sidebar.parents) return
            val chat = host.sidebar.chats[facts.id] ?: host.sidebar.talks[facts.id].orEmpty()
            app.alerts.show(AgentAlert(AlertPlace(host.id, facts.id, chat), kind, facts, plan), host.profile.name.takeIf { saved.size > 1 }, AlertDeed.Open)
        }
        if (!settings.alerts || !visible || locked || now - lastAlert < 2_000) return
        lastAlert = now
        try {
            android.media.ToneGenerator(android.media.AudioManager.STREAM_NOTIFICATION, 60)
                .apply { startTone(android.media.ToneGenerator.TONE_PROP_ACK, 160) }
                .also { tone -> viewModelScope.launch { kotlinx.coroutines.delay(400); tone.release() } }
        } catch (_: RuntimeException) {
            // No audio on this device right now.
        }
    }

    private fun add(item: Profile): Computer {
        val value = Computer(app, item, ::lookup)
        value.onAttention = { alert(value, it) }
        value.near = { name -> saved.firstOrNull { it.interactive && it.profile.name == name } }
        value.neighbours.onHeard = { answer, wishes, name -> network.heard(value, answer, wishes, name) }
        value.onEmptied = { emptied(value, it) }
        saved.add(value)
        list.watch(value)
        updates.watch(value)
        value.pageProfiles.watch()
        if (app.push.able) value.scope.launch { androidx.compose.runtime.snapshotFlow { value.interactive to value.connectionId }.collect { (here, _) -> if (here) app.push.reached(value) } }
        value.network(connectivity?.activeNetwork != null, conserving, false)
        value.foreground(visible && !locked)
        return value
    }

    fun lookup(id: String) = saved.firstOrNull { it.id == id }

    private fun automatic() {
        if (!loaded || !visible || locked) return
        val new = came.filter { it in saved && it.phase == Phase.Idle }
        came.clear()
        (if (allowAutomatic) saved.toList() else new).filter { (it.profile.automatic || it === again) && !it.needsLogin && !it.left }.forEach { it.start() }
        allowAutomatic = false
        again = null
    }

    /** What Android keeps of the app when it lets the process go: where the person was. The open tab is in the computer's own profile, and what was written for new work
     * is on the phone already: here it is by its name. */
    private fun keep(): Bundle = Bundle(before ?: Bundle().apply {
        putString("place", tab.name)
        putString("computer", selected?.id)
        putBoolean("wanted", selected?.wantsConnection == true)
        putString("only", listOnly)
        putString("work", newWork?.draft?.id)
    })

    private fun restore() {
        val was = before ?: return
        before = null
        listOnly = was.getString("only")?.takeIf { lookup(it) != null }
        selected = was.getString("computer")?.let(::lookup)
        again = selected?.takeIf { was.getBoolean("wanted") }
        // Also where another place is in front: its own still has it.
        was.getString("work")?.let(app.starts::byId)?.let { stacks.open(HomeTab.Agents, NewWork(this, it)) }
        // An app of before kept the words themselves, for whatever project they would be.
        was.getString("words")?.takeIf(String::isNotBlank)?.let { app.starts.begin().begin(it) }
        HomeTab.entries.firstOrNull { it.name == was.getString("place") }?.let(::choose)
        selected?.showWorkspace(tab.holdsWork)
    }

    fun foreground(value: Boolean) {
        if (value && !visible) app.moved(away = true)
        visible = value
        if (!value) {
            stacks.all.filterIsInstance<PrivatePanel>().forEach { it.hide() }
            app.drafts.flush()
            app.starts.keep()
            app.keepFiles()
            list.leave()
        } else list.front()
        if (!value && settings.locked) locked = true
        if (value) refreshNetwork()
        app.tailnet.front(this, value) { saved.any { it.phase == Phase.Online } }
        parting?.cancel()
        if (!value) app.glances.seen(saved)
        app.lookouts.front(value, saved)
        // Those that hear on are enough: two connections to each computer would only cost battery. So does one by the road, for on what somebody looks at both sides
        // say each second that they are there.
        if (!value) parting = viewModelScope.launch {
            kotlinx.coroutines.delay(PARTS)
            saved.forEach { if (app.lookouts.listening || it.onTheRoad) it.partsQuietly() }
        }
        saved.forEach { it.foreground(value && !locked) }
        automatic()
    }

    private var parting: kotlinx.coroutines.Job? = null
    private var window: Pair<Int, Int>? = null

    /** The app has a window of [size]. Each fold and each turn makes it anew, and so does another look. */
    fun window(size: Pair<Int, Int>) {
        if (window != null && window != size) saved.forEach(Computer::reshaped)
        window = size
    }

    fun attended() = saved.forEach(Computer::attended)

    fun unlock() {
        locked = false
        saved.forEach { it.foreground(visible) }
        automatic()
    }

    /** The place [place] comes to the front, with what was left open there. */
    fun choose(place: HomeTab) {
        if (place == tab) return
        moves++
        selected?.leaveOpening()
        // How long a row is to sleep is asked where the row is.
        ListFoot.snoozing = null
        if (place.stack != tab.stack) {
            stacks.pages(tab).forEach { (it as? PrivatePanel)?.hide() }
            selected?.selectedSession?.cancelInput()
        }
        if (place == HomeTab.Tasks && taskList == null) taskList = TasksPage(this)
        tab = place
        selected?.showWorkspace(place.holdsWork)
    }

    /** Lays a page or a sheet over what is open in this place. */
    fun open(value: Panel) {
        if (isFront(value)) return
        turnTo(value)
        stacks.open(tab, value)
    }

    /** Opens the page of a row in this place's own list, which stands beside it where there is room: in the stead of what is open there. */
    fun openRow(value: Panel) {
        if (isFront(value)) return
        turnTo(value)
        stacks.openRow(tab, value)
    }

    /** The updates of all computers, with those of [host] in sight. */
    fun openUpdates(host: Computer? = null) {
        val page = panel as? UpdatesPage ?: return open(UpdatesPage(this, host))
        page.at = host?.id
    }

    /** What [value] shows is in front already: a second press on what opened it changes nothing. */
    private fun isFront(value: Panel): Boolean {
        val front = panel ?: return false
        if (front != value && (value.subject == null || front.subject != value.subject)) return false
        if (front !== value) (value as? Closeable)?.close()
        return true
    }

    private fun turnTo(next: Panel) {
        if (next !is Overlay) moves++
        selected?.leaveOpening()
        // Whoever goes on to something else has done with the tab that closes.
        saved.forEach(Computer::finishClose)
        val previous = panel
        for (page in stacks.pages(tab)) if (page is PrivatePanel && (page === previous || page.keeps(previous)) && !page.keeps(next)) {
            page.hide()
        }
        selected?.selectedSession?.cancelInput()
    }

    /** What the system's Back does here; it leaves the app where [backs] says that there is nothing left to go back from. */
    fun back() {
        if (panel !is Overlay) moves++
        selected?.leaveOpening()
        if (stacks.back(tab)) return
        val host = selected?.takeIf { tab.holdsWork }
        when {
            host?.fullScreen == true -> host.full()
            // A list that was put away is back before anything is left.
            alone && frame.panes -> putList(away = false)
            host?.zoomed == true -> host.zoom()
            // Agents comes first, as the first of the places does on Android; beside a list the work stays open.
            tab != HomeTab.Agents && (host == null || frame.panes) -> choose(HomeTab.Agents)
            else -> leave()
        }
    }

    val backs: Boolean get() = panel != null || selected != null || tab != HomeTab.Agents

    /** Puts the list away from beside the session, and the rail with it, or brings both back. */
    fun putList(away: Boolean) {
        if (away == listAway) return
        listAway = away
        settings.file.edit { putBoolean("listAway", away) }
    }

    /** [page] has done its work and goes, wherever the person is by now; whether they were still on it. */
    fun close(page: Panel): Boolean {
        val front = panel === page
        if (front && page !is Overlay) moves++
        stacks.close(tab, page)
        return front
    }

    /** The pages open in this place go. */
    fun reset() {
        selected?.leaveOpening()
        leavePages(tab)
    }

    private fun leavePages(place: HomeTab) {
        stacks.pages(place).forEach { (it as? PrivatePanel)?.hide() }
        stacks.leave(place)
    }

    /** The session in front goes, with the pages over it: the list is in sight again. */
    fun leave() {
        moves++
        selected?.leaveOpening()
        leavePages(HomeTab.Agents)
        selected?.showWorkspace(false)
        left = latest
        selected = null
    }

    /** The list of the agents, and nothing open; what was left in another place is still there. */
    fun home() {
        moves++
        reset()
        choose(HomeTab.Agents)
        leave()
    }

    /** The search of the list, from a key: where the list stands beside the work, that stays open. */
    fun find() {
        putList(away = false)
        if (frame.panes) choose(HomeTab.Agents) else home()
        searchFocus = true
    }

    /** A computer's session comes to the front, at [terminal]. A place that shows no work gives way to Agents and keeps its pages. */
    fun show(host: Computer, terminal: Int? = null) {
        if (host !in saved) return
        moves++
        ListFoot.snoozing = null
        if (!tab.holdsWork) choose(HomeTab.Agents)
        reset()
        if (selected !== host) {
            selected?.showWorkspace(false)
            selected = host
            host.showWorkspace(true)
            settings.file.edit { putString("last", host.id) }
        }
        if (terminal != null) host.select(terminal)
    }

    /** Where a press on the app's icon leads, until it was gone there. */
    var fromIcon by mutableStateOf<IconLead?>(null)

    /** A link for new work that waits while the person says what becomes of the words on the page. */
    var linked by mutableStateOf<NewLink?>(null)

    /** Whether [host]'s session is what the person looks at: its place is in front and nothing lies over it. */
    fun inFront(host: Computer) = selected === host && tab.holdsWork && panel == null && !locked

    /** Where the person is. An answer that comes late acts only where they still are. */
    data class Spot(val place: HomeTab, val page: Panel?, val host: Computer?)
    val spot get() = Spot(tab, panel, selected)

    /** A page for the third column, or the one of the same thing that was left with words in it: a turn of the device takes the
     * column away for a while. */
    fun <P : Panel> take(page: P): P {
        @Suppress("UNCHECKED_CAST") // Only a page of the same kind has the same subject.
        return stacks.take(page) as P
    }
    fun putAside(page: Panel) = stacks.putAside(page)

    /** Shows "changes", "pull", "about" or "files" of the session in front in the third column; false where there is none now, and the
     * page opens over the session. */
    fun beside(what: String): Boolean {
        if (!frame.third || panel != null || !tab.holdsWork || selected?.fullScreen != false) return false
        panelOf = what
        panelOpen = true
        return true
    }

    fun connect(host: Computer) {
        if (host !in saved) return
        // Where nothing else leads there, the one in between is the one to sign in to.
        (host.takeUnless { it.online }?.gate ?: host).let {
            if (it.needsLogin && !it.online) {
                signIn(it)
                return
            }
        }
        arrive(host)
        // One that does not answer is tried again by itself, and for a person at once.
        if (!host.online && (!host.connecting || host.silent)) host.start()
    }

    /** What a computer that is being connected leads to: its session where that is on screen or it has nothing else, else the list. */
    private fun arrive(host: Computer) {
        moves++
        reset()
        when {
            // The computer on screen stays there: its workspace is what the person was looking at.
            selected === host || !host.profile.isBridge -> show(host)
            frame.panes -> choose(HomeTab.Agents)
            else -> home()
        }
    }

    fun signIn(host: Computer) {
        if (host.profile.endpoint.fingerprints.isEmpty()) open(Address(host))
        else open(SignIn(host.profile, host, hop = host.profile.jump?.let(::lookup)?.let(::AddressReview)))
    }

    fun forget(host: Computer) {
        val before = host.profile
        gone(host)
        host.part()
        settings.pass(listOfNotNull(before.installation), put = true)
        app.forget(host.id) { notice = R.string.doc_left_behind }
        network.left(before)
    }

    /** Nothing of a computer that is no more stays open, in no place. */
    private fun gone(host: Computer) {
        moves++
        forgetStarts(host)
        finds.forget(host.id)
        stacks.drop { it.computer === host }
        list.gone(host)
        if (selected === host) leave()
        if (listOnly == host.id) listOnly = null
    }

    fun dialer(profile: Profile, key: Credential? = null): Dialer {
        val jump = profile.jump?.let(::lookup)
        return Dialer(profile, key, jump?.profile, jump?.profile?.login)
    }

    /** New profiles are persisted only once the chosen transport proves
     * the target. Back or cancellation before then discards the form.
     * Without [prepared], see [reached], it is connected to as always. */
    fun accept(value: Profile, credential: Credential?, prepared: Connected?) {
        if (locked || !visible || !loaded || !value.valid) {
            prepared?.close()
            throw LinkException(Failure.Offline)
        }
        val greeting = prepared?.bridge?.greeting
        // It may be one that is here already, reached through another.
        val whole = if (greeting != null) app.joined(value.copy(installation = greeting.installation, keeper = greeting.keeper)) else value
        // A person did this: the computer is to know the phone from now on, also where that was removed there once.
        val profile = if (whole.isBridge) whole.copy(told = whole.told.copy(joins = true)) else whole
        val known = lookup(profile.id)
        val host = known ?: add(profile)
        if (known != null) {
            known.hangUp()
            known.adopt(profile)
        }
        app.update(profile, adding = true)
        settings.pass(listOfNotNull(profile.installation), put = false)
        arrive(host)
        host.start(credential, prepared)
    }

    override fun onCleared() {
        connectivity?.unregisterNetworkCallback(listener)
        app.unregisterReceiver(battery)
        leaveStarts()
        stacks.drop { true }
        drawn.close()
        taskList?.close()
        saved.forEach { it.close() }
    }

    private companion object {
        const val KEPT = "frame"
        /** What was being sent as the app was left has gone by then. */
        const val PARTS = 120_000L
    }
}
