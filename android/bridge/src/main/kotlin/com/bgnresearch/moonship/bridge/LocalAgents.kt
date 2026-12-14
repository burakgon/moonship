package com.bgnresearch.moonship.bridge

import java.io.ByteArrayOutputStream
import kotlinx.coroutines.*
import org.json.JSONArray
import org.json.JSONObject

private const val MAX_TRANSCRIPT = 512 shl 10
private val modified = 1_577_836_800L..4_102_444_800L
private val digest = Regex("[a-f0-9]{64}")

/** JSON on Android accepts numeric strings and truncates real numbers. The
 * reader contract deliberately accepts only unambiguous bounded values. */
private fun JSONObject.integer(key: String, bounds: LongRange): Long {
    val n = get(key)
    verify(n is Int || n is Long)
    return (n as Number).toLong().also { verify(it in bounds) }
}

private fun JSONObject.string(key: String, max: Int, multiline: Boolean = false): String {
    val value = get(key) as? String ?: throw LinkException(Failure.Invalid)
    val bytes = value.toByteArray()
    verify(bytes.size <= max && value == bytes.decodeToString())
    verify(if (multiline) '\u0000' !in value else Shell.safe(value))
    return value
}

private fun <T> JSONArray.mapRows(max: Int, block: (JSONObject) -> T): List<T> {
    verify(length() <= max)
    return List(length()) { block(getJSONObject(it)) }
}

private inline fun <T> checked(data: ByteArray, max: Int, decode: (String) -> T): T {
    verify(data.size <= max, Failure.Overflow)
    try {
        return decode(data.utf8Strict())
    } catch (_: org.json.JSONException) {
        throw LinkException(Failure.Invalid)
    } catch (_: StackOverflowError) {
        throw LinkException(Failure.Invalid)
    }
}

class UsageReport private constructor(val samples: List<Sample>, val windows: List<Window>) {
    data class Sample(val time: Long, val input: Long, val cached: Long, val output: Long) {
        val total: Long get() = input + output
    }
    data class Window(val time: Long, val minutes: Int, val percent: Double, val reset: Long?)

    companion object {
        internal fun decode(bytes: ByteArray): UsageReport = checked(bytes, 8192) { text ->
            val data = JSONObject(text)
            val counts = 0L..1_000_000_000_000L
            val samples = data.getJSONArray("samples").mapRows(12) {
                val input = it.integer("input", counts)
                val output = it.integer("output", counts)
                verify(input + output != 0L)
                Sample(it.integer("time", modified), input, it.integer("cached", 0L..input), output)
            }
            val windows = data.getJSONArray("windows").mapRows(2) {
                val percent = (it.get("percent") as? Number)?.toDouble() ?: throw LinkException(Failure.Invalid)
                verify(percent in 0.0..100.0)
                val reset = if (it.isNull("reset")) null else it.integer("reset", modified)
                Window(it.integer("time", modified), it.integer("minutes", 1L..525_600L).toInt(), percent, reset)
            }
            UsageReport(samples, windows)
        }

        internal fun command(program: AgentProgram): String {
            verify(program == AgentProgram.Codex || program == AgentProgram.Claude)
            return "exec python3 -I -S -c " + Shell.quote(MobileReaders.USAGE) + " " + program.command + " 2>/dev/null"
        }

        suspend fun read(ssh: SSH, program: AgentProgram): UsageReport =
            decode(ssh.run(command(program), limit = 8192, millis = 8_000))
    }
}

enum class MessageRole { User, Assistant }
class SavedMessage internal constructor(val role: MessageRole, val text: String)
class Transcript internal constructor(
    internal val key: String, val session: String, val folder: String, val partial: Boolean, val messages: List<SavedMessage>,
)

/** One requested local chat. Only the program and validated opaque ID
 * become request arguments. Never replay a command found inside a log. */
class SavedChat private constructor(
    val key: String, val program: AgentProgram, val title: String, val project: String, val modifiedAt: Long,
) {
    internal enum class Action { List, Read, Follow, Verify }

    companion object {
        internal fun command(program: AgentProgram, key: String, action: Action): String {
            verify(if (action == Action.List) key.isEmpty() else digest.matches(key))
            val script = if (program == AgentProgram.OpenCode) MobileReaders.DATABASE else MobileReaders.HISTORY
            return "exec python3 -I -S -c " + Shell.quote(script) + " " + program.command + " " + Shell.quote(key) +
                " " + action.name.lowercase() + " 2>/dev/null"
        }

        internal fun decodeList(data: ByteArray, program: AgentProgram) = checked(data, 32_768) { text ->
            val ids = mutableSetOf<String>()
            JSONArray(text).mapRows(12) {
                val id = it.string("id", 64)
                verify(digest.matches(id) && ids.add(id))
                val project = it.string("project", 640)
                verify(project.isNotEmpty())
                SavedChat(id, program, it.string("title", 560), project, it.integer("modified", modified))
            }
        }

        suspend fun recent(ssh: SSH, program: AgentProgram): List<SavedChat> {
            val data = ssh.run(command(program, "", Action.List), limit = 32_768, millis = 10_000)
            return withContext(Dispatchers.Default) { decodeList(data, program) }
        }
    }

    internal fun decode(bytes: ByteArray): Transcript = checked(bytes, MAX_TRANSCRIPT) { text ->
        val data = JSONObject(text)
        val id = data.string("session", 64)
        val folder = data.string("folder", 4096)
        val partial = data.get("partial") as? Boolean ?: throw LinkException(Failure.Invalid)
        verify(data.string("key", 64) == key && program.accepts(id))
        verify(folder.startsWith("/") && "//" !in folder && (folder == "/" || !folder.endsWith("/")))
        verify(folder.split('/').none { it == "." || it == ".." })
        val name = folder.substringAfterLast('/').ifEmpty { "/" }
        val length = name.codePointCount(0, name.length).coerceAtMost(160)
        verify(name.substring(0, name.offsetByCodePoints(0, length)) == project)
        var total = 0
        val messages = data.getJSONArray("messages").mapRows(64) {
            val role = when (it.string("role", 12)) {
                "user" -> MessageRole.User
                "assistant" -> MessageRole.Assistant
                else -> throw LinkException(Failure.Invalid)
            }
            val body = it.string("text", 32_768, multiline = true)
            total += body.toByteArray().size
            verify(body.isNotEmpty() && total <= 192 shl 10)
            SavedMessage(role, body)
        }
        Transcript(key, id, folder, partial, messages)
    }

    /** A follow request is a single SSH channel with its stdin kept open.
     * Cancelling a read closes the channel and terminates the host reader. */
    suspend fun read(ssh: SSH, follow: Boolean = false, update: (Transcript) -> Unit) {
        val action = if (follow) Action.Follow else Action.Read
        withTimeoutOrNull(320_000) {
            ssh.exec(command(program, key, action)).use { stream ->
                val source = TranscriptStream(stream)
                val first = withTimeoutOrNull(12_000) {
                    stream.handle.onIO { decode(source.next() ?: throw LinkException(Failure.Remote)) }
                } ?: throw LinkException(Failure.Timeout)
                currentCoroutineContext().ensureActive()
                update(first)
                while (true) {
                    val next = stream.handle.onIO { source.next()?.let(::decode) } ?: break
                    verify(follow)
                    currentCoroutineContext().ensureActive()
                    update(next)
                }
                verify(stream.handle.onIO { stream.exitCode() } == 0, Failure.Remote)
            }
        } ?: throw LinkException(Failure.Timeout)
    }

    internal fun verified(transcript: Transcript, data: ByteArray): Request = checked(data, 8192) { bytes ->
        verify(transcript.key == key && program.accepts(transcript.session))
        val ids = JSONArray(bytes)
        verify(ids.length() == 3 && ids.get(0) == key && ids.get(1) == transcript.session &&
            ids.get(2) == transcript.folder, Failure.Conflict)
        Request.open(program.resume(transcript.session), transcript.folder)
    }

    suspend fun resume(ssh: SSH, reviewed: Transcript): Request {
        verify(reviewed.key == key && program.accepts(reviewed.session))
        val raw = ssh.run(command(program, key, Action.Verify), limit = 8192, millis = 10_000)
        currentCoroutineContext().ensureActive()
        return verified(reviewed, raw)
    }
}

internal class TranscriptStream(private val stream: BytePipe) {
    private val buffer = ByteArray(32 shl 10)
    private var offset = 0
    private var end = 0

    fun next(): ByteArray? {
        val result = ByteArrayOutputStream(4096)
        while (true) {
            if (offset == end) {
                offset = 0
                end = stream.read(buffer)
                if (end == 0) {
                    verify(result.size() == 0, Failure.Remote)
                    return null
                }
                verify(end in 1..buffer.size)
            }
            val start = offset
            while (offset < end && buffer[offset] != 10.toByte()) offset++
            val chunk = offset - start
            verify(chunk <= MAX_TRANSCRIPT - result.size(), Failure.Overflow)
            result.write(buffer, start, chunk)
            if (offset < end) {
                offset++
                return result.toByteArray()
            }
        }
    }
}
