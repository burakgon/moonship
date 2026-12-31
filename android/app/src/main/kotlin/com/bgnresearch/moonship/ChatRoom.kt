package com.bgnresearch.moonship

import android.os.Build
import android.provider.Settings
import androidx.annotation.StringRes
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import com.bgnresearch.moonship.bridge.Bridge
import com.bgnresearch.moonship.bridge.ChatChange
import com.bgnresearch.moonship.bridge.ChatHeld
import com.bgnresearch.moonship.bridge.ChatHello
import com.bgnresearch.moonship.bridge.ChatInside
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.bridge.ChatUnsent
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Project
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.leftFile
import com.bgnresearch.moonship.kit.Status
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File

/** One chat of a computer, as the phone holds it: its [ChatLine] over the
 * computer's current Bridge, and what is drawn. It outlives a Bridge: on the
 * next one it says hello with what it holds and hears only what changed. */
internal class ChatRoom(val host: Computer, val terminal: Int, chat: String,
    /** The conversation goes on in its Terminal's own program: this shows it, and what is written is typed there. */
    val follows: Boolean = false,
    /** It is what a sub-agent of [outer] was given, said and did, and only read. */
    val outer: ChatRoom? = null, val step: String = "") {
    /** The conversation, as the computer names it: another one once a chat had the program in its Terminal go on with that. */
    var chat by mutableStateOf(chat)
        private set
    /** How this phone signs its answers. */
    val by: String = deviceName(host.app)
    /** The computer as it was started then: after another start the number of this Terminal is another's. */
    val keeper = host.profile.greeting
    val line = ChatLine(terminal, "android ${BuildConfig.VERSION_NAME}", by, meant = chat.takeIf { follows })
    var items by mutableStateOf<List<ChatItem>>(emptyList())
        private set
    /** Those of them that only grew since: with each piece of an answer that is written only its own row is drawn again. */
    private val grown = mutableStateMapOf<String, ChatItem>()
    /** One of [items] with all that came of it until now. */
    fun live(item: ChatItem): ChatItem = if (item.grows) grown[item.id] ?: item else item

    /** What [turn] changed as a page of its own shows it (0.29): by its checkpoints' trees as it began and as it ended, and which turn of the chat it is, from
     * one; of several repositories the files of each. None where its checkpoints did not keep both ends. */
    fun pageOf(turn: ChatItem, files: String, session: Session): Panel? {
        val number = items.count { it.kind == "turn" && it.at <= turn.at }.coerceAtLeast(1)
        fun of(part: ChatTurnPart): ChatTurn? = if (part.began == null || part.ended == null) null else ChatTurn(part.began, part.ended, number, files)
        // One that names no repository is of the folder the chat works in.
        if (turn.parts.all { it.name.isEmpty() }) return of(turn.parts.first())?.let { ReviewPage(session, turn = it) }
        val turns = turnParts(turn, session.repositories).orEmpty().mapNotNull { (one, part) -> of(part)?.let { one to it } }
        return when (turns.size) {
            0 -> null
            1 -> turns.single().let { (one, turn) -> ReviewPage(session, turn = turn, repository = one) }
            else -> TurnPage(session, turns)
        }
    }
    var state by mutableStateOf<ChatState?>(null)
        private set
    /** What goes on by itself: its sub-agents, and its commands in the background. */
    var going by mutableStateOf<List<ChatItem>>(emptyList())
        private set
    private val goes = LinkedHashSet<String>()
    /** The turn whose small page of the browser, or whose device, the person put away. */
    var littleGone by mutableStateOf<String?>(null)
    /** The device that is seen small over it. */
    internal var littleScreen by mutableStateOf<LittleScreen?>(null)
    /** They are looked at, in a sheet of their own. */
    var showsGoing by mutableStateOf(false)
    /** The list of what its agent does that stands over the field. */
    var todos by mutableStateOf<Todos?>(null)
        private set
    var hello by mutableStateOf<ChatHello?>(null)
        private set
    var ready by mutableStateOf(false)
        private set
    var connected by mutableStateOf(false)
        private set
    /** The chat said why it can't be opened, in its words. */
    var refused by mutableStateOf<String?>(null)
        private set
    /** Older items may be asked for. */
    var more by mutableStateOf(true)
        private set
    /** Where the part held without a gap up to the end begins ([ChatLine.floor]). */
    var floor by mutableStateOf<Double?>(null)
        private set
    var loadingOlder by mutableStateOf(false)
        private set
    /** Whether its end is followed, or which row somebody reads. */
    val stand = ChatStand()
    /** Where the person left off, for the line over what is new to them. */
    val leftOff = ChatLeftOff()
    /** The files its answers name in plain words. */
    val linked = ChatLinked(line, host.scope)
    /** Bumps on every change, for whoever follows the end. */
    var revision by mutableIntStateOf(0)
        private set
    /** Turns, steps and runs opened by a press. */
    val opened = mutableStateMapOf<String, Boolean>()
    /** A press on the line of one, in this [row], opens or folds it, and that line stays where it is. */
    fun opens(key: String, open: Boolean, row: String) {
        stand.presses(row, open)
        opened[key] = open
    }
    /** The turns that were told folded: one that is opened shows its steps once all of them are here. */
    val turns = ChatTurns(line, host.scope, opened) { stand.presses("f$it", true) }
    /** The copy of the conversation on this phone, with its pictures and pages. Nothing is kept of a computer that is not on it, nor of what goes on in the Terminal once its list names another
     * conversation for that. */
    private inner class Stays(private val copies: ChatCopies) : ChatKept.Store, ChatShelf.Kept, ChatVisualShelf.Kept {
        private val may get() = host.app.has(host.id) && host.sidebar.named(terminal) == chat
        override suspend fun read() = copies.read(host.id, chat)
        override suspend fun write(held: ChatHeld, at: Long) = may && copies.write(host.id, chat, held, at)
        override suspend fun same(at: Long) { if (may) copies.same(host.id, chat, at) }
        override suspend fun find(id: String, into: File) = copies.picture(host.id, chat, id, into)
        override suspend fun keep(id: String, called: String, picture: ByteArrayOutputStream) { if (may) copies.keep(host.id, chat, id, called, picture) }
        override suspend fun page(name: String) = copies.page(host.id, chat, name)
        override suspend fun keepPage(name: String, page: ByteArray) { if (may) copies.keepPage(host.id, chat, name, page) }
    }
    private val stays = if (outer == null && host.app.has(host.id)) Stays(host.app.copies) else null
    /** The pictures of the conversation, as far as they are on this phone. */
    val shelf = ChatShelf(host.scope, ChatShelf.root(host.app),
        { file, picture -> Darkroom.tile(file, picture, host.app.resources.displayMetrics.density) }, stays) { picture, from ->
        val part = line.ask(JSONObject().put("do", "picture").put("id", picture.item).put("n", picture.n).put("from", from))
        // Up to 192 KB at a time, while somebody may be scrolling.
        val data = withContext(Dispatchers.Default) { android.util.Base64.decode(part.getString("data"), android.util.Base64.DEFAULT) }
        ChatShelf.Part(data, part.optInt("bytes"), part.optString("type"))
    }
    /** The files of its computer that a press here brings. */
    val fetched = fetchedOf(host)
    /** Its films and sounds. */
    val plays: ChatPlays by lazy(LazyThreadSafetyMode.NONE) { ChatPlays(this) }
    /** The pages that its answers show. */
    val visuals = ChatVisualShelf(host.scope, stays) { line.ask(it) }
    /** The one that was pressed, while it is looked at. */
    var looking by mutableStateOf<ChatPicture?>(null)
    /** The diagram that was pressed, while it is looked at. */
    var drawing by mutableStateOf<ChatDrawing?>(null)
    /** Where What Ran stands. */
    val ran = RanPlace(line, host.scope)
    /** Since when each step that goes on does, by its computer's clock, where it does not say so itself: as the line of what its agent does now told it, else since
     * this phone saw it begin. */
    private val seen = HashMap<String, Long>()
    private var bridge: Bridge? = null
    /** What this phone has of the conversation by itself, and as of when that is which stands here. */
    val kept: ChatKept = ChatKept(line, host.scope, stays)
    /** It was to be connected while its copy was still read. */
    private var attaches = false
    /** Whether how it stands is known now: its computer is reached, and its program tells it. What goes on turns and counts only then. */
    val knows: Boolean get() = host.online && kept.asOf == null
    /** The conversation that went on in the Terminal ended. */
    val over get() = follows && (refused != null || state?.phase == "ended")
    /** It ended, or its Terminal goes on with another one. */
    val ended get() = over || follows && host.sidebar.talks[terminal] != chat && !inTerminal.changes
    /** Whether something can be written to the agent here: to one in its Terminal only where its computer types it there. */
    val writes get() = outer == null && (!follows || state?.can?.contains("queue") == true)

    // Writing (CONTRACT §5, the composer).
    private val keep = ChatKeep.of(host.app, host.id, chat, keeper?.keeper)
    /** What is written here until the chat has it: it outlives the screen, the connection and the app. */
    val writing: ChatWriting = ChatWriting(line, keep, by, follows, host.scope, { asks.taking }, { asks.written(it) }, { ours(it) != null || agents(it) }, ::answered,
        { host.app.getString(R.string.chat_not_sent) }, { android.os.SystemClock.elapsedRealtime() })
    init {
        writing.computer = host.id
        writing.copied = { FieldOver.of(it, host.app) }
        writing.pastes = { FieldOver.pasted(it, host.app) }
    }
    /** What the agent asks, and what is given for an answer here. */
    val asks: ChatAsking = ChatAsking(line, keep, writing, host.scope, { host.app.getString(R.string.chat_not_sent) }) { android.os.SystemClock.elapsedRealtime() }
    /** What waits for the person elsewhere, and what the agents that its agent began ask. */
    val around = ChatAround(line, host.scope, { app(R.string.chat_not_sent) }) { problem = it }
    /** The pull requests of the conversation. */
    val kin = ChatKinship(line, host.scope, { app(R.string.chat_not_sent) }, { from, text -> writing.quote(from, text) }) { problem = it }
    val pulls = ChatPulls(line, host.scope, { app(R.string.chat_not_sent) }, { text -> writing.write(if (writing.draft.isBlank()) text else writing.draft.trimEnd() + "\n\n" + text) }) { problem = it }
    /** How all of it goes on under another account, or on another computer. */
    val carrying: ChatCarrying by lazy(LazyThreadSafetyMode.NONE) { ChatCarrying(this) }
    /** How another agent goes on in it. */
    val handing: ChatHanding by lazy(LazyThreadSafetyMode.NONE) { ChatHanding(this) }
    /** The scheduled tasks that write into it, and what it changed in each repository. */
    val onward: ChatOnward by lazy(LazyThreadSafetyMode.NONE) { ChatOnward(this) }
    /** Talking into the field instead of typing. */
    val talk = Talk(writing.field, host.scope, takes = asks::speaks).also { asks.talk = it }
    /** What the program in its Terminal is had to show, where the conversation goes on there. */
    val inTerminal: ChatThere = ChatThere(line, keep, writing, host.scope)
    /** What is done with the messages that wait and those that were not sent, and what of them can be brought back. */
    val taken: ChatTaken = ChatTaken(line, writing, host.scope) { android.os.SystemClock.elapsedRealtime() }
    /** What its folder lacks of a project on another computer, brought by way of this phone. */
    val brings: ChatBrings = ChatBrings(line, host.scope) { name -> host.near(name)?.let { there -> { root, path -> ProjectDirectory(there::answerTo).leftFile(root, path) } } }
    val draft: String get() = writing.draft
    val files get() = writing.files
    val outbox get() = writing.outbox
    /** The waiting message that is being changed in the field. */
    val editing get() = writing.editing
    /** The field's words where they are for the card that stands. */
    val instead get() = writing.instead

    /** Puts words into the field that were not typed there: a message of their own, whatever card stands over it. */
    fun write(text: String) = writing.write(text)
    /** What a person types in the field: begun under a card, it is written for that one. */
    fun type(text: String) = writing.type(text)

    /** The Terminal goes on with this conversation after [from]. Where that one is [over], nothing it asked comes back; and what was being written
     * for one that went on in its Terminal, as "/clear" begins it anew there, goes on here: nobody but this phone has it. */
    fun takeOver(from: ChatRoom, over: Boolean) {
        if (!over) return
        from.asks.end()
        if (from.follows) writing.takeFrom(from.writing)
    }

    /** The computer names [chat] for the Terminal. Where a chat had the program there show that one, this goes on with it. */
    fun goesOn(chat: String) {
        if (!follows || chat == this.chat || !inTerminal.goesOn(chat, back.waits)) return
        this.chat = chat
        line.meant = chat
        kept.renamed()
    }

    /** Says the draft and the chosen files: now (read at the agent's next step) or after, in the queue. */
    fun send(now: Boolean) = asks.send(now)

    /** Runs the line in the field, in the chat's folder. */
    fun runLine() {
        writing.runLine(LineSays(app(R.string.foot_run_empty), app(R.string.foot_run_away), app(R.string.foot_run_lost)) { line, why ->
            app(R.string.foot_run_not, line, EngineWords.of(host.app, host.app.resources.configuration.locales[0].language)?.sentences(why) ?: why)
        })
    }

    /** What the chat said to words that went with a card's no, or with a request of their own: refused, they are in the field again. */
    private fun answered(away: ChatAway, why: String?) {
        val card = away.card
        if (card == null) problem = why else asks.answered(card, why, away.request.optString("words"))
    }

    /** What the agent said to an action of one of its notes, by the note's id. */
    val actProblem = mutableStateMapOf<String, String>()

    /** Whether a step that runs is a line of the person's that has no turn to stop with: Claude Code's. */
    fun stopsLine(item: ChatItem) = item.json.opt("by") == "you" && item.json.opt("verb") == "run" && hello?.agent == "claude"

    /** Whether this phone does what a note's [action] says by itself: it shows the Terminal, or what there is to choose, also while the computer is away. */
    fun ownAct(action: String) = action == "signin" || action == TERMINAL || action == Helps.SIGN_IN || action == Helps.ACCOUNT || action == Helps.MODEL || action == Helps.UPDATE

    fun act(item: ChatItem, action: String) {
        // Signing in is done in the agent's own program, in the Terminal.
        if (action == "signin" || action == Helps.SIGN_IN || action == TERMINAL) return showTerminal()
        actProblem.remove(item.id)
        if (action == Helps.ACCOUNT) { continuing = true; return }
        if (action == Helps.MODEL) { choosing = true; return }
        if (action == ChatBrings.AGAIN) brings.again(item.text)
        // The Undo of a going back is the chat's own request (0.29), as the window asks it: why it was not done stands where a going back says so.
        if (action == "undo") return press { inTerminal.undo() }
        // A second press on the same button, before the first is heard, would say the same once more.
        val pressed = "${item.id} $action"
        if (!acting.add(pressed)) return
        host.scope.launch {
            try { if (action == "stop" && stopsLine(item)) line.stopShell() else line.act(item.id, action) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refused: ChatRefusal) { actProblem[item.id] = refused.words }
            catch (_: Exception) {}
            finally { acting.remove(pressed) }
        }
    }
    /** What was pressed and is not heard yet: each by its item and what it does. */
    private val acting = HashSet<String>()

    /** Where the sign-in for the failure [note] is, or that of none, as its program tells it (0.57). */
    fun signsSay(note: String?): String? = state?.signs?.takeIf { it.note == note }?.says

    /** Nobody is signed in: the agent's own sign-in begins in the chat, or with a program from before 0.57 in its Terminal. */
    fun signIn() { if (state?.signs != null) press { line.signIn() } else showTerminal() }

    /** The agent's own program, in the Terminal: one that goes on there only comes into view. */
    fun showTerminal() {
        if (follows) host.sessions[terminal]?.let { host.showTalk(it, asChat = false) } else changeForm("terminal")
    }

    /** A change of form that waits for the person's word: it would stop what runs, or it was refused. */
    var formQuestion by mutableStateOf<String?>(null)
    /** Why the program would not change its form, in its words. */
    var formProblem by mutableStateOf<String?>(null)
    /** On the way to the other form, from stopping what runs until the program has changed. */
    var formChanging by mutableStateOf(false)
        private set

    /** Whether its turn goes on through a change of form: its agent's own program joins the conversation where it
     * is, as Codex's does. */
    val keepsItsTurn: Boolean get() = state?.can?.contains("terminal") == true

    /** Only while nothing runs, unless it goes on through it; otherwise what would be stopped is said first. */
    fun changeForm(form: String) {
        if (early()) return
        formProblem = null
        if (state?.working == true && !keepsItsTurn) formQuestion = form else form(form)
    }

    /** Chat or terminal: the same conversation, the other way. The program changes it only while nothing runs,
     * so what runs is stopped first, once the person said so; one whose turn goes on through it changes at once. */
    fun form(form: String) {
        if (formChanging) return
        // What the question named is what ran then.
        if (early()) { formQuestion = null; return }
        formChanging = true
        formProblem = null
        host.scope.launch {
            try {
                if (state?.working == true && !keepsItsTurn) {
                    line.stop(state?.can?.contains("hard") == true)
                    withTimeoutOrNull(20_000) { snapshotFlow { state?.working == true }.first { !it } }
                }
                line.control("form", form)
                formQuestion = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refused: ChatRefusal) {
                formProblem = refused.words
                formQuestion = form
            } catch (_: Exception) {
                formQuestion = null
            } finally {
                formChanging = false
            }
        }
    }

    /** The oldest card that waits for an answer. */
    val asking: ChatItem? get() = openAsks(state?.asks.orEmpty(), items).firstOrNull()

    /** What it waits for is stopped, where no turn runs that a stop would be for. */
    fun halt() { host.scope.launch { try { line.stop(false) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} } }

    /** What comes back from the agent that it has not processed. */
    val unread = ChatUnread(line, writing, host.scope)
    val stops = ChatStop(line, host.scope, unread)
    fun stop() { if (stops.stop()) writing.feels(Felt.Heard) }

    fun go() {
        if (early()) return
        host.scope.launch { try { line.go() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    fun option(id: String, value: String) = press { line.option(id, value) }
    fun begins(access: String) = press { line.begins(access) }

    private val offered = ReadOnce<List<JSONObject>>(host.scope)
    /** The agent's commands for "/". */
    val commands get() = offered.value
    /** The command of Moonship's that [words] are, with what follows it: it runs at once, whatever the agent does. */
    fun ours(words: String) = Slash.typed(words, hello?.agent.orEmpty(), state, commands.orEmpty())
    /** Whether [words] are one of the agent's own commands: that is a turn of its own, and waits for it. */
    fun agents(words: String) = Slash.agents(words, commands)

    fun readCommands() {
        if (ready) offered.read { line.commands() }
    }

    private val named = ReadOnce<NamedFiles>(host.scope)
    /** The files of the workspace for "@". */
    val paths get() = named.value
    val readsPaths get() = named.reads
    val pathsFailed get() = named.failed

    /** Where its agent works now, as its program tells it: a conversation can go on in another folder. */
    private var folder by mutableStateOf<String?>(null)
    /** The same, and where it does not tell its Terminal's folder; it names files from there. */
    fun folder(session: Session): String = folder ?: session.facts.folder

    /** Those a person is likely to name, the likeliest first: opened lately on this phone, and what the conversation is about. */
    fun lately(session: Session) = host.projects.opened.from(folder(session)) + usedIn(items)

    /** They are read anew for each "@": the agent makes files meanwhile. */
    fun readPaths(session: Session) {
        val greeting = host.profile.greeting
        // The chat's own folder, once its hello says which; the Terminal's where it names none.
        if (hello == null) return
        val folder = this.folder ?: session.facts.folder.ifEmpty { null }
            ?: host.projects.listing.workspace(session.id)?.folder.orEmpty()
        if (folder.isEmpty() || greeting == null) return
        val all = session.repositories
        named.read(anew = true) { soon ->
            suspend fun list(of: Project) = of.documents(greeting).catalog()
            suspend fun named(paths: List<String>) = withContext(Dispatchers.Default) { NamedFiles.of(paths) }
            val own = list(Project(session.id, folder) { host.request(it) })
            if (all.isEmpty()) return@read named(own.paths)
            // Those of the project's other repositories come after its own, each by the way to it from the folder the agent works in.
            soon(named(own.paths))
            named(filesOfAll(FilePlace(folder), own, all) { list(Project(it.id, it.folder) { command -> host.request(command) }) }.flatMap { it.near })
        }
    }

    init {
        writing.resume()
        writing.onSaid = {
            taken.forget()
            leftOff.reads()
        }
        asks.onAnswer = leftOff::reads
        line.onChange = {
            changed(it)
            tellsInner(it)
        }
        if (outer == null) {
            line.onInside = ::lies
            line.onInsideGrew = { grow -> inner.values.any { it.inside?.grew(grow) == true } }
        }
        visuals.begins()
        kept.read {
            if (kept.shows) leftOff.kept(items)
            if (attaches) attach()
        }
        line.onEnd = { error ->
            parted()
            ready = false
            refused = line.refused?.takeUnless { late() }
            if (over) asks.end()
            ended(error)
        }
    }

    /** Nothing came but more of [ids]; whether nobody but their own rows has to know. */
    private fun grew(ids: Set<String>): Boolean {
        val more = ids.map { line.item(it) ?: return false }
        if (more.any { !it.grows } || leftOff.waits(ids)) return false
        for (item in more) grown[item.id] = item
        stand.heard(line.items)
        revision++
        return true
    }

    private fun changed(change: ChatChange) {
        kept.told(change.gone)
        if (change.grew && grew(change.items)) return
        val before = items
        val met = ready
        items = line.items.toList()
        if (grown.isNotEmpty()) grown.clear()
        state = line.state
        pulls.told(line.state?.pulls.orEmpty())
        // The ids of another conversation may be those of this one, and its agent and its folder others. One that goes on in its Terminal is the same in another process of its agent,
        // as after that was woken: what is known of its messages stays right.
        val anew = hello != null && line.hello?.chat != hello?.chat
        val another = anew && !(follows && line.hello?.agent == hello?.agent)
        if (anew) visuals.anew(another)
        if (another) {
            shelf.clear()
            ran.close()
            leftOff.forget()
            endFind()
        }
        if (anew) {
            asks.anew()
            taken.forget()
            offered.forget()
            named.forget()
            tells.forget()
            onward.forget()
            back.forget()
            unread.forget()
            linked.forget()
        }
        hello = line.hello
        visuals.told(hello?.visuals)
        val works = line.folder?.ifEmpty { null }
        // The files that "@" names are those of the folder before it.
        if (folder != null && works != folder) named.forget()
        folder = works
        ready = line.ready
        if (ready && !met && problem == app(R.string.chat_not_yet)) problem = null
        more = line.more
        floor = line.floor
        if (another) opened.clear()
        if (change.reset) {
            back.forget()
            linked.forget()
        }
        // Told anew from a later place on, it lacks what somebody began to read meanwhile: that comes, and they are there again.
        if (change.reset && !another) stand.reads?.takeIf { key -> key.drop(1).let { id -> line.item(id) == null && before.any { it.id == id } } }?.let { key ->
            val under = stand.under
            turns.reach(key.drop(1), most = 3) { goTo = Jump(key, under = under) }
        }
        stand.heard(items, change.reset)
        leftOff.told(items, ready)
        turns.told(before)
        // The message was gone back to elsewhere: there is nothing to ask of it any more.
        if (rewinding?.id in change.gone) rewinding = null
        for (id in change.items) if (line.item(id)?.let { it.state == "doing" || it.kind == "thought" && it.open } != true) seen.remove(id) else if (met) seen.putIfAbsent(id, clock())
        // Of what was told: with each step that ends all that was ever done is not looked through.
        if (change.reset) goes.clear()
        for (id in change.items) if (line.item(id)?.goesOn == true) goes += id else goes -= id
        goes -= change.gone
        goes.mapNotNull(line::item).sortedBy { it.at }.let { if (it != going) going = it }
        val list = listed()
        if (list !== todos?.item) todos = list?.let(::Todos)?.takeIf { it.steps.isNotEmpty() }
        state?.now?.let { now -> if (now.item != null && now.since != null) seen[now.item!!] = now.since!! }
        taken.told()
        asks.told(change)
        around.told()
        inTerminal.told()
        brings.told()
        if (over) asks.end()
        if (change.ready) {
            missed = 0
            unread.ready()
            stops.ready()
            back.ready()
        }
        revision++
    }

    /** The list that stands now. Its program says which and until when; one of before 0.49 does not, and has that of the turn that runs. */
    private fun listed(): ChatItem? {
        val told = state?.todos
        return if (told != null) line.item(told.item) else if (line.hello?.tellsTodos == true || state?.working != true) null else items.lastPlan()
    }

    /** The time by the clock of its computer, which what it tells is counted by: as its program said hello with it (0.48), else as the computer tells it. */
    fun clock(): Long = byIts(System.currentTimeMillis())
    /** What this phone's clock says at [time], by that one. */
    private fun byIts(time: Long) = time + (hello?.ahead ?: ((host.clockOffset ?: 0) * 1_000))
    /** The time as of which it stands so, by that clock: now, while its program tells it. */
    fun clockThen(): Long = byIts(kept.asOf ?: System.currentTimeMillis())

    /** Since when a step goes on, by that clock; none where nobody knows. */
    fun since(item: ChatItem): Long? =
        item.json.optLong("began").takeIf { it > 0 } ?: state?.now?.takeIf { it.item == item.id }?.since ?: seen[item.id]

    /** What lies in this step of [outer], as its line. */
    val inside: ChatInside? = outer?.let { of -> ChatInside(of.line, step, host.scope) { of.helper(step) } }

    // The sub-agents of a conversation, each read as one of its own.
    private val inner = LinkedHashMap<String, ChatRoom>()
    /** Every sub-agent it had, the one that began last first; none until its program was asked, and of one that does not know them. */
    var helpers by mutableStateOf<List<ChatItem>?>(null)
        private set
    /** The one that is read beside the chat, or was last. */
    var reads by mutableStateOf<String?>(null)

    /** The conversation this is, or that its sub-agent works for. */
    val root: ChatRoom get() = outer?.root ?: this

    /** A sub-agent's step, wherever it is known from. */
    fun helper(step: String): ChatItem? = line.item(step) ?: helpers?.firstOrNull { it.id == step } ?: inner.values.firstNotNullOfOrNull { it.line.item(step) }

    /** What the sub-agent that [step] began was given, said and did: the same for whoever comes back to it. */
    fun inside(step: String): ChatRoom {
        outer?.let { return it.inside(step) }
        inner[step]?.let { return it }
        // Those that nobody looks at are forgotten, but for the last few.
        for (old in inner.filterValues { it.drawn == 0 }.keys.toList().dropLast(5)) inner.remove(old)?.close()
        return ChatRoom(host, terminal, "$chat/$step", outer = this, step = step).also { inner[step] = it }
    }

    /** Its program lists every sub-agent the conversation had. One of before knows no such list: then those that are here are all there is to tell. */
    suspend fun bringHelpers() {
        outer?.let { return it.bringHelpers() }
        val told = try { line.agents() } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { return }
        helpers = told.map { line.item(it.id) ?: it }
    }

    /** What lies in a step came: its own page has it, and the list. */
    private fun lies(item: ChatItem) {
        hearsHelper(item)
        for (one in inner.values) one.inside?.told(listOf(item))
    }

    private fun hearsHelper(item: ChatItem) {
        val all = helpers ?: return
        if (item.kind != "step" || item.json.optString("verb") != "agent") return
        helpers = if (all.any { it.id == item.id }) all.map { if (it.id == item.id) item else it } else listOf(item) + all
    }

    private fun tellsInner(change: ChatChange) {
        if (change.ready || change.reset) {
            if (helpers != null) host.scope.launch { bringHelpers() }
            for (one in inner.values) one.again()
            return
        }
        val came = change.items.mapNotNull(line::item)
        came.forEach(::hearsHelper)
        for (one in inner.values) one.inside?.told(came, change.gone)
    }

    /** Asked for anew: the conversation it is of is there again, or a person wants it once more. */
    fun again() {
        bridge = null
        line.close()
        attach()
    }

    /** Over the conversation it is of, which tells it to come again once that is there. */
    private fun attachInside(of: ChatRoom) {
        if (!of.line.ready) return of.attach()
        if (line.connected) return
        refused = null
        connected = try {
            line.connect(checkNotNull(inside)::open)
            true
        } catch (_: LinkException) { false }
    }

    /** On the computer's current Bridge, if it is not already. */
    fun attach() {
        if (outer != null) return attachInside(outer)
        val current = host.bridge
        if (current == null || !current.active || !host.interactive) {
            close()
            return
        }
        if (current === bridge && line.connected) return
        // What stands here by itself comes first: then it is told only what changed since.
        attaches = kept.reads
        if (attaches) return
        bridge = current
        refused = null
        kept.connects()
        line.last = wanted()
        // What came meanwhile is known once the chat is told anew.
        leftOff.told(items, ready = false)
        try {
            line.connect { opening, receive, end -> current.chat(terminal, opening, receive, end) }
            connected = true
        } catch (_: LinkException) {
            connected = false
        }
    }

    /** How many of the last items it is told where that is not what changed since. Where somebody reads further up, as many as there may be: how many came under what they read nobody knows here. */
    fun wanted(): Int = if (stand.place == null) LAST else ChatCopies.ITEMS

    /** Whether a chat that is said not to be there is only late: its computer's list names it. One that has much to do needs longer to begin to follow a
     * conversation than it waits for that. Said a few times in a row, it is believed. */
    private fun late(): Boolean {
        val listed = host.sidebar.chats[terminal] ?: host.sidebar.talks[terminal]
        missed = if (listed == chat && missed < LATE) missed + 1 else 0
        return missed > 0
    }

    /** How often in a row it was said not to be there. */
    private var missed = 0

    /** A chat that ended while its Bridge lives tries again, once a second, while it is drawn or something said in it has not gone. */
    private fun ended(error: LinkException) {
        if (refused != null || outer != null) return
        host.scope.launch {
            delay(1_000)
            if (!connected && host.bridge === bridge && bridge?.active == true && (drawn > 0 || writing.goes)) {
                bridge = null
                attach()
            }
        }
    }

    /** How many screens draw this chat now. */
    var drawn = 0

    /** The answer of it that is read aloud. */
    var aloud by mutableStateOf<AloudReading?>(null)
        private set

    /** Reads [answer] aloud, and nothing else any more. */
    fun readAloud(answer: ChatItem, speech: AloudSpeech, rate: Float) {
        aloud = AloudReading.begins {
            AloudReading(answer.id, speech, rate, host.scope, { PhoneVoice(host.app, it) }) { why ->
                aloud = null
                if (why != null) problem = if (why.isEmpty()) app(R.string.aloud_failed) else app(R.string.aloud_failed_why, why)
            }
        }.takeIf { !it.ended }
    }

    fun close() {
        aloud?.end()
        plays.end()
        fetched.end()
        for (one in inner.values) one.close()
        attaches = false
        line.close()
        parted()
        bridge = null
    }

    /** The connection is no more. What was asked of the conversation as it stood is not asked of what goes on in it by the next. */
    private fun parted() {
        kept.parted()
        connected = false
        leftOff.told(items, ready = false)
        asks.rest()
        stops.lost()
        back.lost()
        inTerminal.lost()
    }

    /** Its tab is gone. The words that nobody has, those for what it asked too, to be taken along. */
    fun closed(): String? {
        asks.end()
        return writing.closed()
    }

    /** Asks for older items, one page at a time; whether it did. */
    fun older(): Boolean {
        if (!more || loadingOlder || !ready) return false
        loadingOlder = true
        host.scope.launch {
            try {
                line.older(60)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
            } finally {
                loadingOlder = false
            }
        }
        return true
    }

    /** One that was not sent, or that may have arrived, was said once more by the person. */
    fun saidAgain(item: ChatItem) = writing.said(item.id)

    /** The item whole: a long output or diff. */
    fun whole(id: String) {
        host.scope.launch {
            try { line.whole(id) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
        }
    }

    // The queue as cards (0.29): each waiting message changed, sent now, taken out or moved; the queue paused and resumed.
    /** Why a request of the queue, a takeback or a compaction was refused, in the chat's words. */
    var problem by writing::problem

    /** What the person takes over from the prompt of the agent's own program, until it is out of there. */
    private var moving by mutableStateOf<String?>(null)
    /** What stands in that prompt and was not sent (0.49). None is told while a waiting message is changed in the field. */
    val unsent: ChatUnsent? get() = state?.unsent?.takeIf { !kept.shows && editing == null && it.text != moving }

    /** Goes on with it in the field here, under what stands there. */
    fun moveHere() {
        val words = unsent?.takeIf { it.takes }?.text ?: return
        if (early()) return
        moving = words
        writing.goOn(words)
        request {
            try {
                line.take(words)
                // That it is gone is told a moment later: until then its line does not come back.
                delay(Turned.WHILE)
            } finally { moving = null }
        }
    }

    /** What the agent proposes to say next (0.49), while nothing stands in the field and no card asks for it. */
    val proposed: String? get() = state?.proposes?.takeIf { !kept.shows && writing.clear && !writing.anew && writing.draft.isEmpty() && asks.taking?.away != false }
    /** It stands in the field then, to be changed or sent: these [words], where another was proposed since one began to take them. */
    fun useProposed(words: String? = proposed) { if (proposed != null && words != null) writing.goOn(words) }

    private fun request(work: suspend () -> Unit) { asked(work) }

    /** What is asked of the conversation as one sees it. While that is not all there is, it is not asked: by the time it were heard the conversation may have gone on, or be another. */
    private fun press(work: suspend () -> Unit) { if (!early()) asked(work) }

    /** Whether it is too early for that, which is said over the field until it no longer is. */
    fun early(): Boolean = (!there).also { if (it) problem = app(R.string.chat_not_yet) }

    /** Whether the chat did it. */
    private fun asked(work: suspend () -> Unit): Deferred<Boolean> {
        problem = null
        return host.scope.async {
            try {
                work()
                return@async true
            } catch (cancelled: CancellationException) { throw cancelled }
            catch (refused: ChatRefusal) { problem = refused.words }
            catch (_: Exception) {}
            false
        }
    }

    /** The messages that wait, in their order. */
    val waiting: List<ChatItem> get() = state?.queue.orEmpty().mapNotNull { id -> items.firstOrNull { it.id == id && it.kind == "user" } }

    /** Nothing was said in it yet: it tells at most what was made for it. */
    val untouched: Boolean get() = ready && items.all { it.tellsPlace } && waiting.isEmpty()
    /** The agent sleeps, or is on its way back from there: what waits goes once it is awake. */
    val sleeps by derivedStateOf { items.any { it.kind == "note" && it.id == ASLEEP } }

    /** Takes a message to another [place] in the queue, counted from 0 without it. */
    fun move(id: String, place: Int): Deferred<Boolean> = asked { line.move(id, place) }

    // Taking a turn back (0.29): Edit from Here, Undo; Fork and Continue start a chat of their own.
    /** Where the list goes, once: a step of those that go on, a turn whose commands were asked for, what was found. */
    var goTo by mutableStateOf<Jump?>(null)
    /** The row it went to so, while a ring stands about that. */
    var landed by mutableStateOf<Landed?>(null)
    /** What is looked for in all of the conversation: its bar stands in the place of the field. */
    var finding by mutableStateOf<ChatFinding?>(null)
        private set
    /** The words of it that light up where the chat went. */
    var lights by mutableStateOf<Lights?>(null)
        private set
    /** What was opened for that, which folds again as one goes on. */
    private var foundOpen = emptySet<String>()

    fun find() {
        if (finding == null) finding = ChatFinding(line, host.scope) { one, words -> go(one, words, host.app.settings.shows) }
    }

    /** Who puts it away reads on where it was found. */
    fun endFind() {
        finding?.end()
        finding = null
        lights = null
        foundOpen = emptySet()
    }

    /** The chat goes to [one] that was found, wherever that is: what is not here comes first, then what it is in opens, of the work as much of it as a chat [shows]. The [words] light up there. */
    fun go(one: ChatFinding.One?, words: String, shows: Shows) {
        turns.stays()
        if (one == null) return run { lights = null }
        val here = line.item(one.id) != null && !turns.far(one.id) && (one.turn == null || line.item(one.turn)?.let(line::lacks) != true ||
            chatRows(items, opened, state?.working == true, shows, left = turns.left).any { it.whole == one.id })
        if (here) goes(one, words, shows) else turns.reach(one.id, one.turn) { goes(one, words, shows) }
    }

    private fun goes(one: ChatFinding.One, words: String, shows: Shows) {
        val item = line.item(one.id)
        val before = opened.filterKeys { it !in foundOpen }
        val open = LinkedHashSet<String>()
        if (item != null) {
            // All of a long message, and what it quotes where only that says it; of a step its line, where that says it.
            if (item.kind == "user") open += "said-${item.id}"
            if (item.kind == "user" && words.isNotEmpty() && quotesOf(item.text)?.own?.places(words)?.isEmpty() == true) open += "quotes-${item.id}"
            open += toSee(item, items, before, shows, turns.left, one.turn ?: item.turn, itself = item.kind != "step" || item.about?.places(words)?.isEmpty() == true)
        }
        val rows = chatRows(items, before + open.associateWith { true }, state?.working == true, shows, left = turns.left)
        // What stands over the field, as a list at work or a card, has no place of its own: its turn has.
        val row = rows.firstOrNull { it.whole == one.id } ?: rows.firstOrNull { it is ChatRow.Fold && it.turn.id == one.turn || it is ChatRow.Working && it.turn.id == one.turn }
        for (key in foundOpen) if (key !in open) opened.remove(key)
        foundOpen = open.filterTo(HashSet()) { before[it] != true }
        for (key in foundOpen) opened[key] = true
        lights = if (row == null || words.isEmpty()) null else Lights(row.key, words)
        if (row != null) goTo = Jump(row.key, middle = true)
    }
    /** A file, and a line of it, that a quote was pressed for: the chat opens it as a link in its words. */
    var leadsTo by mutableStateOf<String?>(null)
    /** Goes to where [quote] was said before the message [before], and that lights up there. */
    fun leadsBack(quote: SaidQuote, before: String?) {
        whereWritten(quote)?.let { (path, line) -> return run { leadsTo = "$path:$line" } }
        val end = items.indexOfFirst { it.id == before }.let { if (it < 0) items.size else it }
        val said = whereSaid(quote, items.subList(0, end)) ?: return run { host.notice = R.string.quote_gone }
        go(ChatFinding.One(said.id, quote.first, said.turn, 1, null), quote.first.take(120), host.app.settings.shows)
    }
    /** The line that what was read folded into: it stands at the top. */
    var sought by mutableStateOf<String?>(null)

    /** Opens [turn] at every command in it, of the work as much of it as a chat [shows], and brings its beginning into sight. */
    fun openCommands(turn: String, shows: Shows) = turns.open(turn) {
        for (key in commandsOf(turn, items, opened, shows)) opened[key] = true
        goTo = Jump("f$turn")
    }

    /** The message asked about for Edit from Here, while the question is open. */
    var rewinding by mutableStateOf<ChatItem?>(null)
    private val back = ChatBack(line, host.scope, {
        inTerminal.answered(it)
        writing.rewound(it.optString("text"), it.optJSONArray("files").objects())
    }) { problem = it }

    /** Back to before [item]: what came since goes, its words come into the field; the files too where [files]. */
    fun rewind(item: ChatItem, files: Boolean) {
        problem = null
        // In every repository or in none: the question named them. It said, too, that whatever the agent does is stopped for it.
        back.go(item.id, files, all = items.filesBack(item, hello?.folder.orEmpty()).size > 1, stop = "anytime" in state?.can.orEmpty())
    }

    /** The file that the agent in the Terminal gets before it can go back there, while that is asked about. */
    var settingUp by mutableStateOf<String?>(null)
    fun setUp() = press { line.control("set-up") }

    /** What the agent tells of itself and of the conversation once it is asked. */
    val tells = ChatTells(line, host.scope)
    /** Where its About stands. */
    val about = AboutPlace()

    /** "Go On at …": the turn goes on by itself once the plan's window starts anew; "off" takes it back. */
    fun goOn(at: String) = press { line.goOn(at) }
    /** The note that a folder is chosen for, as that of the conversation is gone. */
    var picksFolder by mutableStateOf<ChatItem?>(null)
    /** It goes on in [folder]; why it does not stands under its note. */
    fun goesTo(note: ChatItem, folder: String) {
        actProblem.remove(note.id)
        press {
            try { line.goesTo(note.id, folder) } catch (refused: ChatRefusal) { actProblem[note.id] = refused.words }
        }
    }
    fun endGoal() = press { line.goal("") }
    fun shorten(first: Boolean) = press { line.shorten(first) }
    fun endServer(port: Int) = press { line.endServer(port) }

    fun compact() = press { line.compact() }

    fun clear() = press { inTerminal.begin() }

    /** The picker of Continue with Another Agent is open, because its plan ran out or it failed. */
    var continuing by mutableStateOf(false)
    /** The list of its models is open, because the one it has does not answer. */
    var choosing by mutableStateOf(false)

    companion object {
        /** The action of a card or a note that leads to the agent's own program. */
        const val TERMINAL = "terminal"
        /** So many times in a row a chat that the list names is asked for again. */
        private const val LATE = 4
        /** So many of the last items are told at first. */
        private const val LAST = 40

        fun deviceName(app: android.content.Context): String =
            Settings.Global.getString(app.contentResolver, "device_name")?.takeIf { it.isNotBlank() } ?: Build.MODEL
    }
}

/** Stops the turn that runs, and no other: said into a connection that was lost it is said again once the chat is there, if that turn still
 * runs then and nobody stops it. From the press until the turn had its time to end no second one goes: in a Terminal it would be another Esc, which means
 * something else there. */
@Stable
internal class ChatStop(private val line: ChatLine, private val scope: CoroutineScope, private val unread: ChatUnread? = null) {
    /** It was asked for, and the chat has not said yet what came of that. */
    private var asked by mutableStateOf(false)
    /** The time is over in which a turn ends after a stop. */
    private var late by mutableStateOf(false)
    /** When the turn that is to end began, until the chat has heard so. */
    private var turn: Long? = null
    private var asking: Job? = null

    /** Whether the next stop ends the agent itself, and what it runs in the background with it: its program offers that once the turn went on after one. */
    fun ends(chat: ChatState?) = chat != null && "hard" in chat.can
    /** Whether one is on its way: no other is to go meanwhile. */
    fun turns(chat: ChatState?) = asked || chat?.phase == "stopping" && !ends(chat) && !(chat.follows && late)

    /** Whether it goes. */
    fun stop(): Boolean {
        val chat = line.state?.takeUnless(::turns) ?: return false
        say(chat)
        return true
    }

    private fun say(chat: ChatState) {
        asked = true
        turn = chat.began
        asking?.cancel()
        if (!line.ready) return
        asking = scope.launch {
            try { line.stop(ends(chat), again = true, take = unread?.withStop()).let { unread?.given(it) } }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (_: ChatRefusal) { unread?.stays() }
            catch (_: Exception) {}
            turn = null
            // The chat tells by then what came of it, or there was nothing to stop.
            delay(Turned.WHILE)
            asked = false
        }
    }

    /** Follows a stop that was heard, by the computer's [clock]: once the turn had its time to end the next press is another one. Its program says so in words then (0.49). */
    suspend fun follows(clock: () -> Long) {
        late = false
        val chat = line.state?.takeIf { it.phase == "stopping" } ?: return
        val now = chat.now
        if (now == null || now.text == STOPPING) delay((TIME - (now?.since?.let { clock() - it } ?: 0L)).coerceIn(0L, TIME))
        late = true
    }

    fun lost() {
        asking?.cancel()
        if (turn == null) asked = false
    }

    fun ready() {
        val began = turn ?: return
        val chat = line.state
        if (chat?.working == true && chat.began == began && chat.phase != "stopping") return say(chat)
        turn = null
        asked = false
    }

    private companion object {
        /** So long a turn has to end, as its program counts it, too. */
        const val TIME = 10_000L
        const val STOPPING = "Stopping…"
    }
}

/** What is drawn, row by row, from a chat's items (CONTRACT §5). */
internal sealed interface ChatRow {
    val key: String

    data class Said(val item: ChatItem) : ChatRow { override val key = "u" + item.id }
    /** [apart]: between it and the words over it work was done that is out of sight. [depth]: how far in a sub-agent said it. */
    data class Words(val item: ChatItem, val apart: Boolean = false, val depth: Int = 0) : ChatRow { override val key = "t" + item.id }
    data class Thought(val item: ChatItem, val depth: Int) : ChatRow { override val key = "h" + item.id }
    /** [holds]: what is told of a sub-agent's own doing, in rows under it; none where nothing is. */
    data class Step(val item: ChatItem, val depth: Int, val holds: Holds? = null) : ChatRow {
        override val key = "s" + item.id
        /** Some of its [steps], and what it [says]. */
        data class Holds(val steps: Boolean, val says: Boolean)
    }
    /** Three sub-agents or more, begun in a row: one line, [open] by a press, with a row for each of them under it. */
    data class Crew(val id: String, val items: List<ChatItem>, val open: Boolean = false) : ChatRow { override val key = "g" + id }
    /** Steps in a row that ended, beyond the last three of these in a running turn; or, where what worked is hidden, a run of it. [open] by a press. */
    data class Run(val id: String, val items: List<ChatItem>, val open: Boolean = false) : ChatRow { override val key = "r" + id }
    /** A finished turn, folded with the pictures of its work or open, and how many steps it holds, of which so many [failed] at last. [opens]: a press shows more than
     * is in sight. */
    data class Fold(val turn: ChatItem, val open: Boolean, val pictures: List<ChatPicture>, val steps: Int = 0, val opens: Boolean = true, val failed: Int = 0,
        /** The last of those that are one with it, how long all of them took, and whether they still go on. */
        val last: ChatItem = turn, val ms: Long = turn.json.optLong("ms", -1), val goes: Boolean = false,
        /** All of them. */
        val all: List<String> = listOf(turn.id)) : ChatRow {
        override val key = "f" + turn.id
    }
    /** Under a [message] that was sent into the work of [turns]: what followed it, folded or [open]. */
    data class Followed(val message: ChatItem, val went: Went, val open: Boolean, val turns: List<String>) : ChatRow { override val key = "w" + message.id }
    /** Over what a turn that runs has done: for how long it has worked, where its line stands once it is over; or that it [asks] the person something. */
    data class Working(val turn: ChatItem, val asks: Boolean = false) : ChatRow { override val key = "f" + turn.id }
    /** The list its agent kept in a finished turn. */
    data class Listed(val item: ChatItem) : ChatRow { override val key = "p" + item.id }
    /** Under the line of a turn that was opened and is not all here: that the rest of its [steps] is on its way, or did not come. */
    data class Rest(val turn: ChatItem, val steps: Int, val failed: Boolean) : ChatRow { override val key = "x" + turn.id }
    /** Under a finished turn's last words: the files it changed, what ran in it, and the buttons that copy those [words] and go on from them. [newest]: the
     * last of these. [file]: the way to the one it changed, where it was one. */
    data class Foot(val turn: ChatItem, val words: ChatItem?, val newest: Boolean = false, val file: String? = null,
        /** The turn that tells what ran: of several that are one it is said once, under the last. */
        val ran: ChatItem? = turn,
        /** Its files are said there. */
        val files: Boolean = true) : ChatRow { override val key = "c" + turn.id }
    /** Those steps of a turn, or of what a message was sent for into one, [id], that are of a kind no chat shows: [open] they stand in their places. */
    data class Hidden(val id: String, val items: List<ChatItem>, val open: Boolean = false) : ChatRow { override val key = "k" + id }
    data class Answered(val item: ChatItem) : ChatRow { override val key = "a" + item.id }
    data class Note(val item: ChatItem) : ChatRow { override val key = "n" + item.id }
    /** A turn that ended with a failure of its own, or was cut off, where no note says why. */
    data class Lost(val turn: ChatItem) : ChatRow { override val key = "l" + turn.id }
    data class Other(val item: ChatItem) : ChatRow { override val key = "o" + item.id }
    /** The place of what is on its way: between what is held from long before and the part held without a gap up to the end. */
    data object Between : ChatRow { override val key = "between" }
    /** Where the person left off, over what was said since. */
    data object New : ChatRow { override val key = "new" }

    /** The place of the first of what it shows. */
    val at: Double get() = when (this) {
        is Said -> item.at
        is Words -> item.at
        is Thought -> item.at
        is Step -> item.at
        is Run -> items.first().at
        is Crew -> items.first().at
        is Hidden -> items.first().at
        is Fold -> turn.at
        is Followed -> message.at
        is Working -> turn.at
        is Listed -> item.at
        is Rest -> turn.at
        is Foot -> turn.at
        is Answered -> item.at
        is Note -> item.at
        is Lost -> turn.at
        is Other -> item.at
        Between, New -> Double.NEGATIVE_INFINITY
    }
}

/** A step opened from the strip of what goes on by itself: it shows also where only messages do. */
internal fun stripKey(id: String) = "strip:$id"

/** What stands for the line of sub-agents that begins with [id], among what is open. */
internal fun crewKey(id: String) = "crew:$id"

/** What has to be open so that one of the steps [of] these has a row of its own, where this is the line that folds it away. */
internal fun ChatRow.folds(of: Set<String>): String? = when {
    this is ChatRow.Run && !open && items.any { it.id in of } -> "run$id"
    this is ChatRow.Crew && !open && items.any { it.id in of } -> crewKey(id)
    this is ChatRow.Hidden && !open && items.any { it.id in of } -> hiddenKey(id)
    else -> null
}

/** What went well: a finished thought, or a step done with no exit or exit 0 (feed.rs `worked`). */
private fun wentWell(item: ChatItem) = when (item.kind) {
    "thought" -> !item.open
    "step" -> item.json.has("mended") || item.state == "done" && (item.json.opt("exit") as? Number)?.toDouble().let { it == null || it == 0.0 }
    else -> false
}

/** Who sent a message the person did not write, as the computer names it (`chat::sender`): a scheduled task by its name,
 * else its `by`; none for the person's own, nor for words typed into the agent's own Terminal (`by` "Terminal"). */
internal fun sender(item: ChatItem): String? {
    if (item.kind != "user") return null
    item.json.optJSONObject("task")?.let { task -> (task.opt("name") as? String)?.let { return "Scheduled task “$it”" } }
    return (item.json.opt("by") as? String)?.trim()?.takeIf { it.isNotEmpty() && it != "Terminal" }
}

/** The part of Moonship that gave the agent the words of [item], where one did (`chat::part_of`): they are Moonship's, and no message of the person's. One that was not sent is
 * the person's to do something about, as any other. */
internal fun partOf(item: ChatItem): String? = if (item.kind != "user" || item.json.has("task") || item.state in setOf("failed", "unsure")) null
    else (item.json.opt("by") as? String)?.takeIf { it in PARTS }

private val PARTS = setOf("Pull requests")

/** Whether the computer put its note of who sent [item] over it (0.29, `<id>-task`): then the bubble says it no more. */
internal fun noted(items: List<ChatItem>, item: ChatItem) = items.any { it.kind == "note" && it.id == item.id + "-task" }

/** Why a message was not sent, as the window and `moonship chat read` say it (`chat::refusal`): its `why` without a leading
 * "It was not sent:" or "It was not sent.", its first letter made capital; none where it says no more than that. */
internal fun refusal(why: String): String? {
    val told = why.trim()
    val rest = if (told.startsWith("It was not sent")) told.removePrefix("It was not sent").trimStart(':', '.').trim() else told
    return rest.takeIf { it.isNotEmpty() }?.replaceFirstChar { it.uppercase() }
}

/** A turn that ended `failed` because its agent's plan stopped it (0.29, `"by":"plan"`): it waits for its plan. */
internal fun byPlan(turn: ChatItem) = turn.json.optString("end") == "failed" && turn.json.optString("by") == "plan"

/** How a turn came to its end, as its line says it: with how long it worked, [after] that, or [plainly] where that was no second or is not known. */
internal enum class Ended(@param:StringRes val plainly: Int, @param:StringRes val after: Int = plainly) {
    Well(R.string.chat_worked_plain, R.string.chat_worked),
    /** At the end of its agent's plan: nothing failed, it waits for that. */
    Plan(R.string.plan_ran_out, R.string.plan_ran_out_after),
    /** By a message that was sent into it (0.29). */
    Cut(R.string.chat_cut_short, R.string.chat_cut_short_after),
    Stopped(R.string.turn_stopped, R.string.turn_stopped_after),
    Failed(R.string.turn_failed, R.string.turn_failed_after),
    /** With its program, and nobody saw when. */
    Unseen(R.string.turn_cut_off);

    companion object {
        fun of(turn: ChatItem): Ended = when (turn.json.optString("end")) {
            "stopped" -> if (turn.json.optString("by") == "message") Cut else Stopped
            "failed" -> if (byPlan(turn)) Plan else Failed
            "unknown" -> Unseen
            else -> Well
        }
    }
}

/** A note of taking back about its turn (takeback's FOR-NEIGHBOURS): that it could not be recorded, or its new files were
 * not kept. It stands in its turn, folded or not, and never for the turn's failure. */
internal fun takebackNote(item: ChatItem) = item.kind == "note" && (item.id.startsWith("unrecorded-") || item.id.startsWith("unkept-"))

/** Where the conversation was compacted. */
internal fun compacted(item: ChatItem) = item.kind == "note" && item.json.optString("of") == "compact"

/** The note at the end of a conversation whose agent sleeps. */
private const val ASLEEP = "asleep"

/** How the agent of the conversation sleeps, by the note that says so at its end: the sign its row has in the list. */
internal fun sleepOf(item: ChatItem): Status? = when {
    item.kind != "note" || item.id != ASLEEP -> null
    item.json.optString("tone") == "bad" -> Status.Failed
    item.json.optString("of") == ASLEEP -> Status.Asleep
    item.json.optString("of") == "waking" -> Status.Waking
    else -> null
}

/** What a note offers to do, up to three things; a computer of before names one. */
internal fun offers(note: ChatItem): List<JSONObject> =
    (note.json.optJSONArray("actions")?.objects() ?: listOfNotNull(note.json.optJSONObject("action"))).take(3)

/** Whether a note stays in sight where its turn is folded: one that offers something, that says what is to be known before the turn is taken back, or
 * where the conversation was cut or begun again; any of a turn that [failed]; and a warning [after] the last words, which nothing else says. What one only
 * mentions ("Set the model to Opus") is there once the turn is opened, and so is that the conversation was compacted, where the turn did [more] than that. */
private fun inSight(note: ChatItem, failed: Boolean, after: Boolean, more: Boolean) = if (compacted(note)) !more else failed || takebackNote(note) ||
    offers(note).isNotEmpty() || note.json.optString("of") in setOf("cut", "again") || after && note.json.optString("tone") in setOf("warn", "bad")

/** What is shown of [items] while [more] of them may come before the part held without a gap, which begins at [floor]: of a turn whose beginning is not
 * here yet nothing, for its rows would fold as that came, under what is being read. All of it where no other turn is here. Of what is held from before that
 * part only what its rows lie in, and what waits for somebody: a step at work from there is counted, and has its row once a page brought what is around it. */
internal fun begun(items: List<ChatItem>, more: Boolean, floor: Double? = null): List<ChatItem> {
    if (!more) return items
    val at = if (floor == null) 0 else items.indexOfFirst { it.at >= floor }.let { if (it < 0) items.size else it }
    val before = items.subList(0, at)
    val part = items.subList(at, items.size)
    val here = before.mapTo(HashSet()) { it.id }
    val turn = part.indexOfFirst { it.kind == "turn" }.coerceAtLeast(0)
    val shown = part.subList(part.subList(0, turn).indexOfLast { it.turn?.let { turn -> turn !in here } ?: (it.within != null && it.within !in here) } + 1, part.size)
    if (before.isEmpty()) return shown
    val holds = HashSet<String>()
    fun lies(item: ChatItem) = listOfNotNull(item.turn, item.within).forEach(holds::add)
    fun stays(item: ChatItem) = item.id in holds || item.unsettled && item.kind != "step"
    shown.forEach(::lies)
    before.asReversed().forEach { if (stays(it)) lies(it) }
    return before.filter(::stays) + shown
}

/** A step that failed, was stopped or refused, or whose command ended with another code than 0 (feed.rs `went_wrong`). */
internal fun wentWrong(item: ChatItem) = item.kind == "step" && !item.json.has("mended") && (item.state in setOf("failed", "stopped", "refused") ||
    (item.json.opt("exit") as? Number)?.toDouble()?.let { it != 0.0 } == true)

/** The rows of [all] in their order. A finished turn folds to how it ended and
 * its last words, unless [opened], and keeps what was said into it with its
 * answer; a running one folds the steps in a row that ended, beyond the last
 * three of them, and never one still at work. Open
 * cards, waiting messages and the list of a turn that runs are not rows: they
 * stand over the composer. [shows] is how much of the work shows. [floor]: where the part held
 * without a gap begins, while something lies before it. [left]: the turns that
 * stand folded until all of them is here, each with its steps, and [rests] what
 * is said of those that were opened. [now]: the step or thought its agent is at,
 * empty where it is at none of them; none where its program does not tell.
 * [asks]: the turn that runs asks the person something. */
internal fun chatRows(all: List<ChatItem>, opened: Map<String, Boolean>, working: Boolean, shows: Shows = Shows.EVERYTHING, floor: Double? = null,
    left: Map<String, Int> = emptyMap(), rests: Map<String, ChatTurns.Rest> = emptyMap(), now: String? = null, asks: Boolean = false): List<ChatRow> =
    ArrayList<ChatRow>().also { RowMaker(it, floor != null, opened, shows, floor, left, rests).lay(all, working, now, asks) }.withNewest()

/** The last buttons under an answer are those of the newest one. */
internal fun MutableList<ChatRow>.withNewest(): MutableList<ChatRow> {
    val newest = indexOfLast { it is ChatRow.Foot }
    if (newest >= 0) this[newest] = (this[newest] as ChatRow.Foot).copy(newest = true)
    return this
}

/** Lays a conversation out in [rows], one stretch of it after the other. [gap]: the part held without one has no row yet. */
internal class RowMaker(private val rows: ArrayList<ChatRow>, gap: Boolean, private val opened: Map<String, Boolean>, private val shows: Shows, private val floor: Double?,
    private val left: Map<String, Int>, private val rests: Map<String, ChatTurns.Rest>) {
    var gap = gap
        private set

    private fun held(item: ChatItem) = floor == null || item.at >= floor
    /** Said once, before the first row of the part held without a gap, where rows of what lies long before are over it. */
    private fun between() {
        if (gap && rows.isNotEmpty()) rows.add(ChatRow.Between)
        gap = false
    }

    /** Of a kind that no chat shows. What somebody opened stays. */
    private fun hides(item: ChatItem) = shows.hides.isNotEmpty() && !shows.said && hideable(item)?.let { it in shows.hides } == true && opened[item.id] != true

    /** What a turn did, [own], or a part of it that begins with [of]: all but what is hidden, and of that how much it is, before the [last] words it said. No run of steps
     * goes over the place where the part held without a gap begins. */
    private fun work(lays: Lays, own: List<ChatItem>, running: Boolean, of: String, last: ChatItem? = null) {
        val away = own.filter(::hides)
        val open = opened[hiddenKey(of)] == true
        val seen = if (away.isEmpty() || open) own else own.filterNot(::hides)
        val line = rows.size
        val from = seen.indexOfFirst(::held).let { if (it < 0) seen.size else it }
        lays.all(rows, seen.subList(0, from), running)
        if (from < seen.size) between()
        lays.all(rows, seen.subList(from, seen.size), running)
        val steps = away.filter { it.kind == "step" }.ifEmpty { return }
        val at = if (last == null) -1 else (line until rows.size).firstOrNull { (rows[it] as? ChatRow.Words)?.item === last } ?: -1
        rows.add(if (at < 0) rows.size else at, ChatRow.Hidden(of, steps, open))
    }

    /** Lays [all] of a stretch out under what is laid out already: whole turns, which name nothing beyond it, nor are named there. [ends]: the conversation does with it. */
    fun lay(all: List<ChatItem>, working: Boolean, now: String?, asks: Boolean, ends: Boolean = true) {
        val messages = shows.said
        // The step an open approval is for stays out of the feed until it is answered.
        val asked = all.mapNotNullTo(HashSet()) { item -> if (item.kind == "ask" && item.state == "open") item.json.optString("step").ifEmpty { null } else null }
        // A thought while it goes on is the line that says what the agent does now. Where that says something else it is none, but for who reads it.
        // Of what a part of Moonship sent its own line says so, and no note over it.
        val given = all.mapNotNullTo(HashSet()) { item -> if (partOf(item) == null) null else item.id + "-task" }
        // Several edits of one file in a row are one row, by the last of them: opened, each of them has its own.
        val edits = Joined.edits(all)
        val items = if (asked.isEmpty() && now == null && given.isEmpty() && edits.isEmpty()) all else all.filterNot {
            it.kind == "step" && (it.id in asked || edits[it.id].let { last -> last != null && opened[last] != true }) || it.kind == "thought" && it.open && now != null && it.id != now && !(opened[it.id] == true && it.text.isNotBlank()) ||
                it.kind == "note" && it.id in given
        }
        val turns = items.filter { it.kind == "turn" }.associateBy { it.id }
        val inside = inside(items)
        val joined = Joined(items)
        val members = items.filter { it.id in inside || (it.turn != null && it.kind != "user") }.groupBy { inside[it.id] ?: it.turn!! }
        val lays = Lays(items.filter { it.within != null }.groupBy { it.within!! }, opened, shows, all.mapNotNullTo(HashSet()) { it.within.takeIf { _ -> it.kind == "ask" && it.state == "open" } })
        val lastTurn = turns.values.lastOrNull()?.id
        for (item in items) {
            if (item.within != null) continue
            if (held(item)) between()
            when (item.kind) {
                "user" -> if (item.id !in inside) lays.row(item, 0)?.let(rows::add)
                "turn" -> {
                    val finished = item.json.has("end") || (item.json.has("ms") && !(working && item.id == lastTurn))
                    if (finished) {
                        val turned = joined.all(item)
                        // It is laid out with the one that it goes on with.
                        if (turned.isNotEmpty()) over(item, turned, joined, items, inside, members, lays, ends && turned.last().id == lastTurn)
                    } else {
                        val waits = asks && item.id == lastTurn
                        val own = members[item.id].orEmpty().filter { it.within == null }
                        // The line over those that it goes on with counts already.
                        if (!messages && (waits || !joined.goesOnWith(item) && item.json.optLong("began") > 0 && own.any { !it.open && !answers(it) })) rows.add(ChatRow.Working(item, waits))
                        // Its list stands over the field.
                        work(lays, own.filter { it.kind != "plan" }, running = true, item.id)
                    }
                }
                "plan" -> Unit
                else -> if (item.id !in joined.whys && (item.turn == null || turns[item.turn] == null)) lays.row(item, 0)?.let(rows::add)
            }
        }
    }

    /** Lays out a turn that is over with all that are one with it, [turned]: one line over what they did, folded or open, what stays of them in sight, and their foot. */
    private fun over(item: ChatItem, turned: List<ChatItem>, joined: Joined, items: List<ChatItem>, inside: Map<String, String>, members: Map<String, List<ChatItem>>, lays: Lays,
        newest: Boolean) {
        val messages = shows.said
        val wrong = shows.wrong
        val ids = turned.map { it.id }
        val own = (if (turned.size == 1) members[item.id].orEmpty()
            else items.filter { one -> (inside[one.id] ?: one.turn?.takeIf { one.kind != "user" } ?: joined.whys[one.id]) in ids }).filter { it.within == null }
        val final = turned.last()
        val out = turned.mapNotNull { left[it.id] }.takeIf { it.isNotEmpty() }?.sum()
        val rest = turned.mapNotNull { rests[it.id] }.let { all -> all.firstOrNull { it == ChatTurns.Rest.Failed } ?: all.firstOrNull() }
        // One that was stopped, the last, stands open until another begins, but for who folded it: what it was at is what one looks for.
        val stopped = newest && shows.everything && Ended.of(final) == Ended.Stopped && ids.none { it in opened }
        val open = out == null && (stopped || ids.any { opened[it] == true })
        val goes = joined.goes(item)
        // One that did nothing but answer, or compact the conversation, has no line of its own; where only messages show, neither has one that went well. While its beginning is on its way
        // nobody knows, nor how many steps it holds, unless that was told.
        val whole = held(item)
        val more = out != null || !own.all(::answers)
        val plain = !goes && final.json.optString("end") == "done" && (messages || whole && !more)
        val sum = joined.whole(item, turned.size)
        val told = turned.all { it.json.has("steps") }
        val steps = when {
            sum?.has("steps") == true -> sum.optInt("steps")
            told -> turned.sumOf { it.json.optInt("steps") }
            else -> out ?: if (whole) own.count { it.kind == "step" } else 0
        }
        val failed = when {
            sum?.has("steps") == true -> sum.optInt("failed")
            told -> turned.sumOf { it.json.optInt("failed") }
            else -> if (whole && out == null) failedAtLast(own) else 0
        }
        val line = rows.size
        if (!plain || open || rest != null) rows.add(ChatRow.Fold(item, open, if (open || messages) emptyList() else ids.flatMap { members[it].orEmpty() }.filter { it.kind == "step" }.flatMap(ChatPicture::of),
            steps, failed = failed, last = final, ms = sum?.optLong("ms", -1)?.takeIf { it >= 0 } ?: Joined.took(turned), goes = goes, all = ids))
        // Of one that stands open what is missing has a place of its own.
        if (rest == ChatTurns.Rest.Failed || rest != null && !open) rows.add(ChatRow.Rest(item, out ?: 0, rest == ChatTurns.Rest.Failed))
        // The words that stay, as the program tells them; where it does not, the last, and what it answered to what was said into the turn.
        val answers = answers(own)
        val end = own.lastOrNull { it.kind == "text" && it.text.isNotBlank() }
        fun says(text: ChatItem) = if (joined.tells(text.turn)) text.id in joined.keeps else text === end || !shows.last && text in answers
        val last = own.lastOrNull { it.kind == "text" && it.text.isNotBlank() && says(it) } ?: end.takeUnless { goes }
        // Under the last words, or under the turn's line where it said none: the files of each, and what ran, once.
        val foots = ArrayList<ChatRow.Foot>()
        fun file(turn: ChatItem) = if (turn.changed.files != 1) null else turn.onlyFile ?: onlyFile(own.filter { it.turn == turn.id })
        val files = RowKind.Files !in shows.hides
        for (turn in turned.dropLast(1)) if (files && turn.changed.files > 0 || turn.made != null) foots += ChatRow.Foot(turn, null, file = file(turn), ran = null, files = files)
        val ran = (if (turned.size == 1) final else Joined.ran(turned))?.takeUnless(shows::hidesRan)
        val tells = files && final.changed.files > 0 || final.made != null || ran != null && ChatRan.told(ran)
        val foot = ChatRow.Foot(final, last, file = file(final), ran = ran, files = files)

        // What stands folded of it, in its order: with parts by what was sent into it, each opens by itself.
        var after = last == null
        var leftOut = out != null
        val hidden = ArrayList<ChatItem>()
        val lost = final.json.optString("end") in setOf("failed", "unknown")
        fun folds(part: List<ChatItem>) {
            hidden += part
            for (member in part) {
                if (member.kind == "user" && member.state == "waiting") continue
                val stays = member === last || when (member.kind) {
                    "user" -> true
                    "text" -> says(member) || shows.last && opened[member.id] == true
                    "ask" -> decided(member)
                    "note" -> member.id !in joined.whys && inSight(member, lost, after, more)
                    "step" -> wrong && wentWrong(member)
                    else -> false
                }
                // What it said before the work left out here and what it said after are not one text.
                if (stays && member.kind == "text") rows.add(ChatRow.Words(member, apart = leftOut && rows.lastOrNull() is ChatRow.Words))
                else if (stays) lays.add(rows, member, 0)
                leftOut = !stays || out != null
                if (member === last) after = true
            }
        }
        if (!open && own.any(::held)) between()
        val foldedFrom = rows.size
        val cuts = own.indices.filter { joined.went[own[it].id] != null }
        fun part(part: List<ChatItem>, shown: Boolean, of: String) { if (part.isNotEmpty()) if (shown) work(lays, part, false, of, last) else folds(part) }
        part(own.subList(0, cuts.firstOrNull() ?: own.size), open, item.id)
        for ((n, at) in cuts.withIndex()) {
            val message = own[at]
            val follows = own.subList(at + 1, cuts.getOrNull(n + 1) ?: own.size)
            val shown = out == null && (opened[wentKey(message.id)] ?: open)
            lays.add(rows, message, 0)
            if (!messages && (out != null || follows.any { !answers(it) })) rows.add(ChatRow.Followed(message, joined.went.getValue(message.id), shown, ids))
            leftOut = false
            part(follows, shown, message.id)
        }
        // What it left running in the background is in sight until it ends; where only messages show, once opened from the strip.
        val left = hidden.filter { it.kind == "step" && it.state == "doing" && (!messages || opened[stripKey(it.id)] == true) }
        val under = ArrayList<ChatRow>().also { lays.each(it, left) }
        under += foots
        // Alone under a step the buttons would be that step's.
        val at = if (last == null) -1 else (line until rows.size).firstOrNull { (rows[it] as? ChatRow.Words)?.item === last } ?: -1
        when {
            at >= 0 -> if (tells || left.isEmpty()) under += foot
            tells -> under += foot.copy(words = null)
        }
        rows.addAll(if (at >= 0) at + 1 else if (open) rows.size else foldedFrom, under)
        // Where all it has is in sight already, there is nothing to open.
        if (!plain && !open && out == null && rows.getOrNull(line) is ChatRow.Fold) {
            val seen = rows.drop(line).mapTo(HashSet()) { it.key }
            val (away, there) = own.partition(::hides)
            val all = ArrayList<ChatRow>().also { lays.all(it, there, running = false) }
            if (away.none { it.kind == "step" } && all.none { it.key !in seen && !(it is ChatRow.Words && it.item.text.isBlank()) }) rows[line] = (rows[line] as ChatRow.Fold).copy(opens = false)
        }
        // One its plan stopped waits for its plan: its line says so, and nothing failed. What a note says of its failure is said once, and of one that was cut off long ago its line says all
        // there is to it.
        val ended = Ended.of(final)
        if ((ended == Ended.Failed || ended == Ended.Unseen && newest) && own.none { it.kind == "note" && it.id !in joined.whys && !takebackNote(it) && !compacted(it) }) rows.add(ChatRow.Lost(final))
    }
}

/** What the agent answered to what was said into its turn: the first words after it, once for several messages in a row. A message that
 * still waits over the composer has not been said, and the words after it are no answer to it. */
private fun answers(own: List<ChatItem>): Set<ChatItem> {
    var said = false
    return own.filterTo(HashSet()) { item ->
        val answer = said && item.kind == "text" && item.text.isNotBlank()
        if (answer) said = false else if (item.kind == "user" && item.state != "waiting") said = true
        answer
    }
}

/** Questions the person answered: what they decided stays in sight, and is no work of the turn. */
internal fun decided(item: ChatItem) = item.kind == "ask" && item.state == "answered" && item.json.optString("of") == "choose" &&
    item.json.optJSONObject("answer")?.has("answers") == true

/** A question that was answered, as it was asked, and its answer: none where it was passed over, or while only its Terminal knows it. */
internal data class Decision(val question: String, val answers: List<Answer>) {
    /** A choice by its name, whose marks are read, or [words] as they stand; or what was given [beside] that. */
    data class Answer(val words: String, val marked: Boolean, val beside: Boolean = false)

    /** What was asked, as it is read: a list or code in it line by line. Where a link in it led is of no use any more. */
    val asked: List<MdSpan> get() {
        val blocks = ChatMarkdown.read(question)
        val spans = (blocks.singleOrNull() as? MdBlock.Paragraph)?.spans ?: listOf(MdSpan(ChatPiece.of(blocks).joinToString("\n") { it.words }))
        return spans.map { it.copy(link = null) }
    }
    /** What was answered, as it is read. */
    val answer: List<MdSpan> get() = answers.flatMapIndexed { at, one ->
        listOfNotNull(MdSpan(if (one.beside) " · " else ", ").takeIf { at > 0 }) + if (one.marked) ChatMarkdown.words(one.words).map { it.copy(link = null) } else listOf(MdSpan(one.words))
    }
}

internal fun decisions(item: ChatItem): List<Decision> {
    val answer = item.json.optJSONObject("answer")
    val given = answer?.optJSONObject("answers")
    return item.objects("questions").map { question ->
        val id = question.optString("id")
        val chosen = given?.optJSONArray(id)?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty()
        val choices = question.optJSONArray("choices")?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()
        // What went beside the choice (0.51): the words that were said to it, and its files by their names.
        val beside = listOfNotNull((answer?.optJSONObject("notes")?.opt(id) as? String)?.trim()?.ifEmpty { null }?.let { "“$it”" }) +
            answer?.optJSONObject("files")?.optJSONArray(id)?.let { a -> (0 until a.length()).mapNotNull { at -> a.optJSONObject(at)?.optString("name")?.ifEmpty { null } } }.orEmpty()
        Decision(visible(question.optString("title"), breaks = false), chosen.map { one ->
            val name = choices.firstOrNull { it.optString("id") == one }?.optString("name")
            Decision.Answer(visible(name ?: one, breaks = false), marked = name != null)
        } + beside.map { Decision.Answer(visible(it, breaks = false), marked = false, beside = true) })
    }
}

/** Which of several questions a card shows: of its own, or of those asked one card at a time. */
internal fun place(item: ChatItem, at: Int): Pair<Int, Int>? {
    val own = item.objects("questions").size
    if (own != 1) return (at + 1 to own).takeIf { own > 1 }
    return (item.json.optInt("number") to item.json.optInt("count")).takeIf { it.first > 0 && it.second > 1 }
}

/** A finished thought of under five seconds: no work of its own. */
private fun quick(item: ChatItem) = item.kind == "thought" && !item.open && item.json.optLong("ms", 0) < 5_000

/** Whether it leaves its turn one that did nothing but answer, or compact the conversation. */
private fun answers(item: ChatItem) = item.kind == "text" || item.kind == "user" || quick(item) || decided(item) || compacted(item)

/** The messages said while a turn went on, by it: each lies where it was said, and what the agent did then comes after it. */
private fun inside(items: List<ChatItem>): Map<String, String> {
    val ends = HashMap<String, Int>()
    for ((at, item) in items.withIndex()) if (item.kind != "user" && item.within == null) item.turn?.let { ends[it] = at }
    val inside = HashMap<String, String>()
    var turn: String? = null
    for ((at, item) in items.withIndex()) {
        if (item.kind == "turn") turn = item.id
        else if (item.kind == "user") turn?.let { if ((ends[it] ?: -1) > at) inside[item.id] = it }
    }
    return inside
}

/** Lays what is in a turn out in rows, as much of it as a chat [shows] and what is [opened]. [agents]: what lies in each sub-agent, by its step. [asking]: those that wait for
 * the person. */
internal class Lays(private val agents: Map<String, List<ChatItem>>, private val opened: Map<String, Boolean>, private val shows: Shows, private val asking: Set<String>) {
    fun row(item: ChatItem, depth: Int): ChatRow? = when (item.kind) {
        "user" -> if (item.state == "waiting") null else ChatRow.Said(item)
        "text" -> ChatRow.Words(item, depth = depth)
        "thought" -> ChatRow.Thought(item, depth)
        "step" -> ChatRow.Step(item, depth, agents[item.id]?.let { inside -> ChatRow.Step.Holds(inside.any { it.kind == "step" }, inside.any { it.kind == "text" }) })
        "ask" -> if (item.state == "open") null else ChatRow.Answered(item)
        "note" -> ChatRow.Note(item)
        "plan" -> if (item.objects("steps").isEmpty()) null else ChatRow.Listed(item)
        "turn" -> null
        else -> if (item.title.isNotBlank()) ChatRow.Other(item) else null
    }

    fun add(rows: ArrayList<ChatRow>, item: ChatItem, depth: Int) {
        row(item, depth)?.let(rows::add)
        if (item.kind != "step") return
        val inside = agents[item.id].orEmpty()
        // A sub-agent's own steps, under it while it is open; the last of them while it works, so that one sees that it does.
        if (opened[item.id] == true) for (inner in inside) add(rows, inner, depth + 1)
        else if (item.state == "doing") inside.lastOrNull { it.kind == "step" }?.let { add(rows, it, depth + 1) }
    }

    /** Each of [items] in rows of its own, and three sub-agents or more that were begun in a row in one, which opens to them: a wide search does not push away what was said.
     * One that waits for the person stays in sight. */
    fun each(rows: ArrayList<ChatRow>, items: List<ChatItem>) {
        var i = 0
        while (i < items.size) {
            val end = crew(items, i)
            if (end == i) add(rows, items[i++], 0) else {
                crew(rows, items.subList(i, end))
                i = end
            }
        }
    }

    /** Where those end that were begun in a row from [at] on; there itself where they are no three. */
    private fun crew(items: List<ChatItem>, at: Int): Int {
        var end = at
        while (end < items.size && items[end].helper) end++
        return if (end - at < CrewSum.LEAST) at else end
    }

    private fun crew(rows: ArrayList<ChatRow>, steps: List<ChatItem>) {
        val id = steps.first().id
        val open = opened[crewKey(id)] == true
        rows.add(ChatRow.Crew(id, steps.toList(), open))
        for (step in steps) if (open || step.id in asking) add(rows, step, 1)
    }

    /** What is in a turn that is open, or that goes on. */
    fun all(rows: ArrayList<ChatRow>, own: List<ChatItem>, running: Boolean) = when {
        // Only what was said, and a step opened from the strip. Of a turn at work the last words are not known yet: a plan of it, and what somebody was led to.
        shows.said -> for (item in own) when (item.kind) {
            "step", "thought", "plan" -> if (opened[stripKey(item.id)] == true) add(rows, item, 0)
            "text" -> if (!running || !shows.last || item.json.opt("plan") == true || opened[item.id] == true) add(rows, item, 0)
            else -> add(rows, item, 0)
        }
        shows.wrong -> hiding(rows, own)
        else -> if (running) running(rows, own) else each(rows, own)
    }

    /** What went well folds into one line for each run of it, which says what it did and opens with a press. */
    private fun hiding(rows: ArrayList<ChatRow>, own: List<ChatItem>) {
        // Thoughts that ended are of what went well: they go. One that somebody opened stays as it ends.
        val items = own.filterNot { it.kind == "thought" && !it.open && opened[it.id] != true }
        fun worked(item: ChatItem) = item.kind == "step" && wentWell(item)
        var i = 0
        while (i < items.size) {
            var end = i
            // Sub-agents that were begun together stay so until all of them have ended well.
            while (end < items.size && worked(items[end])) {
                val crew = crew(items, end)
                if (crew == end) end++ else if (items.subList(end, crew).all(::worked)) end = crew else break
            }
            if (end == i) {
                end = maxOf(crew(items, i), i + 1)
                each(rows, items.subList(i, end))
            } else {
                val run = items.subList(i, end).toList()
                val open = opened["run" + run.first().id] == true
                // One line that says the same is enough.
                val folds = run.size > 1 && crew(run, 0) != run.size
                if (folds) rows.add(ChatRow.Run(run.first().id, run, open))
                if (open || !folds) each(rows, run)
            }
            i = end
        }
    }

    /** Of the steps in a row those that ended fold into one line, beyond the last three of them; one still at work never does. */
    private fun running(rows: ArrayList<ChatRow>, own: List<ChatItem>) {
        fun work(item: ChatItem) = item.kind == "step" || item.kind == "thought"
        var i = 0
        while (i < own.size) {
            var end = i
            while (end < own.size && work(own[end])) end++
            if (end == i) {
                add(rows, own[i++], 0)
                continue
            }
            // While a turn runs, a finished thought of under five seconds is no line of its own, but for who opened it.
            val run = own.subList(i, end).filterNot { quick(it) && opened[it.id] != true }
            i = end
            // Those that were begun together are one of them.
            val ended = ArrayList<List<ChatItem>>()
            var at = 0
            while (at < run.size) {
                val next = maxOf(crew(run, at), at + 1)
                run.subList(at, next).takeIf { of -> of.none { it.open || it.state == "doing" } }?.let(ended::add)
                at = next
            }
            val away = if (ended.size > 4) ended.dropLast(3).flatten() else emptyList()
            val open = away.isNotEmpty() && opened["run" + run.first().id] == true
            if (away.isNotEmpty()) rows.add(ChatRow.Run(run.first().id, away, open))
            val gone = if (open) emptySet() else away.mapTo(HashSet()) { it.id }
            each(rows, if (gone.isEmpty()) run else run.filterNot { it.id in gone })
        }
    }
}
