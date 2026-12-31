package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.BytePipe
import com.bgnresearch.moonship.bridge.Capability
import com.bgnresearch.moonship.bridge.Greeting
import com.bgnresearch.moonship.bridge.RemoteFiles
import com.bgnresearch.moonship.bridge.Road
import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.DeviceGlance
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.GridSize
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.bridge.SSH
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.Turn
import com.bgnresearch.moonship.bridge.UpdateEntry
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.installedAgents
import java.io.Closeable
import kotlin.random.Random
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull

internal enum class Phase { Idle, Connecting, Verifying, Online, Recovering, Waiting, Stopped }

internal class Retry {
    var attempts = 0
        private set
    fun reset() { attempts = 0 }
    fun next(live: Long?, outage: Long?, conserving: Boolean, jitter: Int = Random.nextInt(101)): Long {
        if (live != null && live >= 1_000) attempts = 0
        val prior = attempts
        attempts = minOf(7, attempts + 1)
        if (prior == 0 && live != null) return 0
        val bound = when {
            outage == null -> 8_000
            outage < 8_000 -> 460
            outage < (if (conserving) 30_000 else 120_000) -> 1_500
            else -> 8_000
        }
        return minOf(8_000L, minOf(bound, 180 shl minOf(6, prior)).toLong() + jitter)
    }
}

internal class Computer(
    val app: MoonshipApp,
    initial: Profile,
    private val lookup: (String) -> Computer?,
) : Closeable {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    val id = initial.id
    var profile by mutableStateOf(initial)
        private set
    var phase by mutableStateOf(Phase.Idle)
        private set
    var keeperLoss by mutableStateOf<Pair<Long, Boolean>?>(null)
        private set
    var failure by mutableStateOf<Failure?>(null)
        private set
    /** Why the computer in between opened no way to this one, as it said it for a person. */
    var refusal by mutableStateOf<String?>(null)
        private set
    var link by mutableStateOf<Connected?>(null)
        private set
    var health by mutableStateOf(Health())
        private set
    var selected by mutableStateOf(initial.selected)
        private set
    var sidebar by mutableStateOf(Sidebar())
        private set
    var programs by mutableStateOf<List<String>>(emptyList())
        private set
    /** What each profile's plan had left when it was last read (0.25), by the profile's id: shown at once while it is asked
     * again. */
    val plans = mutableStateMapOf<String, com.bgnresearch.moonship.bridge.PlanReading>()
    /** The computer's Moonship as request 69 told it (0.31's More). */
    var coreVersion by mutableStateOf<String?>(null)
    /** Whether it has simulators or emulators to look at, as it last said, and which of them run. */
    var devices by mutableStateOf<DeviceGlance?>(null)
    /** The one of them that was looked at last. */
    var deviceInFront: String? = null
    /** Whether its Moonship can be asked for them, by the connection on which it said how new it is. */
    var devicesSaid: Pair<Long, Boolean>? = null
    /** The readings being asked now, by the id they are asked by, and how many times at once. */
    val askingPlans = mutableStateMapOf<String, Int>()
    private val steady = SteadyClock(app.settings.file, id)
    /** How far the computer's clock is from this phone's, in seconds, as it last said with its Sidebar. */
    val clockOffset: Long? get() = steady.last
    /** The same as it is held for the times that have to be one second here however often they are told ([SteadyClock]). */
    var clockAhead = 0L
        private set
    /** The models of each agent, by its program, asked once a connection ([modelsOf]). */
    val modelLists = mutableStateMapOf<String, List<com.bgnresearch.moonship.bridge.AgentModel>>()
    var modelsOf = -1L
    var notice by mutableStateOf<Int?>(null)
    var visible by mutableStateOf(false)
        private set
    var background by mutableStateOf(true)
        private set
    /** A sign-in comes back to it by way of this phone, in whose browser the person is meanwhile: it stays connected, and is reached again, also out of sight. */
    var awaited = false
    private val rests get() = background && !awaited
    var wantsConnection by mutableStateOf(false)
        private set
    /** The person disconnected it: it is not in the list, and is not reached by itself, until they connect it again. This phone keeps that. */
    var left by mutableStateOf(app.settings.file.getBoolean(leftName(id), false))
        private set
    val sessions = mutableStateMapOf<Int, Session>()
    val projects = WorkspaceLibrary(this)
    val ships = ShipBook(this)
    val agents = AgentBook(this)
    val conversations = ConversationBook(this)
    val board = ListBoard(this)
    val sleeping = SleepBook(this)
    val joins = Joins(this)
    val schedule = TaskBook(this)
    val versions = VersionBook(this)
    /** Its Moonship is being updated, or was a moment ago: where it is not reached meanwhile it comes back by itself ([FleetUpdates]). */
    var renews by mutableStateOf(false)
    val browser = WebBrowser(this)
    val pageProfiles = PageProfiles(this)
    val pages = PageWays(this)
    val standby = Standby(this)
    val neighbours = Neighbourhood(this)
    val facts = mutableStateMapOf<Int, Facts>()
    var expanded by mutableStateOf(false)
        private set
    var zoomed by mutableStateOf(false)
        private set
    var fullScreen by mutableStateOf(false)
        private set
    var connectionId by mutableLongStateOf(0L)
        private set
    var hasLogin by mutableStateOf(initial.login != null)
        private set
    var onAttention: (Facts) -> Unit = {}
    /** The Terminals whose conversation is on its way into a project from here, or back. */
    val turning = mutableStateListOf<Int>()
    /** The computer that this phone calls so, while it is connected to it. */
    var near: (name: String) -> Computer? = { null }

    /** The attention tone for Terminal [id] as it is now, unless it was muted on the computer, or its plan stopped it and it goes on by
     * itself at the reset. */
    private fun attend(id: Int) {
        val value = facts[id] ?: return
        if (StatusHold.muted(id, sidebar)) return
        if (StatusHold.rings(value, sidebar.list?.plans?.get(id), System.currentTimeMillis() / 1000)) onAttention(value)
    }
    /** A Status of `error` that waits for the Sidebar answer that may name its plan's stop (0.29). */
    internal val hold = StatusHold()
    var workspaceOpening by mutableStateOf(false)
    private var temporary: Credential? = null
    private var connection: Job? = null
    private var probe: Job? = null
    private var verificationAt: Long? = null
    private var replacement: Job? = null
    private var upgrade: Job? = null
    private var applyingTransport = false
    var revoking by mutableStateOf(false)
        private set
    var revocationUnconfirmed by mutableStateOf(false)
        private set
    private var directRetry = DirectRetry()
    private val sense = RoadSense()
    /** By what the road leads there now: an address, or the relay that hands on what this phone and the computer say to each other. */
    var roadBy by mutableStateOf<String?>(null)
        private set
    /** No way leads from the one to the other yet. */
    val overRelay get() = onTheRoad && roadBy?.startsWith("http") == true
    val onTheRoad get() = link?.direct?.road != null
    private var enrollment: Job? = null
    var enrolling by mutableStateOf(false)
        private set
    private var tools: Login? = null
    private val toolsLock = Mutex()
    private var automaticAttempt = false
    private val retry = Retry()
    private var focused: Int? = null
    private val looked = Looked()
    private var openedAt = 0L
    private var liveSince: Long? = null
    private var lostAt: Long? = null
    private var connectedBefore = false
    private var pathReady = true
    var constrained = false
        private set
    private var currentRoute: String? = null
    private var lastRawId = 0
    private val recent = ArrayDeque<Int>()
    private var shouldFit = false
    private var opening by mutableStateOf<Opening?>(null)
    val openingTerminal get() = opening != null
    private var sliding: PaneSlide? = null
    private var visibleViews = emptySet<Int>()
    var pendingClose by mutableStateOf<PendingClose?>(null)
        private set
    private var retired = false

    val selectedSession get() = selected?.let(sessions::get)
    val bridge get() = link?.bridge

    /** The chats of this computer's Terminals, kept across Bridges so that each comes back with what it holds. */
    private val rooms = HashMap<Int, ChatRoom>()
    /** Those that were opened here. */
    val openChats: Collection<ChatRoom> get() = rooms.values

    /** The chat Terminal [id] holds, if the Sidebar names one. */
    fun chat(id: Int): ChatRoom? = sidebar.chats[id]?.let { room(id, it, follows = false) }

    /** The conversation that goes on in Terminal [id], as a chat. One that ended stays for as long as something written for it has not gone. */
    fun talk(id: Int): ChatRoom? {
        if (id in sidebar.chats) return null
        val chat = sidebar.talks[id] ?: return rooms[id]?.takeIf { it.follows && (it.writing.unsaid || it.inTerminal.changes) }
        return room(id, chat, follows = true)
    }

    /** What was said in Terminal [id]'s chat and has not gone goes on this connection, also where nobody looks at that chat now. */
    private fun sayUnsent(id: Int) {
        val chat = sidebar.named(id) ?: return
        if (kept(chat).sends) (this.chat(id) ?: talk(id))?.attach()
    }

    private fun kept(chat: String) = ChatKeep.of(app, profile.id, chat, profile.keeper)

    /** What was written in a chat and never sent, where its tab was closed meanwhile: the person can still take the words. */
    var unsent by mutableStateOf<String?>(null)

    private fun room(id: Int, chat: String, follows: Boolean): ChatRoom {
        val before = rooms[id]
        if (before != null && before.chat == chat && before.follows == follows) return before
        val room = ChatRoom(this, id, chat, follows)
        if (before != null) {
            room.takeOver(before, over = !holds(before.chat))
            leave(before)
        }
        rooms[id] = room
        return room
    }

    /** Whether a Terminal here holds the conversation [chat]. */
    private fun holds(chat: String) = chat in sidebar.chats.values || chat in sidebar.talks.values

    /** Its Terminal is gone, or holds another conversation. What was written for this one and never sent is in its field again where another
     * Terminal holds it; where none does, the person can still take the words. */
    private fun leave(room: ChatRoom) {
        room.kept.leaves()
        room.close()
        room.shelf.clear()
        // The computer was started anew, and its chats come back as their programs do, maybe much later: what was said waits for that.
        if (room.keeper != profile.greeting) return
        scope.launch {
            delay(NAMED)
            if (holds(room.chat)) return@launch
            val words = room.closed()
            if (!told.remove(room.chat)) tellUnsent(words)
        }
    }

    /** What was said in a chat while there was no connection, and the chat was closed before the app was opened again: nobody was told yet. */
    private fun tellLost() {
        val token = connectionId
        val run = profile.keeper ?: return
        scope.launch {
            delay(NAMED)
            if (token == connectionId) for (chat in ChatKeep.said(ChatPreferences(app), profile.id, run)) if (!holds(chat) && rooms.values.none { it.chat == chat })
                tellUnsent(kept(chat).stopped(app.getString(R.string.chat_not_sent)))
        }
    }

    private fun tellUnsent(words: String?) {
        if (words != null) unsent = listOfNotNull(unsent, words).joinToString("\n\n")
    }

    /** Whether a conversation that goes on in its Terminal opens as a chat here: as it was last chosen, a chat until then. */
    private var talksAsChats: Boolean
        get() = app.settings.file.getBoolean("talks-chats.$id", true)
        set(value) = app.settings.file.edit { putBoolean("talks-chats.$id", value) }

    private fun enterTalk(session: Session) = session.talk.enter(session.id in sidebar.talks, talksAsChats)

    /** The person shows the conversation that goes on in [session] as a chat, or its Terminal. Nothing of it is stopped,
     * and nothing goes to the computer. */
    fun showTalk(session: Session, asChat: Boolean) {
        if (session.talk.chat == asChat) return
        session.talk.choose(asChat)
        talksAsChats = asChat
        // Its search is over with it; a command that is being written waits for the way back.
        if (asChat) { session.keyboard = false; session.closeFind() } else hide(session)
    }

    /** What is said in the conversation is still taken by it while its Terminal is in view. */
    private fun hide(session: Session) { rooms[session.id]?.takeIf { it.follows && !it.writing.goes }?.close() }

    /** The conversation in the Terminal in view ended: it shows as itself. */
    fun endTalk(session: Session) {
        session.talk.end()
        hide(session)
    }

    val online get() = phase == Phase.Online
    val interactive get() = online && !background && !retired
    val inFront get() = visible && !background && !retired
    /** The computer can be told how large a Terminal is here: also while it has yet to say that the line still goes. */
    val takesSizes get() = inFront && bridge?.active == true
    /** How often it was tried in vain since it was here, or since somebody wanted it last: a person, or the computer in between that reaches it now. */
    private var misses by mutableIntStateOf(0)
    private val dials get() = reachedFor(phase, misses, failure, waits = gate != null)
    /** It is reached for now. One that waits for the computer in between is so only while that is reached for itself. */
    val connecting get() = dials && awaits?.dials != false || renews && !online && wantsConnection
    /** It was tried and does not answer. It is tried again all the same. */
    val silent get() = !online && wantsConnection && misses > 0 && !renews
    val canUseSSH get() = profile.endpoint.fingerprints.isNotEmpty() && hasLogin
    val canUseFiles get() = link?.fileAccess == true || link?.through == null && canUseSSH
    val canUseDirect get() = profile.entries.isNotEmpty()
    val group: Pane?
        get() {
            val id = selected ?: return null
            if (!expanded || fullScreen || zoomed) return Pane.Terminal(id)
            val tree = sidebar.rows.firstOrNull { id in it.ids } ?: return Pane.Terminal(id)
            return tree.groupFor(id)
        }
    /** This phone has what it takes to reach it by itself. */
    private val reachable get() = profile.own && (hasLogin || (profile.access != null || profile.link != null) && profile.route != Route.SSH)
    val needsLogin get() = profile.own && !reachable && profile.through.isEmpty()

    /** The computers in between, each with the way over it. */
    private val hops get() = profile.through.mapNotNull { via -> lookup(via.by)?.takeIf { it !== this }?.let { via to it } }
    /** It knows this phone no more: it was removed there, or its leave to come in without a sign-in is over. */
    val forgot get() = if (online) link?.through == null && neighbours.forgot else failure == Failure.Forgotten || failure == Failure.Expired
    /** Others can be reached over this one: it is here by itself, and knows this phone. */
    val carries get() = interactive && profile.isBridge && link?.through == null && bridge != null && !neighbours.forgot
    /** The computer that this one is reached over now, or would be where nothing else leads to it. */
    val hop get() = (link?.via?.by ?: profile.through.firstOrNull()?.by?.takeIf { !profile.own })?.let(lookup)
    /** The computer in between without which nothing leads here now. */
    val gate get() = hops.firstOrNull()?.second?.takeIf { link == null && !reachable && hops.none { (_, hop) -> hop.carries } }
    /** The same where this one is waited for: that one says what is the matter. */
    val awaits get() = gate?.takeIf { wantsConnection }

    private fun ways() = hops.filter { (_, hop) -> hop.carries }.mapNotNull { (via, hop) -> hop.way(via) }

    /** The way over this computer to one that it is connected with. */
    private fun way(to: Via): WayOver? {
        val link = link ?: return null
        return WayOver(to, link.direct, link.login?.ssh, { dialer().ssh(link.host) }, { app.phone.known().id })
    }

    /** The ways that are being tried now, or were last. */
    private var tried = emptySet<Via>()

    init {
        // A computer in between came or went.
        if (initial.isBridge) scope.launch {
            snapshotFlow { hops.map { (via, hop) -> Triple(via, hop.carries, hop.wantsConnection || hop.phase != Phase.Idle) } }.collect { stand ->
                tried = tried.filterTo(HashSet()) { via -> stand.any { (one, here, _) -> one == via && here } }
                val over = link?.via
                when {
                    // A person disconnected the one that this one is reached over: that is no way any more.
                    over != null -> if (stand.any { (via, _, wanted) -> via.leads(over.by, over.name) && !wanted }) failed(Failure.Ended)
                    stand.any { (via, here, _) -> here && via !in tried } -> wake()
                }
            }
        }
    }

    /** A computer in between is here again, or reaches this one now: it goes on without a press on Connect. Not where a person disconnected it, nor where they have
     * to say first that they know it was started anew. */
    fun wake() {
        if (retired || rests || link != null || ways().isEmpty()) return
        when {
            phase == Phase.Stopped -> if (failure != Failure.Keeper) start()
            wantsConnection -> {
                misses = 0
                reconnect(0)
            }
        }
    }

    private fun now() = SystemClock.elapsedRealtime()
    private fun elapsed() = now() - openedAt
    private val transport get() = link?.let { if (it.through != null) LinkTransport.Through else if (it.direct != null) LinkTransport.Direct else LinkTransport.SSH }

    fun record(kind: LinkEvent, duration: Long? = null) {
        health = health.record(kind, transport ?: return, now(), duration)
    }

    fun diagnostics() = health.summary(
        now(), transport, sessions.values.count { it.acceptsInput }, bridge?.pendingWrites ?: 0,
    )


    fun dialer(value: Profile = profile, key: Credential? = temporary ?: value.login, ways: List<WayOver> = emptyList()): Dialer {
        val jump = value.jump?.let(lookup)
        return Dialer(value, key, jump?.profile, jump?.let { it.temporary ?: it.profile.login }, ways, sense)
    }

    fun adopt(saved: Profile) {
        if (profile == saved || retired) return
        val refreshStandby = profile.standby != saved.standby || profile.alternate != saved.alternate
        val same = profile.endpoint == saved.endpoint && profile.mode == saved.mode &&
            profile.installation == saved.installation && profile.keeper == saved.keeper &&
            profile.jump == saved.jump && profile.proxy == saved.proxy &&
            profile.direct == saved.direct && profile.login == saved.login &&
            profile.route == saved.route && profile.session == saved.session
        if (!same) {
            hangUp()
            clearSessions()
            temporary = null
            selected = saved.selected
        }
        if (profile.access != saved.access) revocationUnconfirmed = false
        val new = saved.through.any { it !in profile.through }
        profile = saved
        hasLogin = saved.login != null || temporary != null
        if (refreshStandby) {
            cancelAlternative()
            standby.reset()
            standby.update()
        }
        // The way that it is reached over was taken back: it goes on over another one where there is one.
        val over = link?.via
        if (over != null && saved.through.none { it.leads(over.by, over.name) }) failed(Failure.Ended)
        else if (new) wake()
    }

    fun change(value: Profile) {
        require(value.id == id && value.valid)
        adopt(value)
        app.update(value)
    }

    private fun persist(value: Profile) {
        if (value == profile || retired || app.profiles.value?.none { it.id == id } != false) return
        if (profile.access != value.access) revocationUnconfirmed = false
        profile = value
        app.update(value)
    }

    fun start(credential: Credential? = null, prepared: Connected? = null) {
        if (retired) {
            prepared?.close()
            return
        }
        if (credential != null) temporary = credential
        hasLogin = profile.login != null || temporary != null
        retry.reset()
        misses = 0
        wantsConnection = true
        leaves(false)
        // Where nothing else leads there the one in between is wanted with it.
        if (prepared == null && !reachable) hops.map { it.second }.let { all ->
            if (all.none { it.wantsConnection }) all.firstOrNull { !it.needsLogin && it.failure != Failure.Keeper }?.start()
        }
        if (visible) shouldFit = true
        if (prepared != null) {
            teardown()
            openedAt = now()
            install(prepared)
        } else if (link == null || phase == Phase.Stopped) reconnect(0)
    }

    private fun reconnect(wait: Long) {
        connection?.cancel()
        if (!wantsConnection || retired || rests) return
        if (!pathReady) {
            misses = 0
            phase = Phase.Waiting
            return
        }
        if (needsLogin) {
            stop(Failure.Authentication)
            return
        }
        if (!reachable && ways().isEmpty()) {
            tried = emptySet()
            misses = 0
            phase = Phase.Waiting
            return
        }
        phase = if (lostAt == null) Phase.Connecting else Phase.Recovering
        val token = connectionId
        connection = scope.launch {
            if (wait > 0) delay(wait)
            openedAt = now()
            try {
                val ways = ways()
                tried = ways.mapTo(HashSet()) { it.via }
                val value = dialer(ways = ways).connect(currentRoute)
                if (retired || token != connectionId || rests || !wantsConnection) value.close()
                else install(value)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (token == connectionId) {
                    val code = (error as? LinkException)?.detail
                    keeperLoss = if (code == "keeper" || code == "keeper-mac")
                        (keeperLoss?.first ?: now()) to (code == "keeper-mac") else null
                    refusal = code?.takeIf { error.failure() == Failure.Refused }
                    misses++
                    failed(error.failure())
                }
            }
        }
    }

    private fun stop(reason: Failure) {
        failure = reason
        phase = Phase.Stopped
        wantsConnection = false
    }

    private fun failed(reason: Failure) {
        verificationAt?.let { record(LinkEvent.VerificationFailed, now() - it) }
        val prior = liveSince?.let { now() - it }
        if (prior != null && reason.retryable) link?.direct?.let {
            directRetry.lost(it.host, prior, now(), constrained)
        }
        if (prior != null && lostAt == null) {
            lostAt = now()
            val silent = bridge?.quietMillis
            health = health.copy(interruptions = health.interruptions + 1, lastSilence = silent)
            record(if (reason == Failure.Timeout) LinkEvent.LinkTimeout else LinkEvent.LinkClosed, silent)
        }
        val prepared = if (reason.retryable && !retired && wantsConnection && visible && !background && pathReady)
            standby.take() else null
        teardown()
        if (retired || !wantsConnection) return
        if (!reason.retryable && !(renews && reason.passes) || (!profile.isBridge && connectedBefore)) {
            stop(reason)
            return
        }
        failure = reason
        phase = Phase.Recovering
        if (rests) return
        val outage = lostAt?.takeIf { visible }?.let { now() - it }
        // The one in between says at once when it reaches this one: until then it is asked again only now and then.
        val wait = retry.next(prior, outage, constrained).let { if (reason == Failure.Refused) maxOf(it, REFUSED) else it }
        if (prepared == null) reconnect(wait) else refreshStandby(prepared, wait)
    }

    /** Out of sight and nobody waits for it: its connection goes, and comes again with the app. A shell of its own would end with it. */
    fun partsQuietly() { if (rests && link != null && profile.isBridge) failed(Failure.Ended) }

    /** Whoever used [link] found that it is over. */
    fun ended(link: Connected) { if (this.link === link) failed(Failure.Ended) }

    private fun refreshStandby(next: Connected, fallback: Long) {
        val token = connectionId
        val expected = profile
        val owner = selected
        openedAt = now()
        connection = scope.launch {
            var used = false
            try {
                val budget = (health.authenticated ?: 240L).coerceIn(240, 850)
                val candidate = next.bridge ?: throw LinkException(Failure.Invalid)
                candidate.proveRoute(budget, owner)
                if (isActive && !retired && token == connectionId && visible && !background && owner == selected &&
                    wantsConnection && profile.usesStandby && expected.sameTarget(profile) &&
                    profile.greeting == candidate.greeting && candidate.active && next.host in profile.addresses
                ) {
                    used = true
                    health = health.copy(handovers = health.handovers + 1)
                    install(next)
                    record(LinkEvent.Switched, elapsed())
                    return@launch
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: LinkException) {
                // Expired or failed standby. The normal dial still owns
                // verification and any decision about a changed identity.
            } finally {
                if (!used) next.close()
            }
            if (!retired && token == connectionId && wantsConnection && !background) reconnect(fallback)
        }
    }

    private fun install(value: Connected) {
        connection = null
        link = value
        if (value.through == null && value.host.isNotEmpty()) currentRoute = value.host
        roadBy = null
        readRoad(value)
        failure = null
        refusal = null
        misses = 0
        health = health.copy(authenticated = elapsed(), listed = null, firstGrid = null, latency = null)
        phase = Phase.Verifying
        val client = value.bridge
        if (client == null) {
            established()
            if (sessions.isEmpty() || sessions.values.none { it.ready }) openShell(profile.mode, profile.session)
            return
        }
        val verified = profile.greeting != null
        val greeting = client.greeting
        persist(profile.copy(installation = greeting.installation, keeper = greeting.keeper))
        client.interactive = visible
        client.conserving = constrained
        val fast = value.direct != null && canUseDirect && profile.route != Route.SSH
        if (fast || (value.login != null && profile.supportsStandby)) {
            client.fastRecovery = fast
            client.onQuiet = { prepareAlternative(value) }
            client.onProgress = { if (bridge === client) cancelAlternative() }
        }
        client.onLatency = { ms ->
            if (bridge === client) {
                health = health.measured(ms)
                if (value.login != null) standby.primaryAnswered()
                if (value.direct == null) tryDirectUpgrade(value)
                readRoad(value)
            }
        }
        client.onReceiptTimeout = { hadKeys ->
            if (bridge === client) {
                health = if (hadKeys) health.copy(stalledInput = health.stalledInput + 1)
                else health.copy(stalledScroll = health.stalledScroll + 1)
                record(if (hadKeys) LinkEvent.InputTimeout else LinkEvent.ScrollTimeout)
            }
        }
        client.onLostInput = { ids -> ids.forEach { sessions[it]?.reportUncertain() } }
        // A Terminal the computer is closing (a chat taking its place) may still be sized once.
        // The size of a Terminal that is gone is nobody's failure.
        // Nor is that of one that went while the phone was away: the list that says so is on its way.
        client.onSizeError = { id -> if (bridge === client && online && sessions[id]?.closing == false) notice = R.string.failure_invalid }
        client.onClosed = { if (bridge === client) failed(it.failure) }
        steady.asked()
        client.watchSidebar(onRetry = {
            if (bridge === client) {
                steady.asked()
                health = health.copy(restoredLists = health.restoredLists + 1)
                record(LinkEvent.ListRetry)
            }
        }) { result ->
            if (bridge !== client || !client.active) return@watchSidebar
            when (val reply = result.getOrNull()) {
                is Reply.Layout -> accept(reply.sidebar)
                is Reply.Info -> update(reply.facts)
                else -> client.stop(result.exceptionOrNull() as? LinkException ?: LinkException(Failure.Invalid))
            }
        }
        if (visible && !background && verified) selected?.let { id ->
            sessions.getOrPut(id) { Session(this, id) }.apply { if (shouldFit) comes() }.attach(client)
        }
        client.submit(Request.programs()) { reply ->
            if (bridge === client) programs = installedAgents((reply.getOrNull() as? Reply.Text)?.text.orEmpty())
        }
        client.start()
        if (background) client.pause()
    }

    private fun cancelAlternative() {
        replacement?.cancel()
        replacement = null
    }

    /** By what the road leads there now. All goes that way then: the sign-in that was there before ends as soon as nothing uses it any more. */
    private fun readRoad(value: Connected) {
        val id = value.direct?.road?.id ?: return
        tools?.takeIf { it.ssh.carries == 0 }?.let {
            it.close()
            tools = null
        }
        scope.launch {
            val by = try { Road.stands()[id] } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { return@launch }
            if (link === value && by != null) roadBy = by
        }
    }

    /** Keep the current link authoritative throughout authentication. Any
     * new bytes, pending key, account change or selection change wins over
     * this speculative route. The candidate has only read permissions here. */
    private fun prepareAlternative(source: Connected) {
        val client = source.bridge ?: return
        val expected = profile
        val owner = selected
        val token = connectionId
        fun current() = link === source && client.canReplace && token == connectionId && wantsConnection &&
            !retired && visible && !background && liveSince != null && pathReady && owner == selected &&
            expected.sameTarget(profile) && expected.route == profile.route && expected.access == profile.access &&
            expected.directAddresses == profile.directAddresses && (expected.link == null) == (profile.link == null) && profile.greeting == client.greeting &&
            (source.direct != null || (expected.standby == profile.standby && profile.supportsStandby &&
                source.login?.ssh?.hasSingleChannel == true))
        if (!current() || replacement?.isActive == true) return
        val setup = dialer(expected.copy(selected = owner))
        replacement = scope.launch {
            val started = now()
            val candidate = try {
                if (source.direct != null) {
                    val limit = if (expected.road != null) 3_000 else ((client.latency?.toLong() ?: 85) * 3 + 90).coerceIn(510, 1_500)
                    setup.direct(limit, source.host, replacingSilentPath = true)
                } else standby.alternative(source, owner) ?: return@launch
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // Leave normal timeout and identity handling to the live route.
                return@launch
            }
            if (!isActive || !current() || candidate.bridge?.active != true || candidate.bridge.greeting != client.greeting) {
                candidate.close()
                return@launch
            }
            replacement = null
            adoptRoute(source, candidate, started)
        }
    }

    /** Unlike recovery, a voluntary upgrade gives up a responsive path.
     * A fresh ping alone cannot authorize that. Require the full replacement
     * grid and recheck all active input, IME and layout state after the dial. */
    private fun tryDirectUpgrade(source: Connected) {
        // Over another computer it is left for any way of its own that this phone may take.
        val own = source.through == null
        if (applyingTransport || upgrade?.isActive == true || replacement?.isActive == true || profile.route != Route.Automatic && (own || profile.route == Route.SSH) ||
            !canUseDirect || source.login == null && own
        ) return
        val client = source.bridge ?: return
        val target = selectedSession ?: return
        val expected = profile
        val revision = client.inputRevision
        val input = target.inputEpoch
        val layout = sidebar.rows
        val active = visibleViews
        fun current() = link === source && client.allowsUpgrade && client.inputRevision == revision &&
            wantsConnection && interactive && visible && pathReady && (source.login?.ssh?.active ?: source.through?.active) == true &&
            profile.route == expected.route && expected.sameTarget(profile) && profile.greeting == client.greeting &&
            profile.access == expected.access && profile.directAddresses == expected.directAddresses &&
            target === selectedSession && target.inputEpoch == input && target.acceptsInput && target.view?.inputEnabled == true &&
            layout == sidebar.rows && active == visibleViews && target.id in active &&
            active.all { sessions[it]?.canSwitch == true } && pendingClose == null
        if (!current()) return
        val hosts = directRetry.begin(expected.entries.map { it.host }, now(), constrained)
        val routes = expected.entries.filter { it.host in hosts }
        if (routes.isEmpty()) return
        val setup = dialer(expected.copy(selected = target.id))
        upgrade = scope.launch {
            val started = now()
            val candidate = try {
                setup.direct(preferred = source.host, upgrade = true, routes = routes)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (error.failure() in listOf(Failure.Identity, Failure.Installation, Failure.Keeper))
                    directRetry.deferIdentity(now())
                return@launch
            }
            if (!isActive || !current() || candidate.bridge?.active != true || candidate.bridge.greeting != client.greeting) {
                candidate.close()
                return@launch
            }
            upgrade = null
            adoptRoute(source, candidate, started)
        }
    }

    /** Commit the reviewed policy only after a fresh, read-only proof. No
     * login, address, current terminal or transfer is replaced on failure. */
    suspend fun applyTransport(reviewed: Profile, mode: Route, address: String, approved: () -> Boolean) {
        val candidate = reviewed.withTransport(mode, address) ?: throw LinkException(Failure.Invalid)
        val source = link
        val client = source?.bridge
        val token = connectionId
        val owner = selectedSession
        val selectedId = selected
        val active = visibleViews
        val revision = client?.inputRevision
        val inputEpoch = owner?.inputEpoch
        val layout = sidebar.rows
        val started = now()
        fun current(): Boolean = !retired && !background && !dials && token == connectionId &&
            source === link && !revoking && reviewed.sameConfiguration(profile) && approved() &&
            selectedId == selected && owner === selectedSession && pendingClose == null &&
            (source == null || interactive && client != null && client.active && client.canReplace &&
                client.pendingWrites == 0 && client.inputRevision == revision && owner?.inputEpoch == inputEpoch &&
                active == visibleViews && layout == sidebar.rows && active.all {
                    val target = sessions[it]
                    target?.canSwitch == true || target?.ended == true
                })
        if (applyingTransport || !current()) throw LinkException(Failure.Conflict)
        applyingTransport = true
        upgrade?.cancel()
        upgrade = null
        var prepared: Connected? = null
        try {
            val reserve = owner?.takeIf { source != null && !it.ended }?.id
            val setup = dialer(candidate.copy(selected = reserve))
            val next = when {
                mode == Route.SSH -> setup.overSSH()
                mode == Route.Direct || candidate.access?.address != reviewed.access?.address ->
                    setup.direct(timeoutMillis = 5_000)
                else -> setup.connect()
            }
            prepared = next
            val bridge = next.bridge ?: throw LinkException(Failure.Incompatible)
            if (reserve != null) bridge.proveUpgrade(5_000, reserve) else bridge.proveRoute(5_000)
            if (!current() || !bridge.active || client != null && client.greeting != bridge.greeting)
                throw LinkException(Failure.Conflict)
            cancelAlternative()
            persist(candidate.keepActivity(profile))
            prepared = null
            if (source == null) start(prepared = next)
            else adoptRoute(source, next, started)
        } finally {
            prepared?.close()
            applyingTransport = false
        }
    }

    /** A proven change of transport for the same installation, Keeper and
     * account retains independent file and preview channels. Full reconnects
     * still invalidate those channels and all outstanding action targets. */
    private fun adoptRoute(source: Connected, next: Connected, started: Long) {
        projects.reset()
        standby.reset()
        probe?.cancel()
        verificationAt = null
        focused = null
        looked.keep(emptySet())
        liveSince = null
        opening = null
        link = null
        sessions.values.toList().forEach(Session::detach)
        if (source.login != null && next.direct != null) {
            // A page or a file may still come over the sign-in: only the viewer goes.
            source.bridge?.close()
            if (tools !== source.login) tools?.close()
            tools = source.login
        } else {
            source.close()
            lostAt = started
        }
        openedAt = started
        health = health.copy(handovers = health.handovers + 1)
        install(next)
        record(LinkEvent.Switched, now() - started)
    }

    private fun established() {
        keeperLoss = null
        phase = Phase.Online
        connectedBefore = true
        health = health.copy(listed = elapsed())
        liveSince = now()
    }

    /** This phone is one of the computer's, or the computer is too old to say so: from now on it may let the phone in without a sign-in. A phone that a person removed
     * there gets nothing of that kind by itself. */
    fun known() {
        // Where the road leads there this phone comes in by its key already.
        if (profile.canEnroll && profile.preferDirect && profile.direct == null && profile.link == null &&
            profile.route == Route.Automatic && link?.login?.ssh != null && !automaticAttempt
        ) {
            automaticAttempt = true
            enroll(automatic = true)
        }
    }

    /** A person had the computer know this phone again. What let it in there without a sign-in before is worth nothing any more. */
    fun knownAgain() {
        if (link?.direct != null) return
        if (profile.canEnroll && profile.direct != null) persist(profile.copy(direct = null))
        automaticAttempt = false
        known()
    }

    fun rememberReceipt(turn: Turn) {
        if (profile.receipts[turn.terminal] == turn.id) return
        val keep = (profile.receipts - turn.terminal).entries.toList().takeLast(63)
        val next = keep.associate { it.key to it.value } + (turn.terminal to turn.id)
        persist(profile.copy(receipts = next))
    }

    suspend fun readPrograms() {
        programs = installedAgents((request(Request.programs()) as? Reply.Text)?.text.orEmpty())
    }

    fun restoredView(ms: Long?) {
        health = health.copy(restoredViews = health.restoredViews + 1)
        record(LinkEvent.ViewerRepaired, ms)
    }

    fun firstScreen(id: Int) {
        if (selected != id || !online) return
        lostAt?.let { record(LinkEvent.GridReady, now() - it) }
        health = health.copy(
            firstGrid = health.firstGrid ?: elapsed(),
            recovered = lostAt?.let { now() - it } ?: health.recovered,
        )
        lostAt = null
    }

    private fun accept(layout: Sidebar) {
        standing = false
        val first = phase == Phase.Verifying && liveSince == null
        if (first) established()
        // Its ages are counted by this phone's clock from here on: the computer's may be hours off. What a plan read says
        // its time by the computer's, so the difference is kept.
        if (layout.clock != 0L) clockAhead = steady.ahead(layout.clock, System.currentTimeMillis() / 1000)
        val before = sidebar
        // By the rows as they were: they know what stood beside what is gone now. After a new start of the computer its numbers are others'.
        val there = layout.ordered.toSet()
        val gone = selected?.takeIf { it !in there && it in before.ordered && heardOf == profile.greeting }
        heardOf = profile.greeting
        val rows = projects.listing
        val next = gone?.let { rows.comesAfter(it, before, there) }
        val emptied = gone?.takeIf { opening == null }?.let(rows::workspace)?.takeIf { it.id.isNotEmpty() && !it.temp && rows.strip(gone, before.ordered).orEmpty().none(there::contains) }
        sidebar = layout.byClock(layout.clock - clockAhead)
        looked.keep(sidebar.unseen)
        for ((id, room) in rooms) if (room.keeper == profile.greeting) sidebar.talks[id]?.let(room::goesOn)
        // A tone that waited for this answer: its plan's stop, where it names one, decides.
        for (id in hold.answered()) attend(id)
        val ids = layout.ordered.toSet()
        for (id in sessions.keys.toList()) if (id !in ids) {
            sessions.remove(id)?.close()
            facts.remove(id)
        }
        // Once the computer was started anew the numbers of its Terminals are given again, to others.
        for ((id, room) in rooms.toList()) if (id !in ids || room.keeper != profile.greeting) {
            rooms.remove(id)
            leave(room)
        }
        val known = selectedSession
        for (id in ids) if (id !in sessions) sessions[id] = Session(this, id)
        if (selected !in ids) {
            if (selected != null) opening = null
            selected = next ?: sidebar.focus?.takeIf { it in ids } ?: layout.ordered.firstOrNull()
            if (online) saveSelection()
        }
        selectedSession?.let { it.talk.listed(comes = it !== known, it.id in sidebar.talks, talksAsChats) }
        if (pendingClose?.gone == true) finishClose()
        if (first) {
            unanswered.lastOrNull { !it.gone }?.let { unclosed = it.name }
            unanswered.clear()
        }
        if (ids.isEmpty()) lostAt = null
        reconcile()
        if (first) selectedSession?.takeIf { it.ready }?.let { firstScreen(it.id) }
        // A chat has its name at once, or, where the computer was started anew, once its program is there again.
        for (id in ids) if (first || sidebar.named(id) != before.named(id)) sayUnsent(id)
        if (first) tellLost()
        if (emptied != null) onEmptied?.invoke(emptied)
    }

    /** Whose layout was taken last: a computer that was started anew gives the numbers of its Terminals again, to others. */
    private var heardOf: Greeting? = null
    /** The last session of this project closed, which was in front. */
    var onEmptied: ((WorkspaceInfo) -> Unit)? = null

    /** The updates it keeps, as it answered just now: its list says the same a moment later. */
    fun keeps(updates: List<UpdateEntry>) { sidebar = sidebar.copy(updates = updates) }

    private fun update(value: Facts) {
        if (value.id !in sessions) return
        sessions[value.id]?.rememberFolder(value.folder)
        val old = facts.put(value.id, value)
        val due = old != null && value.needsAttention && (old.marks < value.marks ||
            old.status != value.status || old.openAsyncQuestions < value.openAsyncQuestions)
        // Said as it was until the Sidebar answer after it was read, which names a plan's stop where there is one; its tone
        // waits with it.
        if (hold.told(old, value, sidebar, android.os.SystemClock.elapsedRealtime(), due)) scope.launch {
            delay(StatusHold.WAIT)
            if (hold.expire(value.id, android.os.SystemClock.elapsedRealtime())) attend(value.id)
        } else if (due) attend(value.id)
        if (value.exitStatus != null && old?.exitStatus == null) sessions[value.id]?.cancelInput()
    }

    private fun saveSelection() {
        if (profile.isBridge && selected != profile.selected && online) persist(profile.copy(selected = selected))
    }

    /** The old terminal is still on screen until both the receipt and the
     * sidebar identify the new one. Retire its IME synchronously. Never
     * forward a pending key or composition to an unverified destination. */
    inner class Opening {
        val current get() = opening === this
        fun finish() { if (current) opening = null }
    }

    fun leaveOpening() { opening = null }

    fun beginOpening(): Opening? {
        if (!interactive) return null
        if (opening != null) {
            notice = R.string.project_busy
            return null
        }
        val attempt = Opening()
        opening = attempt
        selectedSession?.cancelInput()
        return attempt
    }

    fun select(id: Int) {
        val next = sessions[id] ?: return comesTo(id)
        if (looked.opens(id)) seen(id)
        opening = null
        selectedSession?.document = null
        next.document = null
        if (selected != id) {
            selectedSession?.let { old ->
                old.lastUsed = SystemClock.elapsedRealtimeNanos()
                old.wasThere = System.currentTimeMillis() / 1000
                next.keyboard = old.keyboard && app.settings.keepKeyboard
                if (old.keyboard && !next.keyboard) old.view?.hideKeyboard()
                old.keyboard = false
                old.cancelInput()
            }
            selected = id
            saveSelection()
            enterTalk(next)
        } else if (!next.talk.decided) enterTalk(next)
        shouldFit = true
        reconcile(chose = true)
        if (visible && interactive && profile.isBridge) perform(Request.focus(id))
    }

    /** A tab of the list this phone kept of the computer: it comes to the front as soon as that tells its tabs. */
    private fun comesTo(id: Int) {
        if ((sessions.isEmpty() || standing) && !online) selected = id
    }

    /** The tabs that are here are those this phone kept: since the app began the computer has told none. */
    private var standing = false

    /** Those tabs of the [stock] this phone kept of which it has the conversation too ([there]) stand here as after a connection that was lost, until the computer tells its own: what was said in
     * them is read before that is reached, and also where it is not. */
    fun stands(stock: Stock, there: List<Int>) {
        if (!profile.isBridge || sessions.isNotEmpty() || online || liveSince != null || stock.keeper == null || stock.keeper != profile.keeper) return
        val shown = there.filter { it in stock.sidebar.chats || talksAsChats }
        if (shown.isEmpty()) return
        sidebar = Sidebar(shown.map { Pane.Terminal(it) }, chats = stock.sidebar.chats.filterKeys(shown::contains), talks = stock.sidebar.talks.filterKeys(shown::contains))
        for (id in shown) {
            val tab = stock.tabs[id] ?: continue
            facts[id] = tab.facts.copy(name = tab.name)
            sessions[id] = Session(this, id).also { it.rememberFolder(tab.facts.folder) }
        }
        standing = true
        selectedSession?.let(::enterTalk)
    }

    /** The conversation of tab [id] is to be read again later: it waits as an answer nobody read does, on every device, until it is opened again. */
    fun readLater(id: Int) {
        looked.leaves(id)
        board.act("", null) { unseen(id) }
    }

    /** A person looks at tab [id]: what came there while it was open waits nowhere as new any more. Said once for each time something came. A computer of before
     * 0.40 does not know it, and nothing is said of that. */
    fun seen(id: Int) {
        if (interactive && sidebar.list != null && looked.tells(id, sidebar.unseen)) bridge?.submit(Request.seen(id))
    }

    fun showWorkspace(value: Boolean) {
        if (visible == value) return
        opening = null
        visible = value
        shouldFit = value
        bridge?.interactive = value
        if (!value) {
            upgrade?.cancel()
            selectedSession?.cancelInput()
        }
        reconcile()
    }

    fun expandWorkspace(value: Boolean) {
        if (value == expanded) return
        expanded = value
        reconcile()
    }

    fun zoom() { zoomed = !zoomed; reconcile() }

    fun presentPane(session: Session, split: Boolean) {
        if (sessions[session.id] !== session || session.closing) return
        val grouped = sidebar.rows.any { session.id in it.ids && it.ids.size > 1 }
        zoomed = expanded && grouped && !split
        if (split) fullScreen = false
        select(session.id)
    }

    fun previewSlide(slide: PaneSlide, showing: Boolean) {
        if (showing) {
            if (!slide.current || slide.source.session.host !== this) return
            sliding = slide
        } else {
            if (sliding !== slide) return
            sliding = null
        }
        reconcile()
    }

    fun full() { fullScreen = !fullScreen; reconcile() }
    fun wantsScreen(owner: Session, source: Bridge): Boolean =
        visible && interactive && bridge === source && source.active &&
            sessions[owner.id] === owner && owner.id in visibleViews && owner.id in sidebar.ordered

    private fun reconcile(chose: Boolean = false) {
        val visiblePanes = if (visible && online && !background) group?.ids.orEmpty() else emptyList()
        sliding = sliding?.takeIf { it.current && visiblePanes.singleOrNull() == it.source.id }
        val extra = if (visiblePanes.isEmpty()) emptyList() else
            listOfNotNull(sliding?.destination?.id).filterNot { it in visiblePanes }
        val visibleIds = visiblePanes + extra
        visibleViews = visibleIds.toSet()
        for ((id, value) in sessions.toMap()) {
            if (id !in visibleIds) {
                if (profile.isBridge && value.retainsView && !background && online) value.detach()
                if (value.isPreview) value.preview(false)
            } else {
                value.preview(id in extra)
                if (shouldFit && id == selected) value.select(chose)
                bridge?.let { if (!value.attached && value.error == null && !value.ended) value.attach(it) }
                value.fit()
            }
        }
        if (visiblePanes.isNotEmpty() && interactive) shouldFit = false
        recent.removeAll { it in visibleIds || it !in sessions }
        recent.addAll(visibleIds)
        trim()
        val next = selected?.takeIf { visible && interactive }
        if (focused != next && bridge != null) {
            focused?.takeIf { it in sessions }?.let { bridge?.submit(Request.focused(it, false)) }
            next?.let { bridge?.submit(Request.focused(it, true)) }
            focused = next
        }
        standby.update()
    }

    fun trim(all: Boolean = false) {
        val count = sessions.values.count { it.retainsView }
        while (recent.size > if (all) count else maxOf(count, 6)) {
            sessions[recent.removeFirst()]?.discardGrid()
        }
    }

    fun foreground(value: Boolean) {
        if (background == !value || retired) return
        // While its computer is there to be told.
        if (!value) finishClose()
        // The app may never come back to this.
        if (!value) for (room in rooms.values) room.kept.leaves()
        opening = null
        background = !value
        probe?.cancel()
        verificationAt = null
        if (!value) {
            upgrade?.cancel()
            browser.pause()
            if (link == null && rests) connection?.cancel()
            selectedSession?.cancelInput()
            sessions.values.toList().forEach(Session::leave)
            reconcile()
            bridge?.pause()
            return
        }
        val current = link
        if (current == null) {
            comes()
            // It may have been given back meanwhile what was taken from it there.
            if (wantsConnection) reconnect(0) else if (phase == Phase.Stopped && failure == Failure.Forgotten) start()
            return
        }
        if (liveSince != null) {
            phase = Phase.Verifying
            verificationAt = now()
            record(LinkEvent.Verifying)
        }
        comes()
        probe = scope.launch {
            try {
                if (current.bridge != null) current.bridge.ping() else current.login?.ssh?.check()
                if (!background && link === current && liveSince != null) {
                    verificationAt?.let { record(LinkEvent.Verified, now() - it) }
                    verificationAt = null
                    phase = Phase.Online
                    reconcile()
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (link === current && !background) failed(error.failure())
            }
        }
    }

    /** Who comes back has the Terminals in sight in the size of this screen: at once, before the computer has said that the line still goes, or
     * else with the first word on the next one. */
    private fun comes() {
        if (!visible || !profile.isBridge) return
        selectedSession?.comes()
        for (id in group?.ids.orEmpty()) if (id != selected) sessions[id]?.fit()
    }

    /** The person turns to the app's window again, and it was in sight all the time: Android shows it on in Recents and beside another app, and
     * says nothing else of the way back. Another viewer may have taken the Terminal meanwhile. */
    fun attended() { selectedSession?.touched() }

    /** The window has another size: the phone was folded or turned. Nothing that was measured in the last one holds. */
    fun reshaped() {
        sessions.values.toList().forEach(Session::remeasure)
        if (inFront && profile.isBridge) selectedSession?.comes()
    }

    fun network(ready: Boolean, limited: Boolean, changed: Boolean) {
        val wasReady = pathReady
        pathReady = ready
        constrained = limited
        bridge?.conserving = limited
        if (!ready || changed) {
            cancelAlternative()
            upgrade?.cancel()
        }
        if (ready && (!wasReady || changed)) {
            directRetry.pathChanged(now())
            sense.silent = false
        }
        if (!wantsConnection || rests) {
            if (!background && ready && changed && phase == Phase.Stopped && failure == Failure.Forgotten) start()
            return
        }
        if (link != null) {
            if (ready && (changed || !wasReady) && phase == Phase.Online) bridge?.probe()
        } else if (ready && (!wasReady || changed || phase == Phase.Waiting)) reconnect(0)
    }

    suspend fun request(command: Request): Reply {
        val value = bridge?.takeIf { interactive } ?: throw LinkException(Failure.Offline)
        val result = value.request(command)
        if (bridge !== value || !interactive) throw LinkException(Failure.Offline)
        return result
    }

    fun perform(command: Request, success: (Reply) -> Unit = {}) {
        val value = bridge?.takeIf { interactive }
        if (value == null) {
            notice = R.string.failure_offline
            return
        }
        val attempt = if (command.opensTerminal) beginOpening() ?: return else null
        value.submit(command) { result ->
            if (value !== bridge) return@submit
            result.fold(
                onSuccess = { reply ->
                    if (reply is Reply.Opened) selectOpened(reply.id, attempt) else attempt?.finish()
                    success(reply)
                },
                onFailure = { attempt?.finish(); notice = it.failure().message() },
            )
        }
    }

    /** Goes to tab [id] once this phone has it, for five seconds at most; else says [unseen]. */
    fun selectOpened(id: Int, attempt: Opening? = null, unseen: Int = R.string.projects_check) {
        if (attempt?.current == false) return
        if (id in sessions) {
            select(id)
            return
        }
        val pending = attempt ?: beginOpening() ?: return
        scope.launch {
            try {
                withTimeoutOrNull(5_000) {
                    snapshotFlow { !pending.current || id in sessions }.first { it }
                }
                if (pending.current) {
                    if (id in sessions) select(id) else notice = unseen
                }
            } finally {
                pending.finish()
            }
        }
    }

    fun newTerminal(folder: String = "") {
        if (profile.isBridge) perform(Request.open(cwd = folder)) else openShell()
    }

    fun openShell(mode: Mode = Mode.Shell, name: String = "", create: Boolean = true) {
        val connection = link ?: return
        val ssh = connection.login?.ssh ?: return
        if (!interactive || profile.isBridge) return
        val size = selectedSession?.view?.terminalSize?.grid() ?: GridSize(80, 24, 8, 16, 0xe5e5e5, 0x111111, 0xbababa)
        val command = if (mode.multiplexer) mode.attach(name, create) else ""
        val attempt = beginOpening() ?: return
        val id = ++lastRawId
        scope.launch {
            try {
                val pipe = ssh.shell(size.columns, size.rows, command)
                if (link !== connection || !interactive) { pipe.close(); return@launch }
                val session = Session(this@Computer, id)
                sessions[id] = session
                session.shellName = name
                session.shellMode = mode
                facts[id] = Facts(id, title = if (name.isEmpty()) "SSH $id" else name, app = mode.label)
                sidebar = sidebar.copy(rows = sidebar.rows + Pane.Terminal(id))
                if (attempt.current) select(id)
                session.openRaw(RawShell(pipe), size)
                firstScreen(id)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (failure: Exception) {
                if (link === connection) notice = failure.failure().message()
            } finally {
                attempt.finish()
            }
        }
    }

    fun shellEnded(id: Int, status: Int?) {
        facts[id]?.let { facts[id] = it.copy(exitStatus = ((status ?: 0) and 0xff) shl 8) }
        if (status == null) notice = R.string.failure_ended
    }

    private fun closeShell(id: Int) {
        sessions.remove(id)?.close()
        facts.remove(id)
        sidebar = sidebar.copy(rows = sidebar.rows.filterNot { id in it.ids })
        if (selected == id) selected = sidebar.ordered.firstOrNull()
        reconcile()
    }

    /** A tab on its way to be closed, or all of a row, and the helpers that close with it. What runs there lives until the time for Undo is over, or the person
     * goes on to something else: only Undo and a lost connection call it off. It is asked for once, and never again on a new connection. */
    internal inner class PendingClose(val session: Session, others: List<Session>, private val helpers: List<Session>, val name: String, val duration: Long) {
        private val tabs = listOf(session) + others
        private val targets = tabs + helpers
        private val token = connectionId
        val due = now() + duration
        var job: Job? = null
        /** It was closed elsewhere meanwhile, or another has its number. */
        val gone get() = tabs.none { sessions[it.id] === it }
        /** The connection it was closed over is there still. */
        val reached get() = interactive && token == connectionId
        /** What has ended by itself meanwhile is not asked for. */
        val requests get() = tabs.filter { sessions[it.id] === it }.map { tab -> Request.close(tab.id, helpers.filter { sessions[it.id] === it }.map { it.id }) }

        fun pause() = targets.forEach {
            it.closing = true
            it.keyboard = false
            it.cancelInput()
        }

        fun release() = targets.forEach { it.closing = false }

        /** The conversations that go with them, with what was not sent there. */
        val chats get() = chatsOf(targets.map { it.id })
    }

    /** Conversations whose tab was closed here: what is lost with them was said before, and needs no word any more. */
    private val told = mutableSetOf<String>()

    /** The conversations the Terminals [ids] hold, as far as they were seen here. */
    fun chatsOf(ids: List<Int>): List<String> = ids.mapNotNull { rooms[it]?.chat }

    /** The tabs of these conversations closed after the person was told what is lost with them. */
    fun lost(chats: List<String>) { told += chats }

    /** Tabs that were to close when the connection went, before the computer answered: whether they did tells the first list of the next one. */
    private val unanswered = mutableListOf<PendingClose>()
    /** A tab that is there still, though it was to close, by its name. */
    var unclosed by mutableStateOf<String?>(null)

    /** Closes Terminal [id] once the time for Undo is over, with the [others] of its row in the list, and those of their [helpers] that are to go with them; [called] is what that is told
     * by, else by its own name. False where it cannot be asked for. */
    fun scheduleClose(id: Int, helpers: List<Int>, accessible: Boolean, others: List<Int> = emptyList(), called: String? = null): Boolean {
        val tabs = (listOf(id) + others).distinct().map { sessions[it] ?: return false }
        val with = helpers.distinct().map { sessions[it] ?: return false }
        // One waits at a time. Whoever closes another has done with the one before.
        finishClose()
        if (!interactive || (tabs + with).any { it.closing }) return false
        val ticket = PendingClose(tabs.first(), tabs.drop(1), with, called ?: visibleText(tabs.first().tabTitle), if (accessible) 20_000L else 8_000L)
        pendingClose = ticket
        ticket.pause()
        ticket.job = scope.launch {
            delay(ticket.duration)
            if (pendingClose === ticket) finishClose()
        }
        return true
    }

    /** Undo: nothing was closed. */
    fun cancelClose() {
        val ticket = pendingClose ?: return
        pendingClose = null
        ticket.job?.cancel()
        ticket.release()
    }

    /** Closes the tab now: its time is over, or the person goes on to something else. */
    fun finishClose() {
        val ticket = pendingClose ?: return
        pendingClose = null
        ticket.job?.cancel()
        val current = bridge
        when {
            retired || ticket.gone -> ticket.release()
            !ticket.reached -> {
                ticket.release()
                unclosed = ticket.name
            }
            !profile.isBridge || current == null -> {
                closeShell(ticket.session.id)
                ticket.release()
            }
            else -> {
                val chats = ticket.chats
                val requests = ticket.requests
                val answers = mutableListOf<Boolean>()
                for (request in requests) current.submit(request) { result ->
                    answers += result.isSuccess
                    if (answers.size < requests.size) return@submit
                    ticket.release()
                    when {
                        answers.all { it } -> lost(chats)
                        ticket.gone -> Unit
                        current.active -> unclosed = ticket.name
                        else -> unanswered += ticket
                    }
                }
            }
        }
    }

    /** A separate login used by tools must prove the same installation and
     * Keeper before it can see paths from the terminal. */
    suspend fun service(): SSH = toolsLock.withLock {
        if (!interactive) throw LinkException(Failure.Offline)
        val current = link ?: throw LinkException(Failure.Offline)
        if (current.through != null) throw LinkException(Failure.Unsupported)
        current.login?.ssh?.takeIf { it.active }?.let { return@withLock it }
        tools?.ssh?.takeIf { it.active }?.let { return@withLock it }
        val replacement = dialer().verifyServiceLogin()
        if (!interactive || current !== link) {
            replacement.close()
            throw LinkException(Failure.Offline)
        }
        tools?.close()
        tools = replacement
        replacement.ssh
    }

    private val borrowed = java.util.concurrent.ConcurrentHashMap.newKeySet<BytePipe>()

    /** Bind auxiliary streams to this connection. A Direct stream is independently
     * authenticated and must still close immediately if the user disconnects. */
    fun bind(token: Long, stream: BytePipe): BytePipe {
        if (connectionId != token || !interactive) {
            stream.close()
            throw LinkException(Failure.Offline)
        }
        borrowed.add(stream)
        return object : BytePipe by stream {
            override fun close() {
                borrowed.remove(stream)
                stream.close()
            }
        }
    }

    val accountKey: String get() {
        val verified = profile.installation ?: profile.endpoint.fingerprints.sorted().joinToString(",")
        return listOf(id, verified, profile.account).joinToString("\u0000")
    }

    fun files(): RemoteFiles {
        val token = connectionId
        val key = accountKey
        return RemoteFiles(key) {
            if (!interactive || token != connectionId || key != accountKey) throw LinkException(Failure.Offline)
            val current = link ?: throw LinkException(Failure.Offline)
            val stream = when {
                current.through != null -> current.through.files()
                current.direct != null && current.fileAccess -> current.direct.open(Capability.Files, timeoutMillis = 5_000)
                else -> service().files()
            }
            bind(token, stream)
        }
    }

    fun directService(): Direct {
        if (!interactive) throw LinkException(Failure.Offline)
        val current = link ?: throw LinkException(Failure.Offline)
        current.direct?.let { return it }
        return profile.entries.firstOrNull()?.takeIf { current.through == null } ?: throw LinkException(Failure.Unsupported)
    }

    fun enroll(automatic: Boolean) {
        val device = profile.installation ?: return
        val current = link ?: return
        if (!interactive || !profile.canEnroll || profile.access != null || enrollment?.isActive == true) return
        val token = connectionId
        enrolling = true
        enrollment = scope.launch {
            try {
                val own = app.phone.known()
                val ticket = Direct.enroll(service(), own.direct, own.publicDirect, automatic)
                if (link === current && profile.installation == device && profile.simpleRoute) {
                    val access = DirectAccess(ticket, profile.endpoint.user, device)
                    persist(profile.copy(direct = access, preferDirect = true, route = Route.Automatic))
                    standby.reset()
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (!automatic && link === current) notice = error.failure().message()
            } finally {
                if (connectionId == token) enrolling = false
            }
        }
    }

    fun revoke(localOnly: Boolean) {
        val access = profile.access ?: return
        if (!profile.canEnroll || background || retired || revoking || applyingTransport) return
        if (!localOnly && (!interactive || !canUseSSH)) return
        val token = connectionId
        revoking = true
        revocationUnconfirmed = false
        scope.launch {
            try {
                if (!localOnly) {
                    val session = service()
                    if (profile.access != access || connectionId != token || !interactive) return@launch
                    Direct.revoke(session, access.ticket)
                }
                if (profile.access != access) return@launch
                if (link?.direct?.ticket != null) hangUp()
                persist(profile.copy(direct = null, route = Route.SSH, preferDirect = false))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                // The helper may have applied the action before the transport
                // failed. Keep this grant and never retry a stateful command.
                if (profile.access == access) revocationUnconfirmed = true
            } finally {
                revoking = false
            }
        }
    }

    fun acceptKeeper() {
        if (failure != Failure.Keeper) return
        // A password that is not saved goes on serving: it was given for this computer, and that has not changed.
        val key = temporary
        hangUp()
        clearSessions()
        selected = null
        persist(profile.resetKeeper())
        start(key)
    }

    private fun teardown() {
        opening = null
        projects.reset()
        sliding = null
        connectionId++
        standby.reset()
        borrowed.toList().forEach(BytePipe::close)
        borrowed.clear()
        connection?.cancel()
        connection = null
        enrollment?.cancel()
        enrolling = false
        upgrade?.cancel()
        cancelAlternative()
        probe?.cancel()
        verificationAt = null
        focused = null
        looked.keep(emptySet())
        liveSince = null
        finishClose()
        sessions.values.toList().forEach(Session::detach)
        val current = link
        link = null
        val last = parting
        parting = null
        if (current != null && last != null) app.part(current, last) else current?.close()
        tools?.close()
        tools = null
    }

    /** What the computer hears before this connection ends. */
    private var parting: (suspend () -> Unit)? = null

    /** A person removes it from this phone: it is told so once it goes. */
    fun part() { parting = neighbours.goodbye() }

    private fun clearSessions() {
        standing = false
        sessions.values.toList().forEach(Session::close)
        sessions.clear()
        facts.clear()
        sidebar = Sidebar()
        board.whole = false
        programs = emptyList()
        agents.clear()
        projects.clear()
        ships.clear()
        versions.clear()
        recent.clear()
        keeperLoss = null
        connectedBefore = false
        automaticAttempt = false
        directRetry = DirectRetry()
        currentRoute = null
        health = Health()
    }

    /** The person has done with it for now: it leaves the list. */
    fun disconnect() {
        leaves(true)
        stop()
    }

    private fun leaves(now: Boolean) {
        if (now == left) return
        left = now
        app.settings.file.edit { if (now) putBoolean(leftName(id), true) else remove(leftName(id)) }
    }

    /** A person wants nothing of it now: what its pages show goes as well, and no sign-in reaches it. In the list it keeps its place. */
    fun stop() {
        browser.close()
        app.signIns.end(this)
        hangUp()
    }

    /** Ends the connection where another one may come: a page that waits for this computer goes on waiting. */
    fun hangUp() {
        wantsConnection = false
        failure = null
        misses = 0
        phase = Phase.Idle
        teardown()
        health = Health()
        lostAt = null
        temporary = null
        hasLogin = profile.login != null
    }

    override fun close() {
        retired = true
        stop()
        clearSessions()
        scope.cancel()
    }
}

/** Of the tabs that a computer has for unseen those a person looked at since: each is told once, however often it comes in sight, until it is there no more. */
internal class Looked {
    private val told = mutableSetOf<Int>()
    /** Those a person marked as unread here: that they are in sight yet is no look at them. True once their computer has it. */
    private val left = mutableMapOf<Int, Boolean>()

    /** Whether [id], which is in sight, is to be told. */
    fun tells(id: Int, unseen: Set<Int>) = id in unseen && id !in left && told.add(id)

    fun keep(unseen: Set<Int>) {
        told.retainAll(unseen)
        for ((id, there) in left.toList()) if (id in unseen) left[id] = true else if (there) left.remove(id)
    }

    fun leaves(id: Int) {
        left[id] = false
        told.remove(id)
    }

    /** A person goes to [id]: whether it was marked. */
    fun opens(id: Int) = left.remove(id) != null
}

/** A moment without a name is no end of a chat: a computer's Terminals may only be starting anew. */
private const val NAMED = 3_000L

/** How long after a computer in between said that it does not reach this one it is asked again. */
private const val REFUSED = 20_000L

/** The conversation Terminal [id] holds. */
internal fun Sidebar.named(id: Int): String? = chats[id] ?: talks[id]
