package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import com.bgnresearch.moonship.bridge.ChatDraft
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.kit.afterSent
import java.io.File
import java.util.Base64
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** What a chat's field says over its words, with who it speaks of. */
internal sealed class FieldNote(@param:StringRes val words: Int, val who: String? = null) {
    /** A question went and left there what was written for it. */
    data object Question : FieldNote(R.string.chat_question_moved)
    /** Somebody was first with an answer: what was written to go with one is there. */
    data class Answered(val by: String) : FieldNote(R.string.plan_answered_first, by)
    /** The Terminal goes on with another conversation: the words were written for the one before. */
    data object Before : FieldNote(R.string.foot_from_before)
    /** What was just said waits for the answer to the card over the field. */
    data object Queued : FieldNote(R.string.foot_waits_turn)
    /** A key that was pasted here went to the card that asks for one. */
    data object KeyTaken : FieldNote(R.string.secret_taken)
    /** What was typed on a card of keys went with it, as nobody asks for it any more. */
    data object KeysGone : FieldNote(R.string.secret_went)
}

/** What a person writes in a chat until the chat has it: the field's words with the files and quotes that go with them, a waiting
 * message taken into the field to be changed, and what was said and is on its way.
 *
 * It is kept on this phone as it is written, and outlives the screen, a fold, a turn of the phone, a lost connection and the app
 * itself. Nothing leaves the field but to where it is kept until the chat has answered, and what the chat refuses is there to be said
 * again. A late answer changes what it was asked for ([shared]), never a message that is being changed in the field meanwhile. */
@Stable
internal class ChatWriting(private val line: ChatLine, private val keep: ChatKeep, /** What this phone is called where others read who wrote. */ val by: String, private val follows: Boolean,
    private val scope: CoroutineScope,
    /** The card over the field that takes words, if any stands there. */
    private val taking: () -> Taking?,
    /** The person changed the field's words: by hand, or by voice. */
    private val onTyped: (Boolean) -> Unit,
    /** Whether words are a command, one of Moonship's or of the agent's own: those are no reason for a no. */
    private val command: (String) -> Boolean,
    /** An answer came to words that went with something else than a message; with why, where it was refused. */
    private val answered: (ChatAway, String?) -> Unit,
    /** What is said of a message that did not go for no reason the chat gave. */
    private val unsent: () -> String,
    private val clock: () -> Long,
    /** How long nothing is typed before the computer is told what was. */
    private val pause: Long = 800,
    /** Somebody writes here while their last key is not longer ago than this: then nothing another client wrote is put into the field. */
    private val lull: Long = 4_000) : TakesFiles {
    /** The field itself: it is made here and not on the screen, so its words and its caret are there again after a fold. */
    val field = TextFieldState(keep.draft)
    val draft: String get() = this.field.text.toString()
    /** The files, skills and conversations among them, each drawn as one thing. */
    val pieces = FieldPieces(this.field)
    /** The field's words as they were last told of: it says a change before it holds it. */
    private var known = keep.draft
    /** The card the field's words were begun under ([ChatAsk.takes]): they are its "don't, do this instead", or the answer to its question,
     * and answer no other. */
    var card by mutableStateOf<String?>(null)
        private set
    /** The "/" or "@" whose list was closed: it stays so while that stands there. */
    var shut by mutableStateOf<Shut?>(null)
    /** The field has all of the chat's height, for a long text, until that is said. */
    var full by mutableStateOf(false)
    /** Files chosen for the next message. */
    val files = mutableStateListOf<ChatFile>()
    /** Files that are being read for a message, and those that could not be: it goes once they are here. */
    val reading = mutableStateListOf<ChatReadingFile>()
    /** Send was pressed while files of it were being read: what stands in the field goes by itself once the last of them is here. */
    var held by mutableStateOf<HeldBack?>(null)
        private set
    /** What a window put into the field beside its words: it goes with the message, as there. */
    var quotes by mutableStateOf<List<JSONObject>>(emptyList())
        private set
    var kept by mutableStateOf<List<JSONObject>>(emptyList())
        private set
    /** What is said next begins a new conversation with the agent (0.52). Nobody was asked for one before that, so it can be thought better of until then. */
    var anew by mutableStateOf(false)
        private set
    /** Asks for one with its first message, as whoever keeps this conversation needs to know of it. */
    var begins: suspend (suspend () -> JSONObject) -> JSONObject = { it() }
    /** The waiting message that is being changed in the field. */
    var editing by mutableStateOf(keep.editing)
        private set
    /** Messages said and not yet taken by the chat. */
    val outbox = mutableStateListOf<Outgoing>()
    /** Bumps with each message that is said here: whoever says one sees it go, at the end of the conversation. */
    var sayings by mutableIntStateOf(0)
        private set
    /** The key of the last of these, by which the conversation has it: none of a line for the shell. */
    var saying: String? = null
        private set
    /** The last of them had waited for its files, and went by itself. */
    var waited by mutableStateOf(false)
        private set
    /** What the field says over its words: where they came from, or that a message said from it waits. */
    var note by mutableStateOf<FieldNote?>(null)
    /** Why something asked of the chat from here was refused, in its words. */
    var problem by mutableStateOf<String?>(null)
    /** Told once no waiting message is changed in the field any more, and what stood there before is there again. */
    var onFree: () -> Unit = {}
    /** Told as a new message is said here. */
    var onSaid: () -> Unit = {}
    /** The "!" of a line for the shell was typed into the empty field, and nothing but that line since. What was pasted, kept, quoted or brought back stays words, whatever it
     * begins with. */
    private var marked by mutableStateOf(false)
    /** What stands in the field is run in the chat's folder, as the agent's own program runs such a line, and is not said. */
    val runs get() = marked && alone && line.state?.can?.contains("shell") == true
    /** Bumps once what was said from the field has arrived and nothing was typed there since: what comes of it may have the room of the keyboard. Not with what waits in the
     * queue, which the next may follow. */
    var went by mutableIntStateOf(0)
        private set
    /** What was said last from the field, by its key, and when. */
    private var sent: Pair<String, Long>? = null
    /** Bumps where the field is to have the keyboard; each is answered once, by whatever screen shows the field then. */
    var calls by mutableIntStateOf(0)
        private set
    private var heeded = 0
    private val away = ArrayList<ChatAway>()
    private val once = mutableStateSetOf<String>()
    /** Those said since the app began, by their keys: of one from before nobody knows whether it had gone. */
    private val fresh = HashSet<String>()
    private val delivering = HashMap<String, Job>()
    /** How much of the files of one on its way is over, by its key: of those that go in more than one part. */
    private val over = mutableStateMapOf<String, Float>()
    private val order = Mutex()

    val empty get() = this.field.text.isBlank() && files.isEmpty() && quotes.isEmpty() && kept.isEmpty()
    /** The field holds words and nothing beside them, and they are no waiting message: they may name a command. */
    val alone get() = files.isEmpty() && reading.isEmpty() && quotes.isEmpty() && kept.isEmpty() && editing == null
    /** Nothing stands in the field, and nothing is on its way there. */
    val clear get() = alone && this.field.text.isBlank()
    /** Something is written here that nobody has yet. */
    val unsaid get() = !empty || editing != null || outbox.isNotEmpty()
    /** Something said here is on its way, or goes as soon as the chat is there. */
    val goes get() = outbox.any { it.why == null } || away.isNotEmpty()
    /** The files for what stands in the field that are not here yet. */
    val coming get() = reading.filter { it.of == editing?.key }
    /** There is one, and one that is being read now, for all may be such as could not be. */
    val waits get() = reading.any { it.of == editing?.key }
    val fetches get() = reading.any { it.of == editing?.key && !it.failed }
    /** Nothing can be told to go meanwhile: it was already, or is the answer to a card, which goes whole. */
    val stays get() = waits && (held != null || answers)
    private val answers get() = card != null && taking()?.key == card

    init {
        keep.beside.let { files.addAll(it.files); quotes = it.quotes; kept = it.kept; card = it.card; anew = it.anew }
        outbox.addAll(keep.outbox)
        outbox.mapNotNullTo(once) { it.once }
        away.addAll(keep.away)
    }

    /** The cards whose no was on its way as the app ended. */
    val cardsAway: List<String> get() = away.mapNotNull { it.card }

    /** What was on its way as the app ended goes on: each with its key, so nothing is done twice. What was refused waits for the person. */
    fun resume() {
        for (outgoing in outbox.toList()) if (outgoing.why == null) deliver(outgoing)
        for (one in away.toList()) say(one)
        editing?.takeIf { it.out }?.let(::takeOut)
    }

    /** The chat keeps a waiting message for whoever changes it, and nothing of the queue goes meanwhile. */
    private val keeps get() = line.state?.can?.contains("change") == true

    // The field's words.

    /** What a person types: begun under a card, it is written for that one ([wordsFor]). */
    fun type(text: String) {
        val of = of(text)
        show(text)
        typed(text, of)
    }

    /** The person's own hand changes the field to [now]. */
    fun typed(now: String) {
        if (now != known) typed(now, of(now))
    }

    /** The card the words are for once they are [now], by the one that takes those begun there: with a file beside them the one that is for, however often they are written anew. */
    private fun of(now: String, takes: String? = taking()?.key) = if (files.isEmpty() && !waits && !anew) wordsFor(card, known, now, takes) else card

    /** The card that stood as somebody began to talk into the empty field. */
    private var spoken: String? = null

    /** Somebody begins to talk into the field. What they say is for the card that stands now, and never for one that comes before the words do: those are there only a while after
     * they were said. */
    fun speaks(): (String) -> Unit {
        val under = if (known.isBlank() && files.isEmpty() && !waits && !anew) taking()?.key else card
        spoken = under
        return { now -> if (now != known) typed(now, of(now, under), voice = true) }
    }

    /** Whether what is being said is for the card that is kept by [key], also before its first words are there. */
    fun speaksFor(key: String?) = key != null && key == (if (known.isBlank()) spoken else card)

    /** Words are pasted that were copied out of a chat: what they had there comes into this field, and these are what is left to paste. Not into an answer, a line to run or a waiting message; and
     * what stands here already stays the one it is. */
    private fun brings(over: FieldOver): String? {
        if (runs || editing != null || wordsFor(card, known, over.words, taking()?.takeUnless { it.away }?.key) != null) return null
        val quoted = over.quotes.filter { one -> quotes.none { it.optString("text") == one.optString("text") && it.optString("from") == one.optString("from") } }
        val there = over.files.filter { one -> kept.none { it.optString("path") == one.optString("path") } }
        val own = over.attached.filter { one -> files.none { it.name == one.name && it.size == one.size } }
        if (quoted.isEmpty() && there.isEmpty() && own.isEmpty()) return null
        val here = over.computer == computer
        held = null
        quotes = quotes + quoted
        if (here) kept = kept + there
        keep.beside = written()
        for (file in own) take(file.name, {}) { ChatFile(file.name, file.type, file.size, withContext(Dispatchers.IO) { file.file.copyTo(File(folder.apply { mkdirs() }, UUID.randomUUID().toString() + "-" + file.name.replace('/', '_'))) }, file.image, pasted = file.pasted) }
        if (!here && there.isNotEmpty()) behind = there.map { it.optString("name").ifEmpty { it.optString("path").substringAfterLast('/') } } to over.place
        tell()
        return over.own
    }

    /** The computer of this chat, by its id. */
    var computer = ""
    /** Files that did not come with what was pasted, by their names: they are on the computer of the chat they were copied in, which is called so. */
    var behind by mutableStateOf<Pair<List<String>, String>?>(null)
        private set
    fun leavesBehind() { behind = null }
    /** What was copied out of a chat, where these are its words. */
    var copied: (CharSequence) -> FieldOver? = { null }
    var pastes: (TextFieldBuffer) -> FieldOver? = { null }

    /** The person puts [words] in where the caret is: what was copied. */
    override fun insert(words: String) {
        copied(words)?.let(::brings)?.let { own -> return edit {
            val at = selection.min
            replace(at, selection.max, own)
            selection = TextRange(at + own.length)
        } }
        if (takesKey(words)) return
        val key = asKey(words)
        if (key == null && keeps(words)) return
        edit {
            val at = selection.min
            replace(at, selection.max, key ?: words)
            selection = TextRange(at + (key ?: words).length)
        }
    }

    /** Whether what came into the field by this [change] is long and was pasted: then it goes beside the words, as a file, and of the change only what it took the place of is gone. */
    fun pasted(change: TextFieldBuffer): Boolean {
        val over = pastes(change)
        val own = over?.let(::brings)
        if (own != null) {
            val was = change.originalSelection
            change.revertAllChanges()
            change.replace(was.min, was.max, own)
            change.selection = TextRange(was.min + own.length)
            typed(change.asCharSequence().toString())
            return true
        }
        if (change.length < KeyForms.LEAST) return false
        val new = ChatPasted.new(change.originalText, change.asCharSequence())
        // No draft ever has it: the change is as if it had not been.
        if (new.text.length >= KeyForms.LEAST && takesKey(new.text)) return true.also { change.revertAllChanges() }
        // Its place stands there instead, and the key goes beside the message.
        asKey(new.text)?.let { place ->
            change.revertAllChanges()
            change.replace(new.at, new.at + new.over, place)
            change.selection = TextRange(new.at + place.length)
            typed(change.asCharSequence().toString())
            return true
        }
        if (!keeps(new.text)) return false
        change.revertAllChanges()
        change.replace(new.at, new.at + new.over, "")
        change.selection = TextRange(new.at)
        typed(change.asCharSequence().toString())
        return true
    }

    /** The place of the key that was [pasted] into a message, where this chat takes one beside its words; it is kept here for that. */
    private fun asKey(pasted: String): String? {
        if (pasted.length < KeyForms.LEAST || "secrets" !in line.state?.can.orEmpty()) return null
        if (wordsFor(card, known, pasted, taking()?.takeUnless { it.away }?.key) != null) return null
        return keys.place(pasted, KeyPlace.names(known))
    }

    /** Keeps a long text that was pasted as a file for the message; not where the field's words are for a card, or a waiting message: those take words alone. */
    private fun keeps(text: String): Boolean {
        if (!ChatPasted.long(text) || editing != null || wordsFor(card, known, text, taking()?.takeUnless { it.away }?.key) != null) return false
        // Where it cannot be kept it is words after all.
        take(null, { under(text) }) { ChatPasted.kept(folder, ChatPasted.NAME, text, ChatPasted.lines(text)) }
        return true
    }

    /** A long paste is words again, under those that are written. */
    fun words(file: ChatFile) {
        if (file !in files) return
        scope.launch {
            val text = withContext(Dispatchers.IO) { try { file.file.readText() } catch (_: java.io.IOException) { null } } ?: return@launch
            if (file !in files) return@launch
            remove(file)
            goOn(text)
        }
    }

    private fun under(text: String) = draft.trimEnd().let { if (it.isEmpty()) text else it + "\n" + text }.let { fill(it, it.length) }

    /** [text] that comes from elsewhere is gone on with here, under what is written. */
    fun goOn(text: String) {
        under(text)
        call()
    }

    /** The field holds [text] from here on, with the caret at [caret]: a command or a file was chosen for what stood there. */
    fun fill(text: String, caret: Int) = edit {
        replace(0, length, text)
        selection = TextRange(caret.coerceIn(0, text.length))
    }

    /** Begins a command before all that is written, or the name of a file after it, to be gone on with. */
    fun begin(mark: Char) {
        val words = draft
        if (mark == '/') fill(if (words.isBlank()) "/" else "/ " + words.trimStart(), 1) else follow("$mark")
        call()
    }

    /** Names a [file] after all that is written, as "@" does. */
    fun name(file: String) = follow(namedAt(file) + " ")

    private fun follow(word: String) =
        (draft + (if (draft.isEmpty() || draft.last().isWhitespace()) "" else " ") + word).let { fill(it, it.length) }

    private fun edit(change: TextFieldBuffer.() -> Unit) {
        field.edit(change)
        pieces.put(draft)
        typed(draft)
    }

    /** [words] went elsewhere with what they asked for; what was written on since stays. */
    fun leaves(words: String) {
        val now = afterSent(draft, words)
        if (now != draft) write(now)
    }

    /** The field is to have the keyboard. */
    fun call() { calls++ }
    /** Whether somebody called since it was last asked. */
    fun called(): Boolean = (heeded != calls).also { heeded = calls }

    private fun typed(now: String, of: String?, voice: Boolean = false) {
        typedAt = clock()
        problem = null
        unqueued()
        changed(now, of, if (known.isEmpty()) now == "!" && of == null && alone else marked && commandIn(now) != null)
        onTyped(voice)
    }

    /** Puts words into the field that were not typed there: a message of their own, whatever card stands over it. */
    fun write(text: String) {
        show(text)
        changed(text, null)
    }

    /** [words] and [files] are in the empty field again as what was written for card [of]: the answer they went with did not count. */
    fun again(words: String, of: String, files: List<ChatFile> = emptyList()) = put(ChatWritten(words, files, card = of))

    /** What the field holds is kept with the card it is for, and leaves the field. */
    fun given() = put(ChatWritten(""))

    /** What stands in the field is no answer to a card any more, but a message. */
    fun apart() { if (card != null) changed(draft, null) }

    private fun show(text: String) {
        if (draft == text) return
        field.setTextAndPlaceCursorAtEnd(text)
        pieces.put(text)
    }

    private fun changed(now: String, of: String?, runs: Boolean = false) {
        if (now != known) held = null
        if (now.isBlank()) behind = null
        known = now
        marked = runs
        shut = shut?.moved(now)
        keep.draft = now
        if (card != of) {
            card = of
            keep.beside = written()
        }
        if (now.isBlank() && editing == null && note != FieldNote.Queued) note = null
        tell()
    }

    /** The agent asks something: what is said now is heard once that is answered. */
    private val asks get() = line.ready && openAsks(line.state?.asks.orEmpty(), line.items).isNotEmpty()
    /** The message that waits for a card's answer is no longer what the field speaks of. */
    private fun unqueued() { if (note == FieldNote.Queued) note = null }

    /** Another conversation goes on here: a card of it may be called as the one these words were begun under. */
    fun another() {
        if (shared.card != null) share(shared.copy(card = null))
    }

    /** What is said next begins a new conversation, or goes on in this one after all. What is written stays for it. */
    fun beginsAnew(now: Boolean) {
        if (shared.anew == now) return
        share(shared.copy(card = null, anew = now))
        if (now && editing == null) call()
    }

    /** The field's words where they are for the card that stands: its no with what to do instead, or the answer to its question. Not once an
     * answer to it is on its way, never those of a waiting message being changed, not with a quote or, where its answer takes none, a file: words with
     * one are a message; and a command is no reason for a no. Files that are the answer by themselves have no words. */
    val instead: String?
        get() = draft.trim().takeIf { words ->
            val card = taking()?.takeIf { it.key == this.card && !it.away } ?: return@takeIf false
            if (card.files) (words.isNotEmpty() || files.isNotEmpty()) && quotes.isEmpty() && kept.isEmpty() && editing == null
            else words.isNotEmpty() && alone && !(card.no && command(words))
        }

    private fun written() = ChatWritten(known, files.toList(), quotes, kept, card, anew)

    /** The whole of the field at once. */
    private fun put(all: ChatWritten) {
        held = null
        show(all.text)
        files.clear()
        files.addAll(all.files)
        quotes = all.quotes
        kept = all.kept
        card = all.card
        anew = all.anew
        changed(all.text, all.card)
        keep.beside = written()
    }

    /** What stands in the field for every client of the chat. While a waiting message is changed in it, that is what stood there
     * before: the words of a message that waits are no draft. */
    private val shared: ChatWritten get() = editing?.before ?: written()

    private fun share(all: ChatWritten) {
        val changing = editing?.with(before = all) ?: return put(all)
        editing = changing
        keep.editing = changing
        tell()
    }

    /** The shared words and files, for the keeper of what was written for a question. */
    var sharedText: String
        get() = shared.text
        set(value) = share(shared.copy(text = value, card = null))
    var sharedFiles: List<ChatFile>
        get() = shared.files
        set(value) = share(shared.copy(files = value, card = null))

    // The same words on every client: said a moment after typing stops, at once when the field is emptied.
    private val telling = DraftTelling(keep.agreed, keep.told)
    private var typedAt = Long.MIN_VALUE / 2
    private var pausing: Job? = null
    private var later: Job? = null
    private val told get() = shared.let { ChatField(it.text, it.quotes, it.kept, it.anew) }
    private val tells get() = !follows && line.ready && line.state?.can?.contains("draft") == true
    /** The chat takes a message at a place of its queue, and files with a change to one. */
    private val moves get() = line.state?.can?.contains("move") == true
    private val writing get() = editing == null && clock() - typedAt < lull

    private fun tell() {
        pausing?.cancel()
        if (telling.contested) takeLater()
        if (!tells || !telling.owes(told)) return
        if (told.blank) say() else pausing = scope.launch { delay(pause); say() }
    }

    private fun say() {
        val now = told
        if (!tells || !telling.owes(now)) return
        telling.says(now)
        remember()
        // Only the pause before it is ever cancelled: once said, the computer has it, and what is heard of it is this phone's own.
        scope.launch {
            try { line.draft(now.text, now.quotes, now.files, now.anew, KeyPlace.names(now.text).mapNotNull { name -> keys.tails[name]?.let { name to it } }.toMap()); telling.took(now) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (_: ChatRefusal) { telling.refused(now) }
            // The connection was lost: whether it was heard shows once the chat is there again.
            catch (_: Exception) {}
            remember()
        }
    }

    /** What both know of each other's field is kept with the words. The app may end before the computer has answered, and the words of a
     * message that went meanwhile would come back from there as if somebody had written them anew. */
    private fun remember() {
        keep.agreed = telling.agreed
        keep.told = telling.unanswered
    }

    /** The keys whose places stand in the field (0.53). */
    val keys = PastedKeys()

    /** The computer said what stands in the field. */
    fun heard(draft: ChatDraft) {
        if (follows) return
        keys.tails.putAll(draft.keys)
        val now = ChatField(draft.text, draft.quotes, draft.files, draft.anew)
        val waited = telling.contested
        if (telling.hears(now, draft.by == by, told, writing)) take(now)
        remember()
        if (telling.contested) takeLater() else if (waited) tell()
    }

    /** What another client wrote while somebody wrote here is looked at again once they stopped. */
    private fun takeLater() {
        later?.cancel()
        later = scope.launch {
            while (writing) delay((typedAt + lull - clock()).coerceAtLeast(1))
            telling.late(told)?.let { take(it); remember() }
        }
    }

    private fun take(now: ChatField) = share(shared.copy(text = now.text, quotes = now.quotes, kept = now.files, card = null, anew = now.anew))

    /** The chat is there, or there again: what was written without it is told now, unless another client wrote there meanwhile. */
    fun ready() {
        telling.heardAll()
        remember()
        if (telling.contested) takeLater() else say()
        // With the line before it that ended.
        editing?.takeIf { !it.out && keeps }?.let(::begins)
    }

    /** The chat told something new: the card a message waits for may have its answer, and a message that is changed where it waits may
     * have gone. */
    fun follow() {
        if (line.ready && !asks) unqueued()
        val changing = editing ?: return
        if (!changing.out && line.ready && line.item(changing.item)?.state != "waiting") went(changing, GONE)
    }

    // Files.

    /** A file for the message in the field, once it is read: for the one it was chosen for, whatever stands in the field by then. Where that
     * is a waiting message that was left as it was meanwhile, nobody wants the file any more. */
    override fun take(name: String?, failed: () -> Unit, read: suspend () -> ChatFile) =
        comes(ChatReadingFile(name, editing?.key, asked()) { one -> reads(one, { reading.remove(one); failed() }) { read() } })

    override fun fetch(failed: () -> Unit, read: suspend (named: (String) -> Unit) -> ChatFile) = comes(ChatReadingFile(null, editing?.key, asked()) { one ->
        reads(one, { why ->
            // An answer goes without it, and what can never go along is not tried again.
            one.failed = why !is NoFile && one.card == null
            if (one.failed) return@reads
            reading.remove(one)
            if (why is NoFile) problem = why.message else failed()
        }) { read { one.name = it } }
    })

    private fun comes(one: ChatReadingFile) {
        held = null
        // Chosen in the empty field it is for the card over that, and so are the words beside it.
        if (one.card != null && one.card != card) changed(draft, one.card)
        reading.add(one)
        one.begin()
    }

    /** Reads [one] and puts it where it was chosen for; [failed] is told where it cannot be read. */
    private fun reads(one: ChatReadingFile, failed: (Exception) -> Unit, read: suspend () -> ChatFile) = scope.launch {
        try {
            val file = read()
            if (one !in reading) return@launch run { file.file.delete() }
            reading.remove(one)
            when {
                // The same one twice says no more to a question than once.
                one.card != null && taking()?.key == one.card && files.any { it.name == file.name && it.size == file.size } -> return@launch run { file.file.delete() }
                // Another question is in front by now, or none.
                one.card != null && taking()?.key != one.card -> if (!late(file, one.card)) beside(file, one)
                editing?.key == one.of || one.of == null -> beside(file, one)
                else -> return@launch run { file.file.delete() }
            }
            file.said?.let { problem = it }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            failed(error)
        } finally {
            unasked()
            goesNow()
        }
    }

    /** [file] stands beside the words it was chosen for, those of the field or what stood there before. */
    private fun beside(file: ChatFile, one: ChatReadingFile) {
        if (editing?.key != one.of) return share(shared.let { it.copy(files = it.files + file) })
        files.add(file)
        keep.beside = written()
    }

    override fun let(one: ChatReadingFile) {
        held = null
        one.end()
        reading.remove(one)
        unasked()
    }

    /** What was told to go is not meant to any more: it stays in the field. */
    fun stay() { held = null }

    /** What waited for its files goes once the last of them is here: as a message, whatever is asked over the field by then, and into the turn only where the agent hears it there. */
    private fun goesNow() {
        val now = held?.now ?: return
        if (waits) return
        val chat = line.state
        says(now && !asks && (chat?.working != true || "steer" in chat.can), waited = true)
    }

    /** The card a file that is chosen now is for: the one that takes files, over the empty field or over what is written for it. */
    private fun asked(): String? = taking()?.takeIf { it.files && !it.away && !anew && (clear || it.key == card) }?.key
    /** With neither words nor files the field is for no card. */
    private fun unasked() { if (clear && card != null) changed(draft, null) }
    /** What becomes of a file for a question that is not in front any more, by what that is kept by; whether it is with that. */
    var late: (ChatFile, String) -> Boolean = { _, _ -> false }
    /** Whether a card took the key that was pasted. */
    var takesKey: (String) -> Boolean = { false }
    override val takesMore: Boolean get() = asked() == null || files.size + reading.size < ANSWER_FILES

    fun remove(file: ChatFile) {
        held = null
        files.remove(file)
        keep.beside = written()
        file.file.delete()
        unasked()
    }

    /** Something that was said goes along as a quote, told [from] where it is, and the field waits for what there is to say to it. One that is too much for a message with those that
     * stand there goes as a file. */
    fun quote(from: String, text: String) {
        if (text.isBlank()) return
        fun beside() {
            held = null
            quotes = quotes + JSONObject().put("from", from).put("text", text)
            keep.beside = written()
            tell()
        }
        if (quotes.sumOf { ChatPasted.bytes(it.optString("text")) } + ChatPasted.bytes(text) <= ChatPasted.MOST) beside()
        else take(null, ::beside) { ChatPasted.kept(folder, ChatPasted.quoteName(from), text, null) }
        call()
    }

    /** What a person has to say to one of the quotes: it goes under that one; nothing takes it away. */
    fun remark(one: JSONObject, words: String) {
        held = null
        quotes = quotes.map { quote -> if (quote !== one) quote else JSONObject(quote.toString()).apply { if (words.isBlank()) remove("remark") else put("remark", words.trim()) } }
        keep.beside = written()
        tell()
    }

    /** What was put beside the words, here or in a window, can be taken out again, a quote or a file. */
    fun removeKept(one: JSONObject) {
        held = null
        quotes = quotes.filter { it !== one }
        kept = kept.filter { it !== one }
        keep.beside = written()
        tell()
    }

    override var shot: File?
        get() = keep.shot
        set(value) { keep.shot = value }
    override val folder get() = keep.folder

    // Saying it.

    /** What the finger is to feel of it, while somebody looks at this chat. */
    var feels: (Felt) -> Unit = {}

    /** Says what stands in the field: now, read at the agent's next step, or after the turn. A waiting message that was changed goes back
     * to its place. While a file of it is still being read it goes as soon as that is here. */
    fun send(now: Boolean) {
        typed(draft)
        if (stays || empty && !waits) return
        feels(Felt.Heard)
        if (waits) held = HeldBack(now) else says(now)
    }

    /** Ends the turn that runs, and begins the next with what stands in the field, before all that waits. What that turn asked goes with it, so the words are a message in any case. */
    fun stopAndSend() {
        typed(draft)
        if (waits || empty || editing != null) return
        feels(Felt.Heard)
        says(now = true, ends = line.state?.takeIf { it.working }?.let { it.began ?: 0L })
    }

    private fun says(now: Boolean, waited: Boolean = false, ends: Long? = null) {
        held = null
        problem = null
        val all = written()
        val text = withQuotes(all.quotes, all.text.trim())
        val changing = editing
        if (changing != null) return back(changing, text, all.files, all.kept)
        note = null
        val outgoing = Outgoing(UUID.randomUUID().toString(), text, all.files, now || all.anew, all.kept.map(::named), anew = all.anew, ends = ends)
        put(outgoing, waited)
        taken = null
        put(ChatWritten(""))
        full = false
        if (now) sends(outgoing.key)
        // Without the chat nothing comes of it yet, and nobody waits for that with the keyboard.
        if (!line.ready) arrived(outgoing.key)
    }

    /** What stood in the field was said, as [key]: once that [arrived] the keyboard may go. */
    fun sends(key: String) { sent = key to clock() }

    fun arrived(key: String) {
        val (last, at) = sent ?: return
        if (last != key) return
        sent = null
        if (typedAt <= at && clock() - at < LATELY) went++
    }

    /** Runs the line in the field. What did not run stands there again, as a line still, with why; where something else is written by then, why names it. [says] has that in the
     * phone's words. */
    fun runLine(says: LineSays) {
        val typed = draft
        val command = commandIn(typed).orEmpty()
        problem = if (command.isEmpty()) says.empty else if (!line.ready) says.away else null
        if (problem != null) return
        feels(Felt.Heard)
        val key = UUID.randomUUID().toString()
        put(ChatWritten(""))
        full = false
        sends(key)
        says(null)
        scope.launch {
            val why = try {
                // Over this connection alone: hours later nobody expects it to run.
                line.ask(JSONObject().put("key", key).put("do", "shell").put("command", command), again = false)
                return@launch arrived(key)
            } catch (cancelled: CancellationException) { throw cancelled }
                catch (refusal: ChatRefusal) { refusal.words }
                catch (_: Exception) { says.lost }
            feels(Felt.Failed)
            if (!clear) return@launch run { problem = says.not(typed, why) }
            show(typed)
            changed(typed, null, runs = true)
            problem = why
        }
    }

    /** Says [text] as a message of its own, beside what stands in the field; [once] for that: pressed twice it goes once. [first] is asked
     * of the chat before it, and where that is refused the message does not go. [instead] is the one that was not sent, whose place it takes. */
    fun say(text: String, now: Boolean, kept: List<JSONObject> = emptyList(), once: String? = null, first: JSONObject? = null, instead: String? = null) {
        if (once == null || this.once.add(once))
            put(Outgoing(UUID.randomUUID().toString(), text, emptyList(), now, kept.map(::named), once = once, first = first, instead = instead))
    }

    /** One that was taken out of those that wait goes back to its [place] there, [held] as it was. */
    fun waitAgain(text: String, kept: List<JSONObject>, place: Int, held: Boolean) =
        put(Outgoing(UUID.randomUUID().toString(), text, emptyList(), now = false, kept.map(::named), place = place, hold = held))

    /** Opens the conversation with what new work was begun with. The mark that comes back is its [Outgoing.once]: its key is another one once it was refused. */
    fun first(text: String, files: List<ChatFile>): String {
        val mark = "first-" + UUID.randomUUID()
        put(Outgoing(UUID.randomUUID().toString(), text, files, now = true, once = mark))
        return mark
    }

    /** What was written for this chat elsewhere is in its field, before what is being written there. */
    fun bring(text: String, files: List<ChatFile>) {
        val here = shared
        share(here.copy(text = joined(text, here.text), files = files + here.files, card = null))
    }

    fun said(once: String) = once in this.once
    /** What it was said for is over, and may come anew. */
    fun over(once: String) { if (outbox.none { it.once == once }) this.once.remove(once) }

    private fun says(key: String?, waited: Boolean = false) {
        saying = key
        this.waited = waited
        sayings++
    }

    private fun put(said: Outgoing, waited: Boolean = false) {
        val outgoing = if (said.within == null) said.with(why = said.why, within = line.folder) else said
        outbox.add(outgoing)
        fresh += outgoing.key
        keep.outbox = outbox.toList()
        says(outgoing.key, waited)
        if (outgoing.place == null && outgoing.takes == null) onSaid()
        if (outgoing.why != null) return
        if (asks && outgoing.ends == null) note = FieldNote.Queued
        deliver(outgoing)
    }

    /** Goes once, after the one said before it: its files first, each part with a key of its own, then the message with its key. */
    private fun deliver(outgoing: Outgoing) {
        if (delivering[outgoing.key]?.isActive == true) return
        delivering[outgoing.key] = scope.launch {
            try {
                val told = order.withLock { request(outgoing).let { asked -> if (outgoing.anew) begins { line.ask(asked) } else line.ask(asked) } }
                done(outgoing)
                if (outgoing.ends != null) goesFirst(told.optString("id"))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refusal: ChatRefusal) {
                refused(outgoing, refusal.words)
            } catch (_: Exception) {
                refused(outgoing, unsent())
            } finally {
                delivering.remove(outgoing.key)
                over.remove(outgoing.key)
            }
        }
    }

    /** How much of its files is over, from 0 to 1, while they go; null where that is a matter of a moment, or done. */
    fun over(outgoing: Outgoing): Float? = over[outgoing.key]?.takeIf { it < 1 }

    /** What a turn was stopped for begins the next, before the others that wait: as a new message it goes after them. */
    private suspend fun goesFirst(id: String) {
        if (line.state?.queue.orEmpty().none { it != id }) return
        // Where that is not done, or not heard, it goes after them.
        try { line.now(id) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
    }

    /** What the chat is asked for it, once its files are there and the message it was changed from is out of the queue. */
    private suspend fun request(outgoing: Outgoing): JSONObject {
        outgoing.first?.let { line.ask(JSONObject(it.toString()).put("key", outgoing.key + "-a")) }
        // Over this connection or not at all, as any press on what one sees: else the message is not sent, and says so.
        outgoing.ends?.let { turn -> if (line.state?.let { it.working && it.phase != "stopping" && (it.began ?: 0L) == turn } == true) line.stop() }
        val changes = outgoing.takes?.takeIf { outgoing.place == null }
        if (changes == null) outgoing.takes?.let { drop(outgoing.key, it) }
        val all = outgoing.files.sumOf { it.size }
        var there = 0L
        if (all > PART) over[outgoing.key] = 0f
        val ids: List<Any> = outgoing.files.mapIndexed { index, file ->
            upload(outgoing.key + "-f" + index, file) { more ->
                there += more
                if (all > PART) over[outgoing.key] = there.toFloat() / all
            }
        }
        val request = JSONObject().put("key", outgoing.key).put("text", outgoing.text)
        val secrets = KeyPlace.names(outgoing.text).mapNotNull { name -> keys.value(name)?.let { JSONObject().put("name", name).put("value", it) } }
        if (secrets.isNotEmpty() && "secrets" in line.state?.can.orEmpty()) request.put("secrets", JSONArray(secrets))
        // An older chat leaves a changed message its files.
        if (changes == null || moves) request.put("files", JSONArray(ids + outgoing.kept))
        return if (changes != null) request.put("do", "edit").put("id", changes)
            else request.put("do", "send").put("when", if (outgoing.now) "now" else "after").putOpt("place", outgoing.place).putOpt("instead", outgoing.instead)
                .apply { if (outgoing.hold) put("hold", true) }.putOpt("in", outgoing.within).apply { if (outgoing.anew) put("anew", true) }
    }

    /** It is said again only where the person says so, and then with another key: the chat answers one it refused as it did. */
    private fun refused(outgoing: Outgoing, why: String) {
        val at = outbox.indexOfFirst { it.key == outgoing.key }
        if (at < 0) return
        unqueued()
        // No conversation began, and it was written for none that is there: it is in the field again, to begin one.
        if (outgoing.anew) {
            feels(Felt.Failed)
            recalled(outgoing)
            problem = why
            return
        }
        // The one whose place it was to take stands there still, with the same words: only why is said.
        if (outgoing.instead != null) {
            feels(Felt.Failed)
            outgoing.once?.let(once::remove)
            problem = why
            return done(outgoing)
        }
        val waiting = outgoing.takes?.let(line::item)
        // It went as it was while it was on its way back to its place: there is nothing more to say of it.
        if (waiting != null && waiting.state != "waiting" && waiting.text == outgoing.text && outgoing.files.isEmpty() &&
            outgoing.kept.map { it.optString("path") } == waiting.onComputer().map { it.optString("path") }) return done(outgoing)
        feels(Felt.Failed)
        // The message it was changed from went, or is out of the queue: what was written is one of its own from now on.
        val alone = outgoing.takes != null && waiting?.state != "waiting"
        change(at, outgoing.with(UUID.randomUUID().toString(), outgoing.takes?.takeUnless { alone }, outgoing.place?.takeIf { waiting == null || !alone }, why))
    }

    private fun change(at: Int, outgoing: Outgoing) {
        outbox[at] = outgoing
        keep.outbox = outbox.toList()
    }

    /** Brings [file] to the chat's computer, each part of it with a [key] of its own, and [told] how much each brought; what it is called there. */
    suspend fun upload(key: String, file: ChatFile, told: (Int) -> Unit = {}): String {
        // An app before this one gave larger parts by the first of these names: what it had begun is begun anew, and not gone on with at another place.
        val id = line.ask(JSONObject().put("key", "$key-n").put("do", "file").put("name", file.name).put("type", file.type)
            .put("bytes", file.size)).getString("file")
        val buffer = ByteArray(PART)
        var part = 0
        withContext(Dispatchers.IO) { file.file.inputStream() }.use { input ->
            while (true) {
                var got = 0
                val data = withContext(Dispatchers.IO) {
                    while (got < buffer.size) {
                        val r = input.read(buffer, got, buffer.size - got)
                        if (r < 0) break
                        got += r
                    }
                    if (got == 0) null else Base64.getEncoder().encodeToString(if (got == buffer.size) buffer else buffer.copyOf(got))
                } ?: break
                line.ask(JSONObject().put("key", "$key-n$part").put("do", "part").put("file", id).put("data", data))
                part++
                told(got)
            }
        }
        return id
    }

    private fun done(outgoing: Outgoing) {
        outbox.removeAll { it.key == outgoing.key }
        keep.outbox = outbox.toList()
        for (file in outgoing.files) file.file.delete()
        arrived(outgoing.key)
    }

    /** Whether one that waits here for the connection, or for its files to be over, can be changed or taken back: it is a message of its own, neither one that waits changed nor in the place
     * of another. */
    fun waitsHere(outgoing: Outgoing) = outgoing.why == null && (!line.ready || over(outgoing) != null) && outgoing.takes == null && outgoing.place == null && outgoing.instead == null &&
        outbox.any { it.key == outgoing.key }

    /** Takes one that waits here back, its files with it, to be brought back as it was ([again]); whether it may have gone all the same, over a connection that was lost before the chat
     * answered. */
    fun takeBack(outgoing: Outgoing): Boolean {
        val went = line.went(outgoing.key) || outgoing.key !in fresh
        gone(outgoing)
        return went
    }

    /** One that was taken back waits again, with the key it had: should it have gone, the chat takes it once. */
    fun again(outgoing: Outgoing) = put(outgoing)
    /** One that was taken back is not wanted any more. */
    fun let(outgoing: Outgoing) { for (file in outgoing.files) file.file.delete() }

    /** A refused message is said again by the person, or let go. */
    fun retry(outgoing: Outgoing) {
        val at = outbox.indexOfFirst { it.key == outgoing.key }
        if (at < 0 || outgoing.why == null) return
        val again = outgoing.with()
        change(at, again)
        says(again.key)
        deliver(again)
    }

    fun forget(outgoing: Outgoing) {
        gone(outgoing)
        for (file in outgoing.files) file.file.delete()
    }

    /** A message that did not go is in the field again, before what is being written there. */
    fun recall(outgoing: Outgoing) {
        recalled(outgoing)
        if (editing == null) call()
    }

    private fun recalled(outgoing: Outgoing) {
        val here = shared
        // Words after "/plan" are to be planned again.
        val words = if (outgoing.first == null) outgoing.text else "/plan " + outgoing.text
        share(here.copy(text = joined(words, here.text), files = outgoing.files + here.files, kept = outgoing.kept + here.kept, card = null, anew = outgoing.anew || here.anew))
        gone(outgoing)
    }

    private fun gone(outgoing: Outgoing) {
        // The one it was changed from waits as it was, and may go.
        if (outgoing.place == null) outgoing.takes?.let(::ends)
        delivering.remove(outgoing.key)?.cancel()
        outgoing.once?.let(once::remove)
        outbox.removeAll { it.key == outgoing.key }
        keep.outbox = outbox.toList()
    }

    /** The field's words go with [request], which is no message: they are kept until it is answered. */
    fun give(request: JSONObject, of: String? = null) {
        val one = ChatAway(UUID.randomUUID().toString(), draft, request, of)
        away.add(one)
        keep.away = away
        put(ChatWritten(""))
        sends(one.key)
        say(one)
    }

    private fun say(one: ChatAway) {
        scope.launch {
            val why = try { line.ask(JSONObject(one.request.toString()).put("key", one.key)); null }
                catch (cancelled: CancellationException) { throw cancelled }
                catch (refusal: ChatRefusal) { refusal.words }
                catch (_: Exception) { unsent() }
            if (why != null) {
                // They are where they were written, for the same card, with what was typed there since after them.
                val here = shared
                share(here.copy(text = joined(one.words, here.text), card = one.card?.takeIf { here.text.isBlank() || here.card == it }))
            }
            away.remove(one)
            keep.away = away
            answered(one, why)
            if (why == null) arrived(one.key)
        }
    }

    /** The tab of this chat is gone. The words that nobody has, to be taken along. They stay where they are kept, for the conversation may be
     * taken up again; but no message of them goes by itself then, after it was told that it did not go. */
    fun closed(): String? {
        for ((at, outgoing) in outbox.toList().withIndex()) if (outgoing.why == null) {
            change(at, outgoing.with(why = unsent()))
            delivering.remove(outgoing.key)?.cancel()
        }
        return (outbox.map { it.told } + away.map { it.words } + listOfNotNull(editing?.before?.text) + draft).filter { it.isNotBlank() }
            .joinToString("\n\n") { it.trim() }.ifEmpty { null }
    }

    // A waiting message, changed in the field.

    /** Takes [item] into the field to be changed. Where the chat keeps it meanwhile it stays where it waits. Else it leaves the queue and goes back to its place,
     * where the chat has places and the queue moves on, or is changed where it waits, as is one that somebody else sent: put back it would be this person's. What
     * stood in the field is there again afterwards. */
    fun change(item: ChatItem) {
        val state = line.state ?: return
        if (editing != null) return
        val changing = ChatEditing(UUID.randomUUID().toString(), item.id, state.queue.indexOf(item.id).coerceAtLeast(0), item.text,
            item.onComputer(), !keeps && moves && state.held == null && sender(item) == null, written())
        editing = changing
        keep.editing = changing
        problem = null
        put(ChatWritten(item.text, kept = changing.files))
        if (changing.out) takeOut(changing) else if (keeps) begins(changing)
        call()
    }

    /** The chat is told that it is changed here: refused, somebody else does so already, or it went. */
    private fun begins(changing: ChatEditing) {
        scope.launch {
            try { line.change(changing.item) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { editing?.takeIf { it.key == changing.key }?.let { went(it, refusal.words) } }
            catch (_: Exception) {}
        }
    }

    /** It is changed here no more, and waits as it was. */
    private fun ends(item: String) {
        if (!keeps || !line.ready || line.item(item)?.state != "waiting") return
        scope.launch { try { line.endChange(item) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
    }

    private suspend fun drop(key: String, item: String) {
        try { line.ask(JSONObject().put("key", "$key-d").put("do", "drop").put("id", item)) }
        // Out already: taken out here before the app ended, or by somebody else. One that went long ago is no longer among those held here.
        catch (refusal: ChatRefusal) { if (line.item(item) != null || knows(item)) throw refusal }
    }

    private suspend fun knows(item: String) = try { line.ask(JSONObject().put("do", "item").put("id", item)); true } catch (_: ChatRefusal) { false }

    private fun takeOut(changing: ChatEditing) {
        scope.launch {
            try { drop(changing.key, changing.item) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) { editing?.takeIf { it.key == changing.key }?.let { went(it, refusal.words) } }
            catch (_: Exception) {}
        }
    }

    /** The message that was being changed went as it was. What was written stays in the field, as a message of its own, and so do the files
     * that are still being read for it. */
    private fun went(changing: ChatEditing, why: String) {
        for (one in reading) if (one.of == changing.key) one.of = null
        val here = written()
        val before = changing.before
        end(if (here.text.trim() == changing.text.trim() && here.files.isEmpty()) before
            else before.copy(text = joined(before.text, here.text), files = before.files + here.files, card = null))
        problem = why
    }

    /** It goes back to its place with [text], and what stood in the field before is there again. With [why] it stays here until the person
     * says it. */
    private fun back(changing: ChatEditing, text: String, files: List<ChatFile>, kept: List<JSONObject>, why: String? = null) {
        if (changing.out || text != changing.text || files.isNotEmpty() || kept != changing.files)
            put(Outgoing(changing.key, text, files, now = false, kept.map(::named), changing.item, changing.place.takeIf { changing.out }, why = why))
        else ends(changing.item)
        end(changing.before)
    }

    private fun end(before: ChatWritten) {
        // Nobody wants what was chosen for it any more.
        for (one in coming) if (one.of != null) let(one)
        editing = null
        keep.editing = null
        put(before)
        onFree()
    }

    /** Leaves the waiting message as it was, at its place. Where the agent was stopped meanwhile it would begin again with it, so there it
     * waits here for the person's word. */
    fun leave() {
        val changing = editing ?: return
        for (file in files) file.file.delete()
        problem = null
        back(changing, changing.text, emptyList(), changing.files, if (changing.out && stopped) unsent() else null)
    }

    /** The agent was stopped, or is being, and nothing has begun since. */
    private val stopped: Boolean
        get() {
            val chat = line.state ?: return false
            return chat.paused || chat.phase == "stopping" ||
                !chat.working && line.items.lastOrNull { it.kind == "turn" }?.json?.optString("end") == "stopped"
        }

    // A turn taken back.

    /** The words and files that came into the field from there: they leave it again where the going back is undone. */
    private var taken: Pair<String, List<JSONObject>>? = null

    /** The words and files of a message that does not go are in the field, before what is being written there; [unlessThere], once and no second time. */
    fun before(text: String, files: List<JSONObject>, unlessThere: Boolean = false) {
        val here = shared
        val there = unlessThere && text.isNotEmpty() && here.text.startsWith(text) && files.all { file -> here.kept.any { it.optString("path") == file.optString("path") } }
        if (!there) share(here.copy(text = joined(text, here.text), kept = files + here.kept, card = null))
        if (editing == null) call()
    }

    /** A message gone back to: it is in the field, before what is being written there. */
    fun rewound(text: String, files: List<JSONObject>) {
        val here = shared
        share(here.copy(text = if (here.text.trim() == text.trim()) here.text else joined(text, here.text), kept = files + here.kept, card = null))
        taken = text to files
        call()
    }

    /** The conversation has the message again, so the field has it no more, unless it was changed there. */
    fun unwound() {
        val (text, files) = taken ?: return
        taken = null
        val here = shared
        if (here.text.trimStart().startsWith(text.trim())) share(here.copy(text = afterSent(here.text, text), kept = here.kept.filterNot { it in files }))
    }

    /** What is being written goes on from [other], the conversation of the same Terminal before this one. What was said there and not
     * taken by anybody is in the field too. */
    fun takeFrom(other: ChatWriting) {
        if (!empty || editing != null) return
        val changing = other.editing
        if (changing != null) other.end(changing.before.copy(text = joined(changing.before.text, other.draft), files = changing.before.files + other.files, card = null))
        val unsaid = other.outbox.toList()
        val was = other.written()
        put(was.copy(text = (unsaid.map { it.text } + was.text).reduce(::joined), files = unsaid.flatMap { it.files } + was.files,
            kept = unsaid.flatMap { it.kept } + was.kept, card = null))
        note = if (empty) null else FieldNote.Before
        for (outgoing in unsaid) other.delivering.remove(outgoing.key)?.cancel()
        other.outbox.clear()
        other.keep.outbox = emptyList()
        other.put(ChatWritten(""))
    }

    companion object {
        /** As many files as go with one answer. */
        const val ANSWER_FILES = 10
        private const val GONE = "It is not waiting any more."
        /** What was said arrives by then, or whoever said it does something else in the meantime. */
        private const val LATELY = 5_000L
        /** What goes of a file at once, in bytes: so little that one sees it move. */
        private const val PART = 256 shl 10
    }
}

/** What the phone says of a line that did not run. */
internal class LineSays(val empty: String, val away: String, val lost: String, val not: (line: String, why: String) -> String)

/** What stands behind the "!" of a line for the shell; none where [words] are no such line, or more than one. */
internal fun commandIn(words: String): String? = if (words.startsWith('!') && words.none { it in "\n\r\u2028\u2029" }) words.drop(1).trim() else null


/** Two pieces of words as they stand in one field. */
internal fun joined(first: String, then: String) = when {
    first.isBlank() -> then
    then.isBlank() -> first
    else -> first.trimEnd() + "\n\n" + then
}

/** The files of a message, where they lie on the chat's computer. */
internal fun ChatItem.onComputer(): List<JSONObject> = objects("files").filter { it.optString("path").isNotEmpty() }

/** A file of the computer as a message names it. */
private fun named(file: JSONObject): JSONObject = file.optString("path").let { path ->
    JSONObject().put("path", path).put("name", file.optString("name").ifEmpty { path.substringAfterLast('/') })
        .put("type", file.optString("type").ifEmpty { "application/octet-stream" })
}

/** What this phone and the chat's computer know of each other's field.
 *
 * The computer tells every client what stands there, and this phone also what it said itself, a moment later: by then the field may
 * hold something else. So what was [said] is remembered until it is heard, and is never taken for news. What another client wrote is
 * taken in where nothing was written here since both last [agreed]. Else it waits, and as long as it does the computer is not told what
 * stands here: that would take its place there, and it would be nowhere any more. */
internal class DraftTelling(agreed: ChatField, said: List<ChatField> = emptyList()) {
    var agreed = agreed
        private set
    private val said = ArrayDeque(said)
    /** What it was told and has not answered for: that is remembered after the app ended too. */
    val unanswered: List<ChatField> get() = said.toList()
    /** What another client wrote and the field did not take: the computer holds it now. */
    private var other: ChatField? = null
    val contested get() = other != null

    /** Whether the computer is still to hear that the field holds [here]. */
    fun owes(here: ChatField) = other?.blank != false && here != (said.lastOrNull() ?: other ?: agreed)

    fun says(now: ChatField) { said.addLast(now) }

    /** It answered that it holds [now]: it tells nobody where it did already. */
    fun took(now: ChatField) { if (said.any { it === now }) agree(now) }

    /** It would not hold [now]: this phone keeps it as its own. */
    fun refused(now: ChatField) { said.removeAll { it === now } }

    /** The computer told all it holds, on a new connection: what was said into the one before was heard by then, or never will be. */
    fun heardAll() { said.clear() }

    private fun agree(now: ChatField) {
        while (said.first() !== now) said.removeFirst()
        said.removeFirst()
        agreed = now
        other = null
    }

    /** The computer told that the field holds [told], which this phone wrote where it is [mine]. True where [here], what it holds now,
     * gives way to it; never while somebody is [writing]. */
    fun hears(told: ChatField, mine: Boolean, here: ChatField, writing: Boolean): Boolean {
        if (mine) said.firstOrNull { it.text == told.text }?.let { agree(it); return false }
        val since = here != agreed
        when {
            told == here -> { agreed = told; other = null }
            told == agreed -> other = null
            // This phone's own from before the app ended: what stands here was written after it.
            mine && since && said.isEmpty() -> { agreed = told; other = null }
            // Emptied there: that is nothing which what was written here since could take the place of.
            told.blank && since && !here.blank -> { agreed = told; other = null }
            writing || said.isNotEmpty() || since && !here.blank -> other = told
            else -> { agreed = told; other = null; return true }
        }
        return false
    }

    /** Nobody writes here any more: what another client wrote meanwhile, where nothing here would be written over. */
    fun late(here: ChatField): ChatField? =
        other?.takeIf { said.isEmpty() && (here == agreed || here == it || here.blank) }?.also { agreed = it; other = null }
}

/** The words a message goes with: a draft's quotes first, each a Markdown quote that no line and no fence of its own can leave, then
 * what was written. */
internal fun withQuotes(quotes: List<JSONObject>, words: String): String =
    (quotes.map(::markdown) + words).filter { it.isNotEmpty() }.joinToString("\n\n")

private fun markdown(quote: JSONObject): String {
    val from = quote.optString("from").replace('\n', ' ')
    val lines = quote.optString("text").trimEnd('\n', '\r').split("\r\n", "\n", "\u2028", "\u2029")
    val code = quote.opt("code") as? String
    val out = ArrayList<String>()
    if (from.isNotEmpty()) out += "> **$from**"
    if (code != null) {
        // A fence longer than any in it.
        val fence = "`".repeat(maxOf(3, 1 + (Regex("`+").findAll(lines.joinToString("\n")).maxOfOrNull { it.value.length } ?: 0)))
        out += "> $fence${code.trim()}"
        lines.mapTo(out) { "> $it" }
        out += "> $fence"
    } else {
        if (from.isNotEmpty()) out += ">"
        lines.mapTo(out) { if (it.isBlank()) ">" else "> $it" }
    }
    // What is said to this one stands under it, before the next.
    quote.optString("remark").trim().takeIf { it.isNotEmpty() }?.let { out += ""; out += it }
    return out.joinToString("\n")
}
