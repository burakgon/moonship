package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ProjectCatalog
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope

/** The repositories that the files of a Terminal's project go by: each of several, and the one that lies in a folder without Git. None where the Terminal's folder is
 * all there is. One whose folder is gone has no files. */
internal val Session.repositories: List<ProjectRepository>
    get() = host.projects.listing.workspace(id)?.repositories.orEmpty().filterNot { it.missing }

/** Those of them to go to from the folder [at], where Files opens: each but that one itself, as long as it is in one of them or in the workspace's own [folder]. */
internal fun List<ProjectRepository>.seenFrom(at: String, folder: String): List<ProjectRepository> =
    if ((map { it.folder } + folder).none { it.isNotEmpty() && at.under(it) != null }) emptyList() else filter { it.folder != at }

/** Says of a repository that it has changes, where its files are listed. */
@Composable
internal fun ChangesDot() {
    val words = t(R.string.changes_file_changed)
    Box(Modifier.size(7.dp.grown()).clip(CircleShape).background(ink.muted).semantics { contentDescription = words })
}

/** The one a file is of: where one lies in another, the inner of the two. */
internal fun List<ProjectRepository>.around(holds: (folder: String) -> Boolean): ProjectRepository? =
    filter { holds(it.folder) }.maxByOrNull { it.folder.length }

/** The one that a file is in which a chat names, with its path there: from the folder [from] its agent began in, whole, or under the computer's home.
 * None where it is in none of them. */
internal fun List<ProjectRepository>.holding(path: String, from: String): Pair<ProjectRepository, String>? {
    val file = ChatLink(path, null)
    val one = around { file.inside(it, from) != null } ?: return null
    return file.inside(one.folder, from)?.let { one to it }
}

/** Where a file opens that an answer names, with its path there: in the one of these it is in, else in the workspace's own [folder]. None where it is in
 * neither, and so in no project. */
internal fun List<ProjectRepository>.place(path: String, folder: String, from: String): Pair<ProjectRepository?, String>? =
    holding(path, from) ?: ChatLink(path, null).inside(folder, from)?.let { null to it }

/** By whose id a file is asked for from a Terminal of this workspace that is in the folder [at]: that of the [repository] it is in or, in none, the workspace's
 * own, where the computer takes those ([ids]). None while the Terminal is in that very folder: then it is one of the Terminal's files, as ever. */
internal fun WorkspaceInfo.asks(repository: ProjectRepository?, at: String, ids: Boolean): ProjectRepository? {
    val one = repository ?: if (ids && id.isNotEmpty()) ProjectRepository(id, project, ".", folder, root, branch) else null
    return one?.takeIf { it.folder != folder || it.folder != at }
}

internal fun Session.asks(repository: ProjectRepository?): ProjectRepository? =
    host.projects.listing.let { it.workspace(id)?.asks(repository, facts.folder, it.holdsRepositories) }

/** A file or a folder of the computer as the agent here finds it: "../server/src/lib.rs" from the repository that it works in, which can be another one than the
 * first. One that works in none of the project's folders is told the whole path. */
internal fun Session.near(whole: String): String =
    whole.near(host.chatShown(this)?.folder(this) ?: facts.folder, repositories.map { it.folder } + workspaceFolder)

/** This whole path as one finds it who is in the folder [at], where a project has these [folders]. */
internal fun String.near(at: String, folders: List<String>): String {
    fun around(path: String) = folders.filter { it.isNotEmpty() && path.under(it) != null }.maxByOrNull { it.length }
    if (at.isEmpty()) return this
    val root = around(this) ?: return under(at)?.ifEmpty { null } ?: this
    val home = around(at) ?: return this
    return listOf(wayTo(root, home), under(root).orEmpty()).filter { it.isNotEmpty() }.joinToString("/").ifEmpty { this }
}

/** This whole path from [folder] on: nothing for the folder itself, and none where it is not in it. */
private fun String.under(folder: String): String? =
    if (this == folder) "" else (folder.trimEnd('/') + "/").let { start -> if (startsWith(start)) drop(start.length) else null }

/** A [path] in it as it stands by itself: after its name where it is another one than the workspace's own. */
internal fun ProjectRepository?.named(path: String) = if (this == null || at == ".") path else "$name/$path"

/** Whether what is asked for by the id of this one is of the [workspace]: it is one of its repositories, or the workspace itself. */
internal fun ProjectRepository.isOf(workspace: WorkspaceInfo?) = workspace != null && (id == workspace.id || workspace.repositories.any { it.id == id })

/** Whether the files of this [repository] can be asked for from here still. */
internal fun Session.reaches(repository: ProjectRepository) =
    host.projects.listing.workspace(id)?.id == repository.id || repositories.any { it.id == repository.id }

/** This one where the Terminal [at] is elsewhere: then its files are asked for by its id. In its own folder they are the Terminal's files as ever, and one
 * that is being written there is found again. */
internal fun ProjectRepository.beyond(at: Session): ProjectRepository? = takeIf { it.folder != at.facts.folder }

/** Where files are listed, opened and saved: the folder a Terminal is in or, by its id and wherever the Terminal is, a repository of its project. */
internal class FilePlace(val folder: String, val repository: ProjectRepository? = null)

/** What the computer lists of a [place]. [name]: which of several repositories it is; none for the only one, and for a folder they lie in. [home]: the one a Terminal is in. */
internal class FilePart(val place: FilePlace, val name: String?, val catalog: ProjectCatalog, private val home: ProjectRepository? = null) {
    /** A path in it as it is shown and looked for among the files of all. */
    fun shown(path: String) = if (name == null) path else "$name/$path"

    /** The path in it that is [shown] so; none where it has no such file. */
    fun inside(shown: String): String? =
        (if (name == null) shown else shown.removePrefix("$name/").takeIf { it.length < shown.length })?.takeIf { it in catalog }

    /** Its paths as an agent finds them from the folder it began in: that can be another one's than the first, as after `cd ../server`. */
    val near: List<String> get() {
        val one = place.repository ?: return catalog.paths
        if (home == null || home.at == ".") return catalog.paths.map(one::path)
        val way = wayTo(one.folder, home.folder)
        return if (way.isEmpty()) catalog.paths else catalog.paths.map { "$way/$it" }
    }
}

/** The names of those of [all] whose files could not be listed: nothing is found in them. */
internal fun List<FilePart>.lack(all: List<ProjectRepository>): List<String> = all.map { it.name } - mapNotNull { it.name }.toSet()

/** Of how many repositories the files are listed at the same time. */
private const val AT_ONCE = 4

/** What [read] finds for each, in their order; what cannot be read is left out. */
internal suspend fun <A, B : Any> List<A>.readEach(read: suspend (A) -> B): List<B> = chunked(AT_ONCE).flatMap { some ->
    coroutineScope {
        some.map { one ->
            async {
                try {
                    read(one)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    null
                }
            }
        }.awaitAll().filterNotNull()
    }
}

/** [own], the files of the folder a Terminal is in, with those of [all] repositories of its project, in their order; what is in none of them comes last.
 * [list] asks the computer for those of one, and one that cannot be listed is left out. */
internal suspend fun filesOfAll(
    home: FilePlace, own: ProjectCatalog, all: List<ProjectRepository>, list: suspend (ProjectRepository) -> ProjectCatalog,
): List<FilePart> {
    val here = all.firstOrNull { it.folder == own.root }
    val others = all.filter { it !== here }.readEach { it to list(it) }
    // Its folder can be written in another way than the computer names it there, as over a link: then it is the one with the same root.
    val (same, rest) = others.partition { (_, files) -> files.root == own.root }
    val began = here ?: same.firstOrNull()?.first
    val parts = listOf(FilePart(home, began?.name, own)) + rest.map { (one, files) -> FilePart(FilePlace(one.folder, one), one.name, files, began) }
    val order = all.map { it.name }
    return parts.sortedBy { part -> order.indexOf(part.name).let { if (it < 0) order.size else it } }
}
