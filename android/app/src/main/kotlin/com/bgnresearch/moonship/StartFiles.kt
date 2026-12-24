package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.unknownThere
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
    val sought by remember(field) { derivedStateOf { if (field.selection.collapsed) sought(field.text.toString(), field.selection.start)?.takeIf { it.file } else null } }
    val of = now.files
    // Another place, tick or branch has other files.
    val named = remember(host, of) { ReadOnce<NamedFiles>(host.scope) }
    val link = host.connectionId.takeIf { host.interactive }
    val asks = sought != null
    // Anew for each "@": who is at work in the project makes files meanwhile.
    LaunchedEffect(named, link, asks) { if (asks && link != null && of != null) named.read(anew = true) { soon -> of.named(ProjectDirectory(host::request), soon) } }
    val here = sought ?: return null
    val files = named.value
    val rows = remember(files, here.word) { files?.mentioned(here.word).orEmpty().map { Suggestion(it, it.substringBeforeLast('/', "")) } }
    return Suggestions(here, rows, reads = named.reads, failed = named.failed && files == null)
}
