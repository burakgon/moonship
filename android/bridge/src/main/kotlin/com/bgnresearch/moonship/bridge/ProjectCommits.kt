package com.bgnresearch.moonship.bridge

import java.io.IOException
import java.nio.charset.CharacterCodingException
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

enum class CommitIssue { Changed, Unavailable, Message, Unknown, Busy, Update, Offline }
class CommitException(val issue: CommitIssue) : IOException(issue.name)

/** A single authorization for the index, branch and parent reviewed on one connection. */
class CommitPreview internal constructor(
    private val client: ProjectCommits, private val token: ByteArray,
    val branch: String, val head: String, val hooks: Boolean, val signing: Boolean, val paths: List<String>,
) {
    private val used = AtomicBoolean()

    internal fun take(owner: ProjectCommits): ByteArray {
        if (client !== owner || !used.compareAndSet(false, true)) throw CommitException(CommitIssue.Changed)
        return token
    }
}

class ProjectCommits internal constructor(
    private val greeting: Greeting, private val terminal: Int, private val folderKey: ByteArray,
    private val send: suspend (Request) -> Reply,
) {
    companion object {
        const val MAX_BYTES = 8192
        fun validMessage(text: String): Boolean {
            if (text.length > MAX_BYTES || text.isBlank() || '\u0000' in text) return false
            return try {
                text.encodeToByteArray(throwOnInvalidSequence = true).size <= MAX_BYTES
            } catch (_: CharacterCodingException) {
                false
            }
        }
    }

    suspend fun preview() = perform(0, {}) {
        val token = blob(32)
        val branch = string(4096)
        val head = string(64)
        val flags = int()
        verify(token.size == 32 && branch.safeLabel(4096) && flags in 0..3)
        verify(head.isEmpty() || head.length in 7..64 && head.hexId())
        val paths = buildList {
            repeat(count(10_000, 5)) {
                val path = string(4096)
                verify(path.safeLabel(4096) && path.split('/').all(String::validSegment))
                add(path)
            }
        }
        verify(paths.isNotEmpty() && paths.toSet().size == paths.size)
        CommitPreview(this@ProjectCommits, token, branch, head, flags and 1 != 0, flags and 2 != 0, paths)
    }

    suspend fun confirm(preview: CommitPreview, message: String): String {
        if (!validMessage(message)) throw CommitException(CommitIssue.Message)
        val token = preview.take(this)
        return perform(1, { blob(token); string(message) }) {
            string(4096).also { verify(it.safeLabel(4096)) }
        }
    }

    private suspend fun <T> perform(operation: Int, payload: Writer.() -> Unit, read: Reader.() -> T): T {
        val request = Request.command(57, terminal, projectLimit = MIB, projectGreeting = greeting) {
            blob(folderKey)
            int(operation)
            payload()
        }
        try {
            val reply = send(request) as? Reply.Project ?: throw LinkException(Failure.Invalid)
            return withContext(Dispatchers.Default) {
                verify(reply.data.size <= MIB)
                val reader = Reader(reply.data)
                val tag = reader.byte()
                if (tag == 0) {
                    val code = reader.int()
                    verify(reader.string(4096).safeLabel(4096))
                    reader.finish()
                    throw CommitException(when (code) {
                        1 -> CommitIssue.Changed
                        2 -> CommitIssue.Unavailable
                        3 -> CommitIssue.Message
                        4 -> CommitIssue.Unknown
                        5 -> CommitIssue.Busy
                        else -> throw LinkException(Failure.Invalid)
                    })
                }
                verify(tag == operation + 1)
                reader.read().also { reader.finish() }
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: CommitException) {
            throw error
        } catch (error: Exception) {
            val failure = (error as? LinkException)?.failure
            throw CommitException(when {
                operation == 1 -> CommitIssue.Unknown
                failure == Failure.Ended || failure == Failure.Remote && error.detail == "malformed request" ->
                    CommitIssue.Update
                failure == Failure.Offline || failure == Failure.Timeout -> CommitIssue.Offline
                error is ProjectException || error is DocumentException -> CommitIssue.Changed
                else -> CommitIssue.Unavailable
            })
        }
    }
}
