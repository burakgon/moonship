package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Git on a standalone SSH account without a Moonship helper. Only the exact
 * patch that was shown can reach the index. File names are always arguments. */
class ShellReview(
    private val folder: String,
    private val run: suspend (command: String, input: ByteArray, limit: Int) -> ByteArray,
) : GitReview {
    override val hasHistory = false

    private suspend fun execute(
        root: String, args: List<String>, input: ByteArray = byteArrayOf(), untracked: String? = null,
    ): ByteArray {
        verify(root.isNotEmpty() && '\u0000' !in root && root.encodeToByteArray().size <= 65_536)
        val argv = listOf(
            "env", "-i", "PATH=/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin", "LC_ALL=C",
            "GIT_TERMINAL_PROMPT=0", "GIT_NO_LAZY_FETCH=1", "GIT_CONFIG_NOSYSTEM=1",
            "GIT_CONFIG_GLOBAL=/dev/null", "git", "--no-pager", "--no-optional-locks", "--literal-pathspecs",
            "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "color.ui=false",
            "-c", "core.quotePath=true", "-C", root,
        ) + args
        val command = argv.joinToString(" ", transform = Shell::quote)
        val script = if (untracked == null) "exec $command" else {
            val full = Shell.quote(root.child(untracked))
            "test -f $full && test ! -L $full && test \"$(wc -c < $full)\" -le 2097152 || exit 3\n" +
                "$command\nresult=$?\ntest \"\$result\" = 1 || test \"\$result\" = 0"
        }
        return run("exec /bin/sh -c " + Shell.quote(script), input, 2 * MIB)
    }

    private fun decode(bytes: ByteArray): String = validated { bytes.decodeToString(throwOnInvalidSequence = true) }

    override suspend fun history(): ReviewHistory = throw LinkException(Failure.Unsupported)

    override suspend fun list(revision: ReviewRevision?): Repository {
        verify(revision == null, Failure.Unsupported)
        val root = try {
            decode(execute(folder.ifEmpty { "." }, listOf("rev-parse", "--show-toplevel"))).removeSuffix("\n")
        } catch (e: LinkException) {
            if (e.failure == Failure.Remote) throw ProjectException(ProjectIssue.NotRepo)
            throw e
        }
        verify(root.startsWith('/') && '\u0000' !in root)
        val bytes = execute(root, listOf("status", "--porcelain=v1", "-bz", "--untracked-files=all", "--renames",
            "--ignore-submodules=all"))
        return withContext(Dispatchers.Default) { parse(root, bytes) }
    }

    internal fun parse(root: String, bytes: ByteArray): Repository {
        val records = decode(bytes).split('\u0000', limit = 20_004)
        verify(records.size in 2..20_002 && records.last().isEmpty() && records.first().startsWith("## "))
        val branch = records.first().drop(3).removePrefix("No commits yet on ").removePrefix("Initial commit on ")
            .substringBefore("...")
        val changes = mutableListOf<Change>()
        val keys = mutableSetOf<String>()
        var index = 1
        while (index < records.lastIndex) {
            val row = records[index++]
            verify(row.length >= 4 && row[2] == ' ')
            val x = row[0]
            val y = row[1]
            val path = row.drop(3)
            val from = if (x in "RC" || y in "RC") records[index++] else null
            verify(path.toByteArray().size <= 4096 && (from?.toByteArray()?.size ?: 0) <= 4096)
            val conflict = x == 'U' || y == 'U' || x == y && x in "AD"
            for (staged in listOf(false, true)) {
                val code = if (conflict) 'U' else if (staged) x else y
                if (code == ' ' || staged && (conflict || code == '?')) continue
                val file = change(root, branch, path, from?.takeIf { code in "RC" }, staged, code.code)
                verify(keys.add(file.key) && changes.size < 10_000)
                changes.add(file)
            }
        }
        return Repository(this, root, branch, changes.sortedBy { it.staged })
    }

    override suspend fun preview(repo: Repository, file: Change): ReviewedChange {
        verify(repo.client === this && repo.changes.any { it === file }, Failure.Conflict)
        if (file.status == 'U') throw ProjectException(ProjectIssue.MergeConflict)
        val args = buildList {
            addAll(listOf(
                "diff", "--full-index", "--no-ext-diff", "--no-textconv", "--no-color", "--src-prefix=a/",
                "--dst-prefix=b/", "--unified=3", "--no-color-moved", "--no-relative", "--submodule=short",
                "--ignore-submodules=all",
            ))
            if (file.staged) add("--cached")
            if (file.untracked) addAll(listOf("--no-index", "--", "/dev/null"))
            else {
                addAll(listOf("--find-renames", "--"))
                file.from?.let(::add)
            }
            add(file.path)
        }
        val bytes = execute(repo.root, args, untracked = file.path.takeIf { file.untracked })
        return withContext(Dispatchers.Default) {
            val text = decode(bytes)
            val lines = text.lineSequence()
            if (text.isEmpty()) throw ProjectException(ProjectIssue.Stale)
            if (!text.startsWith("diff --git ") || lines.count { it.startsWith("diff --git ") } != 1 ||
                lines.any { it.startsWith("Binary files ") || it.startsWith("GIT binary patch") }
            ) throw ProjectException(ProjectIssue.Unsupported)
            ReviewedChange(repo, file, text, patchDigest(repo.root, file.staged, text))
        }
    }

    override suspend fun apply(review: ReviewedChange) {
        review.take(this)
        val repo = list()
        val file = repo.changes.firstOrNull { it == review.file } ?: throw ProjectException(ProjectIssue.Stale)
        val latest = preview(repo, file)
        if (review.text != latest.text || !review.digest.contentEquals(latest.digest)) throw ProjectException(ProjectIssue.Stale)
        val args = buildList {
            addAll(listOf("apply", "--cached", "--whitespace=nowarn"))
            if (file.staged) add("--reverse")
            add("-")
        }
        try {
            execute(repo.root, args, review.text.encodeToByteArray())
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            if ((error as? LinkException)?.failure == Failure.Remote) throw ProjectException(ProjectIssue.UpdateFailed)
            throw ProjectException(ProjectIssue.Unconfirmed)
        }
    }
}
