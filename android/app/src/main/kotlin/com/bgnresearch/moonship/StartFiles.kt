package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.unknownThere
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/* What "@" on the page of new work names: the project's files as the work will find them there, those of each of its repositories by the way to it from where the agent
 * starts. */

/** The files of one of these, by the id of a workspace or of one repository of it: as they are there now, or as they are on the branch the work starts from in it. */
internal data class StartFiles(
    val id: String,
    /** The way there, such as "../server"; "" where the agent starts in it. */
    val at: String = "",
    /** That branch by its key, */
    val key: String? = null,
    /** or by its name, where the key is still to be asked for. */
    val branch: String? = null,
) {
    fun path(inside: String) = if (at.isEmpty()) inside else "$at/$inside"
}

/** The files of all of them, as a field offers them. The first has to be read, and stands there as soon as it is ([soon]); the rest are named without another that cannot be.
 * A computer of before the question names none. */
internal suspend fun List<StartFiles>.named(there: ProjectDirectory, soon: (NamedFiles) -> Unit = {}): NamedFiles {
    suspend fun paths(of: StartFiles): List<String> {
        val key = of.key ?: of.branch?.let { there.bases(of.id).bases.named(it)?.key ?: throw LinkException(Failure.Invalid) }
        return there.files(of.id, key).map(of::path)
    }
    suspend fun named(paths: List<String>) = withContext(Dispatchers.Default) { NamedFiles.of(paths) }
    val own = try {
        paths(first())
    } catch (error: LinkException) {
        if (error.unknownThere) return named(emptyList())
        throw error
    }
    if (size == 1) return named(own)
    soon(named(own))
    return named(own + drop(1).readEach(::paths).flatten())
}

/** What the word at the caret may mean, read from the computer as it is asked for; none where it asks for no file. */
@Composable
internal fun startSuggestions(draft: StartDraft, now: StartNow, host: Computer): Suggestions? {
    val field = draft.field
    val of = now.files
    // Another place, tick or branch has other files.
    val named = remember(host, of) { ReadOnce<NamedFiles>(host.scope) }
    val others by remember(draft, host) { derivedStateOf { host.otherNames(own = null, root = draft.source?.root) } }
    val sought by remember(draft, named) {
        derivedStateOf {
            val (text, chosen) = field.text.toString() to field.selection
            if (!chosen.collapsed) null else sought(text, chosen.start) { words -> others.goOn(words) || named.value?.goOn(words) ?: named.reads }
                ?.takeIf { it.file && !draft.pieces.stands(text, chosen.start, it.from) }
        }
    }
    val link = host.connectionId.takeIf { host.interactive }
    val asks = sought != null
    // Anew for each "@": who is at work in the project makes files meanwhile.
    LaunchedEffect(named, link, asks) { if (asks && link != null && of != null) named.read(anew = true) { soon -> of.named(ProjectDirectory(host::request), soon) } }
    LaunchedEffect(host, link, asks) { if (asks) host.conversations.freshen() }
    KeepsNames(draft, named)
    val here = sought ?: return null
    val files = named.value
    val rows = remember(files, here.word, others) { named(files, here.word, emptyList(), others) }
    val reads = named.reads && files == null
    return Suggestions(here, if (reads) emptyList() else rows, reads, failed = named.failed && files == null && rows.isEmpty())
}

/** The names after "@" in [text], those in quotes too, without what ends a sentence behind one. */
internal fun namesIn(text: String): List<String> = NAMED.findAll(text).map { it.groupValues[1].ifEmpty { it.groupValues[2].trimEnd('.', ',', ';', ':', '!', '?', ')') } }.filter(String::isNotEmpty).distinct().toList()
private val NAMED = Regex("(?<!\\S)@(?:\"([^\"\n]+)\"|(\\S+))")

/** Those of [names] that are not in [folder]. [list]: what a folder has in it; null where that is not known, and then nothing is said of what would be there. */
internal suspend fun lost(names: List<String>, folder: String, list: suspend (String) -> Set<String>?): List<String> {
    val held = HashMap<String, Set<String>?>()
    return names.filter { name ->
        val path = "$folder/$name".trimEnd('/')
        val at = path.substringBeforeLast('/')
        val there = if (at in held) held[at] else list(at).also { held[at] = it }
        there != null && path.substringAfterLast('/') !in there
    }
}

/** The field's words name these files, as they were read last. */
@Composable
private fun KeepsNames(draft: StartDraft, files: ReadOnce<NamedFiles>) =
    LaunchedEffect(draft, files.value) { files.value?.let { draft.pieces.names = PieceNames(it, "", emptyMap(), emptyList(), draft.keys.tails.toMap()) } }

/** What a [folder] has in it: nothing where it is none. */
private suspend fun Computer.lies(folder: String): Set<String>? = try { files().list(folder).files.mapTo(HashSet()) { it.name } }
    catch (cancelled: CancellationException) { throw cancelled }
    catch (error: LinkException) { if (error.failure == Failure.NotFound) emptySet() else null }
    catch (_: Exception) { null }

/** The names after "@" in the words that were files of where the work was to go and are none where it goes now. What was never one there is no file's name, as a person's; and
 * of a repository that is still to come nobody knows. */
@Composable
internal fun startNamesGone(draft: StartDraft, view: StartView, host: Computer?): List<String> {
    val field = draft.field
    val names by remember(field) { derivedStateOf { if ('@' in field.text) namesIn(field.text.toString()) else emptyList() } }
    if (names.isEmpty()) return emptyList()
    val of = view.now.files
    val aim = view.aim
    // Of no project's folder nobody tells all that is in it: it is looked for these names alone.
    val folder = when (aim) { is StartAim.Folder -> aim.folder; is StartAim.Loose -> aim.folder ?: "."; else -> null }
    val link = host?.takeIf { it.interactive }?.connectionId
    val held by rememberUpdatedState(names)
    val scope = rememberCoroutineScope()
    val files = remember(host, of) { ReadOnce<NamedFiles>(scope) }
    LaunchedEffect(files, link) { if (link != null && of != null) files.read { soon -> of.named(ProjectDirectory(host::request), soon) } }
    KeepsNames(draft, files)
    var gone by remember(draft) { mutableStateOf(emptyList<String>()) }
    LaunchedEffect(files.value, aim, link, names) {
        val there = files.value
        gone = when {
            aim is StartAim.New -> held.filter { it in draft.names }
            folder != null -> held.filter { it in draft.names }.let { known -> if (known.isEmpty() || link == null) emptyList() else lost(known, folder) { host.lies(it) } }
            there == null -> emptyList()
            else -> {
                val here = withContext(Dispatchers.Default) { held.filterTo(HashSet()) { it in there } }
                draft.names += here
                if (files.reads) emptyList() else held.filter { it in draft.names && it !in here }
            }
        }
    }
    return gone
}
