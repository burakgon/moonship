package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.sent
import org.json.JSONException
import org.json.JSONObject

/** A commit's message, or an amended one's, while it is written. */
@Stable
internal class CommitWords {
    val field = TextFieldState()

    /** What the computer proposed, or the last commit's own message. */
    var proposed by mutableStateOf("")
        private set
    val text: String get() = this.field.text.toString()

    /** Someone wrote in it: it is kept until it is used. */
    val written: Boolean get() = text.let { it != proposed && it.isNotBlank() }

    /** [words] stand in the field until someone writes over them. */
    fun propose(words: String) = put(words, words)

    fun put(text: String, proposed: String) {
        this.proposed = proposed
        field.setTextAndPlaceCursorAtEnd(text)
    }

    /** What the field opens with: words proposed are chosen whole, and typing takes their place; one's own go on at their end. */
    fun choose() {
        val from = if (written) field.text.length else 0
        field.edit { selection = TextRange(from, length) }
    }

    /** [words] went: what was written on since is all that stays, as in another window. */
    fun sent(words: String) {
        field.sent(words)
        proposed = ""
    }

    fun json(): JSONObject? = if (written) JSONObject().put("text", text).put("proposed", proposed) else null
}

/** What was written anew of a pull request before it is opened; the rest stays as the computer proposes it. */
internal data class RequestWords(val title: String? = null, val text: String? = null, val draft: Boolean? = null) {
    fun json(): JSONObject = JSONObject().putOpt("title", title).putOpt("text", text).putOpt("draft", draft)

    companion object {
        fun of(json: JSONObject) = RequestWords(json.opt("title") as? String, json.opt("text") as? String, json.opt("draft") as? Boolean)
    }
}

/** What is written in one workspace's Changes, until it is sent. The pages of every window write in the same words. */
@Stable
internal class WorkWords {
    /** The next commit's message, and the last one's where it is amended. */
    val message = CommitWords()
    val amended = CommitWords()

    /** One message to several repositories, written on their row. */
    val together = CommitWords()

    /** Of pull requests that are not opened yet, by their branch. */
    val requests = mutableStateMapOf<String, RequestWords>()

    /** As this phone keeps them, also over an update of the app: what is added to them later may be missing. None where nobody wrote. */
    fun json(): JSONObject? {
        val asked = JSONObject()
        for ((branch, words) in requests) asked.put(branch, words.json())
        return JSONObject().putOpt("message", message.json()).putOpt("amended", amended.json()).putOpt("together", together.json()).putOpt("requests", asked.takeIf { it.length() > 0 })
            .takeIf { it.length() > 0 }
    }

    fun read(json: JSONObject) {
        for ((name, words) in listOf("message" to message, "amended" to amended, "together" to together))
            json.optJSONObject(name)?.let { words.put(it.optString("text"), it.optString("proposed")) }
        json.optJSONObject("requests")?.let { asked -> for (branch in asked.keys()) asked.optJSONObject(branch)?.let { requests[branch] = RequestWords.of(it) } }
    }
}

/** Keeps those words on this phone: the system ends an app that is not in front without asking. They go once they were sent or thrown
 * away, with a workspace that is deleted here, and with its computer. A list that lacks their workspace takes none of them: its disk may
 * be away for a while, or its project is added again later. */
internal class WorkShelf(private val store: ChatStore, private val now: () -> Long = System::currentTimeMillis) {
    /** The words of one workspace, by its computer and by the id it has there. */
    private class Place(var name: String, val words: WorkWords) {
        /** The workspace's folder, where nobody deletes it with Moonship. */
        var stays: String? = null
        /** The words as they were told last, and as they lie in the store; none while nothing is written. */
        var said = ""
        var kept: String? = null
        var written = 0L
    }
    private val places = ArrayList<Place>()

    init {
        for (name in store.names("")) {
            val kept = store[name].orEmpty()
            try {
                val json = JSONObject(kept)
                val words = json.getJSONObject("words")
                places += Place(name, WorkWords().apply { read(words) }).apply {
                    stays = json.opt("stays") as? String
                    said = this.words.json()?.toString().orEmpty()
                    written = json.optLong("written")
                    this.kept = kept
                }
            } catch (_: JSONException) {
                // Of no use to anyone, and no page can empty it.
                store[name] = null
            }
        }
    }

    /** The words of [workspace] of a [computer], whose list has [all] now. */
    fun words(computer: String, workspace: WorkspaceInfo, all: List<WorkspaceInfo>): WorkWords {
        val name = "$computer.${workspace.id}"
        // The folder of a project's own work stays where the project is taken off the list. Once it is added again it has another id there,
        // and its words are found by that folder.
        val stays = workspace.folder.takeIf { workspace.hasGit && !workspace.deletable }
        val known = places.firstOrNull { it.name == name }
        val left = if (known != null || stays == null) null else {
            val there = all.mapTo(HashSet()) { "$computer.${it.id}" }
            places.lastOrNull { it.stays == stays && it.name.startsWith("$computer.") && it.name !in there }
        }
        val place = known ?: left ?: Place(name, WorkWords()).also(places::add)
        if (place.name != name || place.stays != stays) {
            if (place.kept != null) store[place.name] = null
            place.kept = null
            place.name = name
            place.stays = stays
            seal(place)
        }
        return place.words
    }

    /** Keeps [words] as they are now; those of a place that was forgotten are nobody's any more. */
    fun keep(words: WorkWords) {
        val place = places.firstOrNull { it.words === words } ?: return
        val said = words.json()?.toString().orEmpty()
        if (said == place.said) return
        place.said = said
        place.written = now()
        seal(place)
        makeRoom(place)
    }

    private fun seal(place: Place) {
        val text = if (place.said.isEmpty()) null else
            JSONObject().put("words", JSONObject(place.said)).putOpt("stays", place.stays).put("written", place.written).toString()
        // Nobody types as much in one place. A paste that is larger is not kept, and what was kept there before it stays.
        if (text != null && text.length > LIMIT || text == place.kept) return
        place.kept = text
        store[place.name] = text
    }

    /** For more than anyone writes, the place that was written in longest ago goes; the one that is being written in stays, also where the
     * clock was put back. */
    private fun makeRoom(writing: Place) {
        while (true) {
            val kept = places.filter { it.kept != null }
            if (kept.size <= MOST && kept.sumOf { it.kept?.length ?: 0 } <= ROOM) return
            val oldest = kept.filter { it !== writing }.minByOrNull { it.written } ?: return
            // A page that still shows it goes on, and is kept with its next word.
            oldest.said = ""
            oldest.kept = null
            store[oldest.name] = null
        }
    }

    /** Whether something was written on [workspace] and not sent. */
    fun holds(computer: String, workspace: String) = places.any { it.name == "$computer.$workspace" && it.kept != null }

    /** The workspace was deleted here: what was written on it goes with it. */
    fun forget(computer: String, workspace: String) = drop { it == "$computer.$workspace" }

    /** The computer was removed: what was written on it goes with it. */
    fun forget(computer: String) = drop { it.startsWith("$computer.") }

    private fun drop(gone: (String) -> Boolean) = places.removeAll { place ->
        gone(place.name).also { if (it && place.kept != null) store[place.name] = null }
    }

    companion object {
        private const val LIMIT = 256 * 1024
        private const val MOST = 200
        private const val ROOM = 2 * 1024 * 1024
        private var shared: WorkShelf? = null

        /** The one of the app: every window of it writes in the same words. */
        fun of(context: Context): WorkShelf = shared ?: WorkShelf(WorkPreferences(context.applicationContext)).also { shared = it }
    }
}

/** The app's own preferences: the phone has written them out by the time the app is away from the screen. */
private class WorkPreferences(context: Context) : ChatStore {
    private val file = context.getSharedPreferences("work", Context.MODE_PRIVATE)
    override fun get(name: String): String? = file.getString(name, null)
    override fun set(name: String, value: String?) = file.edit { if (value.isNullOrEmpty()) remove(name) else putString(name, value) }
    override fun names(prefix: String) = file.all.keys.filter { it.startsWith(prefix) }
}
