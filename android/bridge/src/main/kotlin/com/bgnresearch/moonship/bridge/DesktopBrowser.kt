package com.bgnresearch.moonship.bridge

import java.io.Closeable
import java.nio.ByteBuffer
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONTokener

/** One private pipe between verified SSH and a non-focused Moonship
 * Helper. Commands and form values are never inserted into a shell. */
class DesktopBrowser private constructor(
    private val bridge: Bridge,
    private val pipe: BytePipe,
    private val valid: () -> Boolean,
) : Closeable {
    private var helperId: Int? = null
    val helper get() = helperId
    val connected get() = helperId != null && bridge.active && valid()
    private val serialized = Mutex()
    private var pages = emptyList<ChromiumPage>()
    private var recording: Long? = null

    /** Call only from the same dispatcher as Bridge. */
    override fun close() {
        pipe.close()
        val id = helperId
        helperId = null
        pages = emptyList()
        recording = null
        // Empty expected children preserve a Helper that has acquired
        // another Helper since we launched it.
        if (id != null && bridge.active) bridge.submit(Request.close(id, emptyList()))
    }

    private fun checkActive() { verify(connected, Failure.Offline) }

    suspend fun keepAlive() {
        if (!serialized.tryLock()) return
        try {
            checkActive()
            pipe.withDeadline(4_000) { write("[\"awake\"]\n".toByteArray()) }
        } catch (error: Exception) {
            close()
            throw error
        } finally {
            serialized.unlock()
        }
    }

    private suspend fun run(
        args: List<String>, page: ChromiumPage? = null, limit: Int = 4 * MIB,
    ): ByteArray {
        checkActive()
        if (page != null) verify(pages.any(page::matches), Failure.Conflict)
        val message = command(args, page?.id)
        currentCoroutineContext().ensureActive()
        return try {
            val data = pipe.withDeadline(48_000) {
                write(message)
                chromiumBody('D', limit)
            }
            checkActive()
            data
        } catch (error: Exception) {
            // A lost reply leaves the stream position uncertain. Drop the
            // entire pipe instead of retrying a navigation or input.
            if ((error as? LinkException)?.failure != Failure.Remote) close()
            throw error
        }
    }

    suspend fun list(): List<ChromiumPage> = serialized.withLock { refresh() }

    private suspend fun refresh(): List<ChromiumPage> {
        pages = emptyList()
        pages = ChromiumPage.decode(run(listOf("list")))
        return pages.toList()
    }

    suspend fun capture(page: ChromiumPage, full: Boolean = false): ByteArray = serialized.withLock {
        val data = run(listOf(if (full) "fullpage" else "screenshot"), page, 32 * MIB)
        verify(data.size >= PNG.size && data.copyOfRange(0, PNG.size).contentEquals(PNG))
        data
    }

    suspend fun inspect(page: ChromiumPage, report: ChromiumReport): String = serialized.withLock {
        val body = run(listOf(report.command), page).utf8Strict()
        if (report == ChromiumReport.Text && body.startsWith('"')) {
            validated { JSONTokener(body).nextValue() as? String ?: throw LinkException(Failure.Invalid) }
        } else body
    }

    suspend fun snapshot(page: ChromiumPage): List<ChromiumNode> = serialized.withLock { nodes(page) }

    private suspend fun nodes(page: ChromiumPage) = ChromiumNode.decode(run(listOf("snapshot"), page))

    /** Immediately revalidate the full page, then the node and all its
     * availability / checked flags. A stale operation never becomes a retry. */
    suspend fun perform(page: ChromiumPage, action: ChromiumAction) = serialized.withLock {
        val args = action.arguments()
        val current = refresh().singleOrNull(page::matches) ?: throw LinkException(Failure.Conflict)
        val node = action.node()
        if (node != null) verify(nodes(current).singleOrNull { it.id == node.id } == node, Failure.Conflict)
        if (action == ChromiumAction.Page.Record) {
            verify(current.visible && !current.recording && recording == null, Failure.Conflict)
        }
        run(args, current)
        if (action == ChromiumAction.Page.Record) recording = current.id
    }

    suspend fun stopRecording(page: ChromiumPage): ByteArray = serialized.withLock {
        verify(recording == page.id, Failure.Conflict)
        try {
            val data = run(listOf("record", "stop"), page, 32 * MIB)
            verify(data.size > 8 && data.copyOfRange(4, 8).contentEquals("ftyp".toByteArray()))
            data
        } finally {
            recording = null
        }
    }

    companion object {
        private val PNG = byteArrayOf(-119, 80, 78, 71, 13, 10, 26, 10)

        internal fun command(args: List<String>, page: Long?): ByteArray {
            val row = JSONArray()
            row.put(args.first())
            if (page != null) row.put(page.toString())
            for (i in 1 until args.size) row.put(args[i])
            val bytes = (row.toString() + "\n").toByteArray()
            verify(bytes.size <= 8192, Failure.Overflow)
            return bytes
        }

        suspend fun connect(
            ssh: SSH, bridge: Bridge, parent: Int, bind: (BytePipe) -> BytePipe, active: () -> Boolean,
        ): DesktopBrowser {
            verify(bridge.active && active() && parent > 0, Failure.Offline)
            val available = ssh.run(Desktop.BROWSER, limit = 64, millis = 5000)
            verify(available.contentEquals("available\n".toByteArray()), Failure.Unsupported)
            verify(bridge.active && active(), Failure.Offline)
            val directory = "/tmp/moonship-page-" + UUID.randomUUID()
            val relay = "exec python3 -I -u -S -c " + Shell.quote(MobileReaders.CHROMIUM_RELAY) +
                " " + Shell.quote(directory)
            val channel = ssh.exec(relay)
            val shell = try { bind(channel) } catch (error: Exception) { channel.close(); throw error }
            val browser = DesktopBrowser(bridge, shell) { channel.active && active() }
            try {
                shell.withDeadline(6_000) { chromiumBody('R', 0) }
                currentCoroutineContext().ensureActive()
                verify(bridge.active && active(), Failure.Offline)
                val cmd = listOf("/usr/bin/env", "python3", "-I", "-u", "-S", "-c",
                    MobileReaders.CHROMIUM_HELPER, directory)
                val result = bridge.request(Request.helper(parent, cmd, focus = false))
                val id = (result as? Reply.Opened)?.id ?: throw LinkException(Failure.Invalid)
                verify(id > 0 && id != parent)
                browser.helperId = id
                val proof = shell.withDeadline(12_000) { chromiumBody('T', 16) }
                verify(proof.contentEquals(id.toString().toByteArray()), Failure.Keeper)
                currentCoroutineContext().ensureActive()
                browser.checkActive()
                bridge.submit(Request.rename(id, "Chromium · Android"))
                return browser
            } catch (error: Exception) {
                browser.close()
                throw error
            }
        }
    }
}

/** Use an independently cancellable stream. A coroutine timeout alone
 * cannot wake a thread blocked inside a native read or write. */
internal suspend fun <T : Any> BytePipe.withDeadline(millis: Long, operation: BytePipe.() -> T): T =
    withTimeoutOrNull(millis) {
        suspendCancellableCoroutine { continuation ->
            continuation.invokeOnCancellation { close() }
            Dispatchers.IO.dispatch(continuation.context) {
                if (continuation.isActive) continuation.resumeWith(runCatching { operation() })
            }
        }
    } ?: throw LinkException(Failure.Timeout)

internal fun BytePipe.chromiumBody(kind: Char, limit: Int): ByteArray {
    val header = ByteBuffer.wrap(readExactly(5))
    val type = header.get().toInt()
    verify(type == kind.code || type == 'E'.code)
    val length = header.int
    verify(length in 0..if (type == 'E'.code) 8192 else limit, Failure.Overflow)
    val bytes = ByteArray(length)
    var offset = 0
    while (offset < length) {
        val n = read(bytes, offset, length - offset)
        verify(n in 1..length - offset, Failure.Ended)
        offset += n
    }
    // Remote site errors can contain form values and must not enter logs.
    if (type == 'E'.code) throw LinkException(Failure.Remote)
    return bytes
}
