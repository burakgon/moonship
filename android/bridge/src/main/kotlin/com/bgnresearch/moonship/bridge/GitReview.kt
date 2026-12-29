package com.bgnresearch.moonship.bridge

import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean

class ReviewRevision internal constructor(
    internal val client: GitReview,
    val key: String, val name: String, val detail: String, val short: String, val branch: Boolean,
    /** What one turn of a chat changed (0.29): the trees its checkpoints kept as it began and as it ended. */
    internal val trees: Pair<ByteArray, ByteArray>? = null,
) {
    val turn get() = trees != null
}

data class ReviewHistory(val branches: List<ReviewRevision>, val commits: List<ReviewRevision>)

@ConsistentCopyVisibility
data class Change internal constructor(
    val key: String, val path: String, val from: String?, val staged: Boolean, val status: Char,
) {
    val untracked get() = status == '?'
    val filename get() = path.substringAfterLast('/')
}

class Repository internal constructor(
    internal val client: GitReview, val root: String, val branch: String, val changes: List<Change>,
    val revision: ReviewRevision? = null,
) {
    val readOnly get() = revision != null
}

/** Authorization is a single use of exactly one reviewed, current patch. */
class ReviewedChange internal constructor(
    val repo: Repository, val file: Change, val text: String, internal val digest: ByteArray,
) {
    private val used = AtomicBoolean()
    val editable get() = !repo.readOnly && !used.get() && file.status != 'U' && text.isNotEmpty()

    internal fun take(client: GitReview) {
        verify(client === repo.client && editable && used.compareAndSet(false, true), Failure.Conflict)
    }
}

interface GitReview {
    val hasHistory: Boolean
    /** What one turn of a chat changed, between the two trees its checkpoints kept, as Git writes their ids (forty or
     * sixty-four hexadecimal digits, both alike); none where these are not such, or where this computer cannot read one. */
    fun turn(began: String, ended: String, name: String, short: String): ReviewRevision? = null
    /** A commit of this repository by the [key] its computer gave with it ([OwnCommit.reviewKey]); none where this is not one, or where
     * commits are not read. */
    fun commit(key: String, name: String): ReviewRevision? = null
    suspend fun list(revision: ReviewRevision? = null): Repository
    suspend fun history(): ReviewHistory
    suspend fun preview(repo: Repository, file: Change): ReviewedChange
    suspend fun apply(review: ReviewedChange)

    /** Whether a picture that changed can be asked for. */
    val hasPictures: Boolean get() = false
    /** The picture that [file] is, as it is [after] the change or was before it; none where that side has no file. A computer of before 0.54 tells it
     * of a saved workspace's file only, one of before 0.31 of none. */
    suspend fun picture(repo: Repository, file: Change, after: Boolean): ByteArray? = null
}

internal fun change(
    root: String, branch: String, path: String, from: String?, staged: Boolean, code: Int,
): Change {
    verify(path.split('/').all(String::validSegment) && (from == null || from.split('/').all(String::validSegment)))
    verify(code in 0..127 && code.toChar() in "?MADRCUT" && (!staged || code != '?'.code))
    val selector = Writer().apply {
        tag(1)
        string(root)
        string(branch)
        string(path)
        string(from.orEmpty())
        flag(staged)
        int(code)
    }.frame().sha256()
    return Change(selector.base64(), path, from, staged, code.toChar())
}

private fun Reader.row(root: String, branch: String): Change =
    change(root, branch, string(4096), string(4096).ifEmpty { null }, flag(), int())

internal fun patchDigest(root: String, staged: Boolean, text: String): ByteArray {
    val hash = MessageDigest.getInstance("SHA-256")
    hash.update(root.encodeToByteArray())
    hash.update(0)
    hash.update(if (staged) 1 else 0)
    return hash.digest(text.encodeToByteArray())
}

/** The most that a side of a picture has, as the computer sends it. */
private const val PICTURE_MOST = 4 * MIB

internal class CoreReview(private val project: Project) : GitReview {
    override val hasHistory = true

    override fun turn(began: String, ended: String, name: String, short: String): ReviewRevision? {
        fun raw(hex: String) = hex.takeIf { it.length == 40 || it.length == 64 }?.takeIf { it.hexId() }
            ?.chunked(2)?.map { it.toInt(16).toByte() }?.toByteArray()
        val from = raw(began) ?: return null
        val to = raw(ended)?.takeIf { it.size == from.size } ?: return null
        // A key of its own, so that notes on a turn's files stay with that turn.
        val key = "turn $began $ended".encodeToByteArray().sha256().base64()
        return ReviewRevision(this, key, name, "", short, false, from to to)
    }

    override fun commit(key: String, name: String): ReviewRevision? =
        if (runCatching { key.fromBase64().size }.getOrNull() == 32) ReviewRevision(this, key, name, "", "", false) else null

    private fun Writer.source(revision: ReviewRevision?) {
        if (revision != null) {
            verify(revision.client === this@CoreReview, Failure.Conflict)
            val trees = revision.trees
            if (trees != null) {
                // The Core's `Source::Turn` (0.29): a computer before it refuses the call.
                blob(byteArrayOf(3))
                blob(trees.first)
                blob(trees.second)
            } else {
                blob(byteArrayOf(2))
                blob(revision.key.fromBase64())
            }
        }
    }

    override suspend fun list(revision: ReviewRevision?) =
        project.call(45, command = { source(revision) }) { type ->
            verify(type == 1)
            val root = absolute(65_536)
            val branch = string(8_192)
            val keys = mutableSetOf<String>()
            val changes = List(count(10_000, 17)) {
                row(root, branch).also { verify(keys.add(it.key)) }
            }
            Repository(this@CoreReview, root, branch, changes, revision)
        }

    override suspend fun history() = project.call(45, command = { blob(byteArrayOf(1)) }) { type ->
        verify(type == 4)
        val keys = mutableSetOf<String>()
        fun rows(branch: Boolean, limit: Int) = List(count(limit, 48)) {
            val key = reviewKey()
            val name = string(2048)
            val detail = string(1280)
            val short = string(9)
            verify(keys.add(key) && short.length == 9 && short.hexId())
            ReviewRevision(this@CoreReview, key, name, detail, short, branch)
        }
        ReviewHistory(rows(true, 200), rows(false, 100))
    }

    override suspend fun preview(repo: Repository, file: Change): ReviewedChange {
        verify(repo.client === this && repo.changes.any { it === file }, Failure.Conflict)
        return project.call(45, command = {
            source(repo.revision)
            blob(file.key.fromBase64())
        }) { type ->
            verify(type == 2)
            verify(file == row(repo.root, repo.branch))
            val text = string(2 * MIB)
            val digest = blob(32)
            verify(text.startsWith("diff --git ") && digest.contentEquals(patchDigest(repo.root, file.staged, text)))
            ReviewedChange(repo, file, text, digest)
        }
    }

    override val hasPictures = true

    override suspend fun picture(repo: Repository, file: Change, after: Boolean): ByteArray? {
        verify(repo.client === this && repo.changes.any { it === file }, Failure.Conflict)
        return project.call(45, command = {
            source(repo.revision)
            blob(file.key.fromBase64())
            blob(byteArrayOf('P'.code.toByte(), if (after) 1 else 0))
        }) { type ->
            verify(type == 5)
            blob(PICTURE_MOST).takeIf { it.isNotEmpty() }
        }
    }

    override suspend fun apply(review: ReviewedChange) {
        review.take(this)
        project.call(45, changing = true, command = {
            blob(review.file.key.fromBase64())
            blob(review.digest)
        }) { type -> verify(type == 3) }
    }
}
