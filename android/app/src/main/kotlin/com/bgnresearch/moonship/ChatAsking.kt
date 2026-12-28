package com.bgnresearch.moonship

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ChatChange
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** What a press on an approval's Allow does: only what was read to its end is allowed. */
internal enum class AllowPress {
    /** Asks for the rest of what came cut. */
    Fetch,
    /** Brings the end into view. */
    Show,
    Send
}

/** What the agent asks at a chat's foot and how it is answered from here, and which words of the field are for it. Those begun in the
 * empty field under a card are its answer, and no other's, and so are the files beside them where it takes any. Those begun before it came, put
 * in the field otherwise, or with a file it does not take or a quote beside them are a message of their own, which waits.
 *
 * It goes on while nobody looks at the chat: a question that goes meanwhile leaves in the field what was written for it. */
@Stable
internal class ChatAsking(private val line: ChatLine, private val keep: ChatKeep, private val writing: ChatWriting, private val scope: CoroutineScope,
    /** What is said of an answer that did not go for no reason the chat gave. */
    private val unsent: () -> String,
    private val clock: () -> Long) {
    private val keeper = QuestionKeeper(keep, clock)
    private val field = object : AnswerField {
        override var text by writing::sharedText
        override var files by writing::sharedFiles
        override var note by writing::note
    }

    init {
        writing.late = ::late
        writing.takesKey = ::takesKey
    }

    /** The person answers here. */
    var onAnswer: () -> Unit = {}

    // Talking instead of typing.

    /** What the person says into the field, while they do. */
    var talk: Talk? = null
    /** What is being said is for the card in front. */
    val heard: Boolean get() = talk?.busy == true && writing.speaksFor(taking?.key)
    /** A choice was pressed that ended what was being said: what still comes of that was said before it, and does not undo it. */
    private var pressed = false

    /** Somebody begins to talk into the field: what is told of it from then on ([ChatWriting.speaks]). */
    fun speaks(): (String) -> Unit {
        pressed = false
        return writing.speaks()
    }

    /** What is being said is part of what [send] says: that is done once the last words are there. Those for the card in front go only while that is asked still: nobody said them to
     * whatever stands there by then, and they stay in the field. Says whether anybody talks. */
    fun waits(send: () -> Unit): Boolean {
        val talk = talk?.takeIf { it.busy } ?: return false
        val seen = turn.takeIf { heard }
        talk.finish { if (seen == null || seen == turn) send() }
        return true
    }

    /** What a press on the card in front does to it ([act]) is done with all that is being said for it. A message that is being said goes on meanwhile. */
    private fun afterWords(act: () -> Unit) { if (!heard || !waits(act)) act() }

    /** The card in sight: the oldest that asks now, else the question that stays a moment longer. */
    var card by mutableStateOf<ChatAsk?>(null)
        private set
    /** Goes up as another card comes, or the next question of the same one: not where a question goes on under another id. */
    var turn by mutableIntStateOf(0)
        private set
    private var shown: String? = null
    private var cameAt = Long.MIN_VALUE / 2
    /** For how long it has stood there. */
    val stood: Long get() = clock() - cameAt
    private var openedAt = Long.MIN_VALUE / 2
    /** It opens where only its title stood: now its answers are where that was pressed. */
    fun opens() { openedAt = clock() }
    /** Whether a press now is for what is in sight: a finger that was on its way as it came or opened was for what stood there before. */
    val takesPress: Boolean get() = !tooSoon(minOf(stood, clock() - openedAt))

    // An approval is read before it is allowed.

    private var whole by mutableStateOf<JSONObject?>(null)
    private var read by mutableStateOf<JSONObject?>(null)
    private var fetching: Job? = null
    /** The rest of what the approval in sight asks did not come. */
    var missed by mutableStateOf(false)
        private set
    /** Not all of it is here yet: past 64 KB it comes cut. What is still cut in the whole of it was cut at 4 MB. */
    val cut: Boolean get() = card.let { it is ChatAsk.Allow && it.item.json.optBoolean("cut") && it.item.json !== whole }

    /** Asks for all of what the approval in sight asks. */
    fun fetch() {
        val id = card?.item?.id ?: return
        if (fetching?.isActive == true) return
        missed = false
        fetching = scope.launch {
            val given = try { line.whole(id).json } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { null }
            whole = given
            missed = given == null
        }
    }

    /** The end of [card] was in view. What comes in its place under the same id, as the whole of one that was cut, is read anew. */
    fun saw(card: ChatItem) { read = card.json }

    /** What a press on Allow does now, where there is more to read than its title ([body]). */
    fun press(body: Boolean): AllowPress = when {
        cut -> AllowPress.Fetch
        body && card?.item?.json !== read -> AllowPress.Show
        else -> AllowPress.Send
    }

    /** Why an answer did not go, in the chat's words, by the card that still waits for one. */
    val notTaken = mutableStateMapOf<String, String>()
    /** Who was first, by a card that was answered meanwhile. */
    val answeredFirst = mutableStateMapOf<String, String>()
    /** The cards whose answer is on its way: a second press on one is not told that the first was quicker. */
    val answering = mutableStateSetOf<String>().apply { addAll(writing.cardsAway) }
    private val giving = HashMap<String, Job>()
    private var checking: Job? = null
    /** The notes on the lines of its plans: they go with the answer to the card that asks about one. */
    val plans = ChatPlans(line, keep, writing, scope, { it in answering }, clock)

    /** What a choice would look like, while that is looked at. */
    var looks by mutableStateOf<ChatPreview.Look?>(null)

    // Several questions, and one that is out of the way.

    /** The question the person folded to a line by its arrow: the field is for a message meanwhile. Of this phone alone, and of no other question. */
    private var foldedCard by mutableStateOf<String?>(null)
    fun folds(card: ChatAsk?): Boolean = card is ChatAsk.Question && card.item.id == foldedCard

    /** Folds the question in sight, or opens it as it was left. The agent hears nothing of it. Words written for it are kept with it, and those that stand
     * in the field meanwhile are a message. */
    fun fold(folds: Boolean) {
        stays()
        val card = card as? ChatAsk.Question ?: return
        if (!folds) {
            foldedCard = null
            showOwn()
        } else if (foldedCard != card.item.id && card.item.id !in answering) afterWords {
            val now = this.card as ChatAsk.Question
            keeps(now)
            writing.apart()
            foldedCard = now.item.id
        }
    }

    /** The next question comes once the choice for this one was seen. */
    private var going: Job? = null
    /** Bumps with all that has the question in front stay there. */
    private var stays = 0
    /** When a choice was last made. */
    private var choseAt = Long.MIN_VALUE / 2

    /** Another choice pressed in that time is for the same question, and is seen as long. */
    private fun goesOn() {
        val seen = turn
        val stood = stays
        going = scope.launch {
            delay(SEEN)
            if (seen == turn) afterWords { if (stood == stays) gives() }
        }
    }

    private fun stays() {
        going?.cancel()
        stays++
    }

    /** To the question before, and to the one after. */
    fun back() = go(-1, by = true)
    fun forth() = go(1, by = true)

    /** To question [to] of the card in sight, or as many further as that says ([by]), with its choice or its own words as they were left. */
    fun go(to: Int, by: Boolean = false) {
        val card = card as? ChatAsk.Question ?: return
        val from = card.at(draft(card))
        val at = if (by) from + to else to
        if (at == from || at !in card.all.indices || card.item.id in answering) return
        stays()
        afterWords {
            val now = this.card as ChatAsk.Question
            keeps(now)
            keeper.update(now.item.id, draft(now).copy(at = at))
            turned()
            showOwn()
        }
    }

    /** The field's words and files that are the answer to the question in front are kept with it, and leave the field. */
    private fun keeps(card: ChatAsk.Question) {
        val own = writing.instead ?: return
        val draft = draft(card)
        val front = card.front(draft)
        val question = front.optString("id")
        if (!front.optBoolean("many") && !card.notes && !draft.chosen[question].isNullOrEmpty()) return
        // Before they leave the field.
        keeper.update(card.item.id, draft.with(question, own, writing.files.toList()))
        writing.given()
    }

    /** A [file] for the question that is kept by [key] came as another one was in front already: it is kept with its own. */
    private fun late(file: ChatFile, key: String): Boolean {
        val card = card as? ChatAsk.Question ?: return false
        val question = card.all.indices.firstOrNull { card.takes(it) == key }?.let { card.all[it].optString("id") } ?: return false
        if (card.item.id in answering) return false
        keeper.update(card.item.id, draft(card).with(question, "", listOf(file)))
        return true
    }

    /** The one choice of the question in front has been made, and what is written now stands beside it. */
    val notes: Boolean
        get() {
            val card = card as? ChatAsk.Question ?: return false
            val draft = draft(card)
            return card.notes && card.front(draft).let { !it.optBoolean("many") && !draft.chosen[it.optString("id")].isNullOrEmpty() }
        }

    /** The card that the words begun now are for. The answer to a question is all that was written for it: what is written while that is on its
     * way is no part of it any more. One that is folded to a line takes none: they are a message then. */
    val taking: Taking?
        get() {
            val card = card ?: return null
            if (folds(card)) return null
            val away = card.item.id in answering
            return when (card) {
                is ChatAsk.Allow -> card.takes(0)?.let { Taking(it, no = true, away) }
                is ChatAsk.Question -> card.takes(card.at(draft(card)))?.takeUnless { away }?.let { Taking(it, no = false, files = card.notes) }
                is ChatAsk.Form, is ChatAsk.Link, is ChatAsk.Secret -> null
            }
        }

    /** What was chosen and written for a question. */
    fun draft(card: ChatAsk.Question): QuestionDraft = keeper.draft(card.item.id)

    // What the chat tells.

    /** What it told, taken in in this order: what others wrote in the field stands there before the words of a question that went. */
    fun told(change: ChatChange) {
        if (change.draft) line.draft?.let(writing::heard)
        follow()
        plans.follow()
        if (change.ready) writing.ready()
        writing.follow()
    }

    /** Another conversation goes on here: its cards may be called as those of the one before, which asks nothing more. */
    fun anew() {
        end()
        writing.another()
    }

    /** Follows what the chat asks: the card in sight, and for what is kept the question among all that wait, also behind an approval; again
     * once a question that is no longer told has lingered. A chat that is not there again yet has not told all it asks. */
    private fun follow() {
        if (!line.ready) return
        val open = openAsks(line.state?.asks.orEmpty(), line.items)
        val asked = open.firstNotNullOfOrNull { askOf(it) as? ChatAsk.Question }
        val wait = keeper.told(asked?.item?.id, asked?.print, ::given, field)
        card = keyed(open) ?: askedCard(open, card, keeper.lingeringId())
        if (opened != null && open.none { it.id == opened }) opened = null
        formed(open.firstNotNullOfOrNull { askOf(it) as? ChatAsk.Form })
        turned()
        showOwn()
        checking?.cancel()
        checking = wait?.let { scope.launch { delay(it + 50); follow() } }
    }

    /** What [id] was answered with; none where it was not answered. In the agent's Terminal nobody tells with what. Files by the same name may be somebody else's: only those that went
     * from this phone are the ones it holds. */
    private fun given(id: String): GivenAnswer? = line.item(id)?.takeIf { it.state == "answered" }?.let { item ->
        val answer = item.json.optJSONObject("answer")
        val notes = answer?.optJSONObject("notes")
        val files = answer?.optJSONObject("files")?.takeIf { answer.optString("by") == writing.by }
        GivenAnswer(answer?.optJSONObject("answers").lists().mapValues { (question, all) -> all + listOfNotNull(notes?.opt(question) as? String) },
            files?.keys()?.asSequence()?.associateWith { question -> files.optJSONArray(question).objects().map { it.optString("name") } }.orEmpty())
    }

    private fun turned() {
        val now = when (val card = card) {
            is ChatAsk.Allow -> card.item.id
            is ChatAsk.Question -> "${keeper.turn} ${card.at(draft(card))}"
            is ChatAsk.Form, is ChatAsk.Link, is ChatAsk.Secret -> card.item.id
            null -> null
        }
        if (now == shown) return
        shown = now
        cameAt = clock()
        turn++
        fetching?.cancel()
        fetching = null
        missed = false
    }

    /** The connection is no more: whether a question that lingers is asked again shows once the chat is there again. */
    fun rest() {
        checking?.cancel()
        checking = null
        plans.rest()
    }

    /** The conversation is over, or this phone leaves it, and no question of it comes back. One's own words for it are in the field, also those
     * of an answer that nobody has heard of: it is given no more. */
    fun end() {
        rest()
        for ((id, one) in giving.toList()) {
            one.cancel()
            answering.remove(id)
        }
        giving.clear()
        keeper.end(field)
        keys.values.forEach(KeyFill::clear)
        keys.clear()
        plans.end()
        card = null
        turned()
    }

    // Its plan stopped it.

    /** The word to go on is on its way. Once the chat has it, its plan's stop is no more. */
    val goesOn: Boolean get() = writing.outbox.any { it.once == GO_ON && it.why == null }

    /** Tells the agent to go on now, once for each stop however often it is pressed. What did not go is said again. */
    fun goOnNow() {
        if (goesOn) return
        val unsaid = writing.outbox.firstOrNull { it.once == GO_ON }
        if (unsaid != null) return writing.retry(unsaid)
        writing.over(GO_ON)
        writing.say(GO_ON_WORDS, now = true, once = GO_ON)
    }

    // What the person gives.

    /** Says what stands in the field: [now], or after the turn. Now, words begun under a card are its answer; put in the queue they wait like
     * any other message. */
    fun send(now: Boolean) {
        val words = if (now) writing.instead else null
        when (val card = card.takeIf { words != null }) {
            is ChatAsk.Allow -> card.no?.let { answer(card.item, it.optString("id"), words) }
            is ChatAsk.Question -> finish(words = true)
            is ChatAsk.Form, is ChatAsk.Link, is ChatAsk.Secret, null -> writing.send(now)
        }
    }

    /** The no to an approval, by its [choice], with what was written or is being said for it as what to do instead. */
    fun deny(card: ChatItem, choice: String) {
        if (card.id !in answering) afterWords { answer(card, choice, writing.instead) }
    }

    /** The answer [choice] to an approval; [words] are the field's, begun under it, and go with its no. The notes on the plan it asks about go with any. [copy]: with the yes to a
     * folder, what of the files it lacks is to come along. */
    fun answer(card: ChatItem, choice: String, words: String? = null, copy: List<String> = emptyList()) {
        if (card.id in answering) return
        val told = plans.message(card, words) ?: return notTaken.set(card.id, ChatPlans.TOO_MUCH)
        writing.feels(Felt.Heard)
        answering.add(card.id)
        notTaken.remove(card.id)
        onAnswer()
        if (words != null) return writing.give(JSONObject().put("do", "answer").put("ask", card.id).put("choice", choice).put("words", told).putOpt("in", line.folder), card.id)
        scope.launch { answered(card.id, ask { line.answer(card.id, choice, told, copy) }, told) }
    }

    // What a server asks.

    /** The form that is asked, in sight or behind another card, as far as it is filled in here. */
    var form by mutableStateOf<FormFill?>(null)
        private set
    /** The one that is open to be filled in, by its card. */
    var fills by mutableStateOf<String?>(null)
    private var page by mutableStateOf(keep.page)
    /** The page that was opened from here, by its card: also after the app was ended while one signs in there. */
    var opened: String?
        get() = page
        set(value) {
            page = value
            keep.page = value
        }

    /** The same form asked again under another id goes on as it was left, and one that is over is kept no more. */
    private fun formed(card: ChatAsk.Form?) {
        val was = form
        if (card == null) {
            if (was != null) { form = null; fills = null }
            if (keep.form != null) keep.form = null
        } else if (was == null || was.ask.item.id != card.item.id) {
            form = FormFill(card, was?.json() ?: keep.form)
            if (fills != null) fills = card.item.id.takeIf { was?.ask?.print == card.print }
        }
    }

    fun keep(fill: FormFill) { if (fill === form) keep.form = fill.json() }

    /** [fill] goes as it stands. Where the chat refuses it, that says which field it was, and all is there still. */
    fun send(fill: FormFill) {
        val id = fill.ask.item.id
        if (id in answering) return
        writing.feels(Felt.Heard)
        answering.add(id)
        notTaken.remove(id)
        onAnswer()
        scope.launch {
            val why = ask { line.fill(id, fill.form()) }
            answering.remove(id)
            if (why != null) return@launch refuse(id, why)
            if (fills == id) fills = null
        }
    }

    // What only its computer is to know.

    /** What is typed on the cards that ask for keys, each by its card. It stands in memory alone, and goes with its card. */
    private val keys = HashMap<String, KeyFill>()
    fun keys(card: ChatAsk.Secret): KeyFill = keys.getOrPut(card.item.id) { KeyFill(card) }

    /** Of all that wait ([open]) the card of keys that somebody types on: it stays in front, so that no key ends anywhere else. What was typed on one that is asked no more is
     * let go, and that is said where it was not given from here. */
    private fun keyed(open: List<ChatItem>): ChatAsk? {
        for ((id, fill) in keys.toList()) if (open.none { it.id == id }) {
            keys.remove(id)
            if (fill.typed && id !in answering) writing.note = FieldNote.KeysGone
            fill.clear()
        }
        val now = card as? ChatAsk.Secret ?: return null
        return open.firstOrNull { it.id == now.item.id && keys[it.id]?.typed == true }?.let(::askOf)
    }

    /** A key that was [pasted] into the message while a card asks for one is for that card. Says whether it went there. */
    private fun takesKey(pasted: String): Boolean {
        val card = card as? ChatAsk.Secret ?: return false
        if (card.item.id in answering) return false
        val key = KeyForms.key(pasted) ?: return false
        val field = keys(card).takes(key.name) ?: return false
        keys(card).put(field, key.value)
        writing.note = FieldNote.KeyTaken
        return true
    }

    /** What was typed for [card] goes once. Taken, it is forgotten here; refused, it stands there still. */
    fun give(card: ChatAsk.Secret) {
        val id = card.item.id
        val fill = keys(card)
        if (id in answering || !fill.whole) return
        writing.feels(Felt.Heard)
        answering.add(id)
        notTaken.remove(id)
        onAnswer()
        val given = fill.given()
        scope.launch {
            val why = ask { line.give(id, given) }
            answering.remove(id)
            if (why != null) return@launch refuse(id, why)
            keys.remove(id)
            fill.clear()
        }
    }

    /** The chat answered to what was given for [card] with [words]: where it refused, those of the field are there again. */
    fun answered(card: String, why: String?, words: String) {
        answering.remove(card)
        if (why != null) refuse(card, why) else plans.went(words, card)
        plans.follow()
    }

    /** [choice] of the question in front is pressed. The only one of a question is its answer in place of words of one's own: those in the
     * field stay there. Where both can be given they stand beside it, and the same choice pressed again leaves them as the answer alone. Of several
     * questions the next comes once it was seen; on the last it waits for Answer, which sends them all. */
    fun choose(choice: String) {
        val card = card as? ChatAsk.Question ?: return
        if (card.item.id in answering) return
        writing.feels(Felt.Heard)
        stays()
        val draft = draft(card)
        val front = card.front(draft)
        val question = front.optString("id")
        val chosen = draft.chosen[question].orEmpty()
        val skipped = draft.skipped - question
        if (front.optBoolean("many")) keeper.update(card.item.id, draft.copy(chosen = draft.chosen + (question to if (choice in chosen) chosen - choice else chosen + choice), skipped = skipped))
        else if (card.notes && chosen == listOf(choice) && clock() - choseAt > TWICE && (writing.instead != null || !draft.own[question].isNullOrBlank() || !draft.files[question].isNullOrEmpty()))
            keeper.update(card.item.id, draft.copy(chosen = draft.chosen - question))
        else {
            choseAt = clock()
            // Where one can see what they would look like, each is looked at first; and who is saying something to it goes on saying that.
            val goes = !card.last(draft) && choicesOf(front).all { ChatPreview.of(it) == null } && !(card.notes && heard)
            if (heard && !card.notes) {
                pressed = true
                talk?.finish()
            }
            if (card.notes) keeper.update(card.item.id, draft.copy(chosen = draft.chosen + (question to listOf(choice)), skipped = skipped))
            else {
                leaves(draft.own[question])
                keeper.update(card.item.id, draft.copy(chosen = draft.chosen + (question to listOf(choice)), own = draft.own - question, skipped = skipped))
            }
            if (goes) goesOn()
        }
    }

    /** Words and files of one's own that the question in front holds are a message again, in the field. */
    fun takeBack() {
        val card = card as? ChatAsk.Question ?: return
        if (card.item.id in answering) return
        val draft = draft(card)
        val question = card.front(draft).optString("id")
        leaves(draft.own[question], draft.files[question].orEmpty())
        keeper.update(card.item.id, draft.without(question))
    }

    /** What the person has written after a choice, or said ([voice]), is the answer in its place, where there is only one and nothing goes beside it. */
    fun written(voice: Boolean = false) {
        if (voice && pressed) return
        stays()
        val card = card as? ChatAsk.Question ?: return
        if (card.notes) return
        val draft = draft(card)
        val front = card.front(draft)
        val question = front.optString("id")
        if (!front.optBoolean("many") && !draft.chosen[question].isNullOrEmpty() && writing.instead != null)
            keeper.update(card.item.id, draft.copy(chosen = draft.chosen - question))
    }

    /** Whether there is something to give for the question in front. */
    fun answers(card: ChatAsk.Question): Boolean {
        val draft = draft(card)
        return draft.answers(card.front(draft).optString("id")) || writing.instead != null || heard
    }

    /** The question in front is answered with its choice, or with what was written in the field for it; [skip] passes over it. Said from the
     * field ([words]) the words are the answer, whatever is chosen, unless they can stand beside that. Then the next comes that has none; once none is
     * left all are given. While the agent does not ask it, it takes no answer and keeps all. */
    fun finish(skip: Boolean = false, words: Boolean = false) {
        val card = (card as? ChatAsk.Question)?.takeIf { it.item.id !in answering } ?: return
        writing.feels(Felt.Heard)
        // Of what was said the person may have taken all away again.
        if (!heard) gives(skip, words) else afterWords { if (skip || answers(this.card as ChatAsk.Question)) gives(skip, words) }
    }

    private fun gives(skip: Boolean = false, words: Boolean = false) {
        val card = card as? ChatAsk.Question ?: return
        val id = card.item.id
        if (id in answering) return
        stays()
        var draft = draft(card)
        val at = card.at(draft)
        val next = card.left(draft)
        if (next == null && (keeper.lingers(id) || id !in line.state?.asks.orEmpty())) {
            notTaken[id] = QuestionKeeper.LINGERS
            return
        }
        val many = card.all[at].optBoolean("many")
        val question = card.all[at].optString("id")
        val own = writing.instead
        if (skip) {
            leaves(draft.own[question], draft.files[question].orEmpty())
            draft = draft.without(question).copy(chosen = draft.chosen - question, skipped = draft.skipped + question)
        } else if (own != null && (words || many || card.notes || draft.chosen[question].isNullOrEmpty())) {
            draft = draft.with(question, own, writing.files.toList()).copy(chosen = if (many || card.notes) draft.chosen else draft.chosen - question)
            // They are kept with the question before they leave the field.
            keeper.update(id, draft)
            writing.given()
        }
        if (next == null) {
            keeper.update(id, draft)
            return give(card, draft)
        }
        keeper.update(id, draft.copy(at = next))
        turned()
        // As it was left, where it was there before.
        showOwn()
    }

    private fun give(card: ChatAsk.Question, draft: QuestionDraft) {
        val id = card.item.id
        val beside = HashMap<String, String>()
        val answers = card.all.associate { one ->
            val question = one.optString("id")
            val chosen = draft.chosen[question].orEmpty()
            val own = draft.own[question]?.trim()?.ifEmpty { null }
            // Among several choices words are one more; to the only one they are what there is to say to it.
            val note = own != null && card.notes && chosen.isNotEmpty() && !one.optBoolean("many")
            if (note) beside[question] = own.orEmpty()
            question to chosen + listOfNotNull(own.takeUnless { note })
        }
        val key = UUID.randomUUID().toString()
        answering.add(id)
        notTaken.remove(id)
        onAnswer()
        keeper.sent(id)
        writing.sends(id)
        giving[id] = scope.launch {
            val why = ask {
                line.answer(id, answers, beside, draft.files.mapValues { (question, all) -> all.mapIndexed { at, file -> writing.upload("$key-$question-f$at", file) } })
            }
            giving.remove(id)
            answering.remove(id)
            if (why == null) {
                for (file in draft.allFiles) file.file.delete()
                writing.arrived(id)
                return@launch keeper.accepted(id)
            }
            keeper.unsent(id, draft, field)
            refuse(id, why)
            showOwn()
        }
    }

    /** Asks it of the chat; why it was not done, where it was not. */
    private suspend fun ask(request: suspend () -> Unit): String? =
        try { request(); null }
        catch (cancelled: CancellationException) { throw cancelled }
        catch (refusal: ChatRefusal) { refusal.words }
        catch (_: Exception) { unsent() }

    /** An answer did not count: a card that still stands says why, one that was answered meanwhile says who was first. */
    private fun refuse(card: String, why: String) {
        (if (line.item(card)?.state == "open") notTaken else answeredFirst)[card] = why
    }

    /** One's own words for the question in front, of an answer that did not count or from before the app ended, stand where they can be read and
     * changed: in the field, once nothing else is written there. */
    private fun showOwn() {
        val card = card as? ChatAsk.Question ?: return
        val takes = taking ?: return
        val draft = draft(card)
        val question = card.front(draft).optString("id")
        val words = draft.own[question]?.trim().orEmpty()
        val files = draft.files[question].orEmpty()
        if (words.isEmpty() && files.isEmpty() || !writing.clear || talk?.busy == true) return
        writing.again(words, takes.key, files)
        keeper.update(card.item.id, draft.without(question))
    }

    /** [words] and [files] that are no answer any more are a message of their own, after what stands in the field. */
    private fun leaves(words: String?, files: List<ChatFile> = emptyList()) {
        if (!words.isNullOrBlank()) field.text = joined(field.text, words.trim())
        if (files.isNotEmpty()) field.files = field.files + files
    }

    companion object {
        /** By this it is said once for each stop. */
        private const val GO_ON = "continue"
        /** What an agent is told that is to go on after its plan stopped it. By "continue" alone it takes the line about the limit for that of one model, and goes on with another or
         * without its sub-agents. */
        const val GO_ON_WORDS = "Continue where you left off. Retry with the same models you were using, including for subagents."
        /** How long a choice is seen before the next question comes. */
        private const val SEEN = 200L
        /** A choice pressed again sooner was pressed twice by one finger. */
        private const val TWICE = 500L
    }
}
