package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.runtime.derivedStateOf
import androidx.core.content.edit
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.terminal.TerminalCursor

/** Only non-secret preferences. All connection and draft data lives in Vault. */
class Preferences(context: Context) {
    internal val file = context.getSharedPreferences("appearance", Context.MODE_PRIVATE)

    var theme by mutableStateOf(file.getString("theme", "system") ?: "system")
        private set
    var fontSize by mutableFloatStateOf(file.getFloat("size", 13f).coerceIn(8f, 30f))
        private set
    // Settings that left in 0.17 keep their defaults; values saved by older versions are ignored.
    val lineSpacing = 1.18f
    val cursor = TerminalCursor.UNDERLINE
    val bright = true
    val contrast = true
    val blink = false
    // Follows the system's "remove animations" as well as an earlier choice here.
    // The system's "remove animations" decides.
    val reduceMotion = android.provider.Settings.Global.getFloat(context.contentResolver,
        android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    var haptics by mutableStateOf(file.getBoolean("haptics", true))
        private set
    var keepKeyboard by mutableStateOf(file.getBoolean("keepKeyboard", true))
        private set
    internal var keyLayout by mutableStateOf(KeyLayout.decode(file.getString("keyLayout.v1", null)))
        private set
    var locked by mutableStateOf(file.getBoolean("lock", false))
        private set
    var alerts by mutableStateOf(file.getBoolean("alerts", false))
        private set
    /** Agents are heard while the app is closed too, over a connection that a service holds ([Lookouts]). */
    var alertsClosed by mutableStateOf(file.getBoolean("alertsClosed", false))
        private set
    /** An agent at work stands among the system's notifications while the app is out of sight. */
    var agentsAtWork by mutableStateOf(file.getBoolean("agentsAtWork", false))
        private set
    /** A light tick while an answer is written. */
    var writeTick by mutableStateOf(file.getBoolean("writeTick", false))
        private set
    /** Who hears what is said instead of typed ([Ears]); "" where nobody was chosen: the phone itself then, where it has the language. */
    internal var talkEar by mutableStateOf(file.getString("talkEar", null).orEmpty())
        private set
    /** The language that is talked in, as a tag; "" for the app's own. */
    internal var talkLanguage by mutableStateOf(file.getString("talkLanguage", null).orEmpty())
        private set

    /** The computers that a person took off this phone, or whose offer they put away, by their installation: no line offers one of these again. */
    internal var passed by mutableStateOf(file.getStringSet("passed", null).orEmpty().toSet())
        private set

    internal var unreadRelease by mutableStateOf(file.getInt("readRelease", 0) < BuildConfig.VERSION_CODE)
        private set
    /** How much of an agent's work a chat shows (0.29, as the window's "Chats show"): everything, hide (what worked folds
     * into one line), messages (only what was said) or last-answers (of each turn what it said last). One choice for every chat on this phone, which begins with what is
     * short: a phone is not high. */
    var chatSteps by mutableStateOf(file.getString("chatSteps", null).takeIf { it in CHAT_STEPS } ?: "hide")
        private set
    /** The kinds of rows that none of them shows ([RowKind]), as they are kept. */
    internal var chatHides by mutableStateOf(file.getString("chatHides", null).orEmpty())
        private set
    /** Both of these: how much of the work a chat shows. */
    internal val shows: Shows by derivedStateOf { Shows(chatSteps, RowKind.all(chatHides)) }
    /** Where a chat opens that nobody read in shortly before: at its end, or at what was said last ("said"), with the answer to that under it. */
    internal var chatOpens by mutableStateOf(file.getString("chatOpens", null).takeIf { it in CHAT_OPENS } ?: "end")
        private set
    /** How the words of a chat stand: their size, the lines, code. One choice for every chat on this phone. */
    internal var chatReading by mutableStateOf(ChatReading.of(file.getString("chatReading", null)))
        private set
    /** The corner in which the page of an agent's browser stands small over a chat. */
    internal var littleCorner by mutableStateOf(LittleCorner.of(file.getString("littleCorner", null)))
        private set
    /** Whether the list of what an agent does stands open over the field: in every chat, until somebody folds it in one. */
    internal var todosOpen by mutableStateOf(file.getBoolean("todosOpen", false))
        private set
    /** What the list shows (0.29): all, needs (agents that ask or failed), working, today; and whether Done rows hide. */
    var listFilter by mutableStateOf(file.getString("listFilter", "all").takeIf { it in LIST_FILTERS } ?: "all")
        private set
    var hideDone by mutableStateOf(file.getBoolean("hideDone", false))
        private set
    /** The list leaves out workspaces where no agent is. */
    var hideEmpty by mutableStateOf(file.getBoolean("hideEmpty", false))
        private set

    internal fun talk(ear: String = talkEar, language: String = talkLanguage) {
        talkEar = ear
        talkLanguage = language
        file.edit { putString("talkEar", ear).putString("talkLanguage", language) }
    }

    internal fun chatSteps(value: String) {
        if (value !in CHAT_STEPS) return
        chatSteps = value
        file.edit { putString("chatSteps", value) }
    }

    internal fun hides(kind: RowKind, hidden: Boolean) {
        chatHides = RowKind.kept(chatHides, kind, hidden)
        file.edit { putString("chatHides", chatHides) }
    }

    /** How fast an answer is read aloud. */
    internal var aloudRate by mutableFloatStateOf(file.getFloat("aloudRate", 1f).takeIf { it in AloudReading.RATES } ?: 1f)
        private set
    internal fun aloudRate(value: Float) {
        aloudRate = value
        file.edit { putFloat("aloudRate", value) }
    }

    internal fun chatReading(value: ChatReading) {
        chatReading = value
        file.edit { putString("chatReading", value.json()) }
    }

    internal fun chatOpens(value: String) {
        if (value !in CHAT_OPENS) return
        chatOpens = value
        file.edit { putString("chatOpens", value) }
    }

    internal fun littleCorner(value: LittleCorner) {
        littleCorner = value
        file.edit { putString("littleCorner", value.name) }
    }

    internal fun todosOpen(value: Boolean) {
        todosOpen = value
        file.edit { putBoolean("todosOpen", value) }
    }

    internal fun listFilter(value: String) {
        if (value !in LIST_FILTERS) return
        listFilter = value
        file.edit { putString("listFilter", value) }
    }

    internal fun hideEmpty(value: Boolean) {
        hideEmpty = value
        file.edit { putBoolean("hideEmpty", value) }
    }

    internal fun hideDone(value: Boolean) {
        hideDone = value
        file.edit { putBoolean("hideDone", value) }
    }

    /** [put] away, or wanted again. */
    internal fun pass(computers: Collection<String>, put: Boolean) {
        val next = if (put) passed + computers else passed - computers.toSet()
        if (next == passed) return
        passed = next
        file.edit { putStringSet("passed", next) }
    }

    internal companion object {
        val CHAT_STEPS = listOf("everything", "hide", "messages", "last-answers")
        val CHAT_OPENS = listOf("end", "said")
        val LIST_FILTERS = listOf("all", "needs", "working", "today", "archived")
    }

    internal fun markReleaseRead() {
        if (!unreadRelease) return
        file.edit { putInt("readRelease", BuildConfig.VERSION_CODE) }
        unreadRelease = false
    }

    internal fun keys(layout: KeyLayout) {
        keyLayout = layout.safe()
        file.edit { putString("keyLayout.v1", keyLayout.encode()) }
    }

    fun selectTheme(name: String) { theme = name; file.edit { putString("theme", name) } }
    fun size(value: Float) { fontSize = value.coerceIn(8f, 30f); file.edit { putFloat("size", fontSize) } }
    fun toggle(key: String, value: Boolean) {
        when (key) {
            "haptics" -> haptics = value
            "keepKeyboard" -> keepKeyboard = value
            "lock" -> locked = value
            "alerts" -> alerts = value
            "alertsClosed" -> alertsClosed = value
            "agentsAtWork" -> agentsAtWork = value
            "writeTick" -> writeTick = value
            // Kept here, and held by what sends them ([PushAlerts]).
            "alertsPushed" -> Unit
            else -> error("Unknown option")
        }
        file.edit { putBoolean(key, value) }
    }
}

fun Throwable.failure(): Failure = (this as? LinkException)?.failure ?: Failure.Invalid

/** Nothing came back at all. */
val Failure.silent get() = this == Failure.Timeout || this == Failure.Offline

fun Failure.message(): Int = when (this) {
    Failure.Invalid -> R.string.failure_invalid
    Failure.Incompatible -> R.string.failure_incompatible
    Failure.Offline -> R.string.failure_offline
    Failure.Ended -> R.string.failure_ended
    Failure.Timeout -> R.string.failure_timeout
    Failure.Overflow -> R.string.failure_overflow
    Failure.Denied -> R.string.failure_denied
    Failure.Identity, Failure.HostKey, Failure.Installation -> R.string.failure_identity
    Failure.Expired, Failure.Forgotten -> R.string.failure_forgotten
    Failure.Authentication -> R.string.failure_auth
    Failure.Keeper -> R.string.failure_keeper
    Failure.BadKey -> R.string.failure_key
    Failure.Proxy -> R.string.failure_proxy
    Failure.Channel -> R.string.failure_channel
    Failure.Unsupported -> R.string.failure_unsupported
    Failure.Remote -> R.string.failure_remote
    Failure.Conflict -> R.string.failure_conflict
    Failure.FileChanged -> R.string.failure_changed
    Failure.CannotRead -> R.string.failure_read
    Failure.CannotWrite -> R.string.failure_write
    Failure.NotFound -> R.string.failure_not_found
    Failure.Silent -> R.string.web_load_error
    Failure.Refused -> R.string.failure_refused
}
