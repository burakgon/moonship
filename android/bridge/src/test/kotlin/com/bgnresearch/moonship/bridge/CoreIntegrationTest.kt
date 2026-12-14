package com.bgnresearch.moonship.bridge

import java.io.File
import java.util.concurrent.TimeUnit
import kotlin.coroutines.ContinuationInterceptor
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.channels.Channel as Inbox
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Exercise the real Rust Keeper, Core and bridge serve under an empty HOME.
 * Set MOONSHIP_TEST_BIN to the absolute path of a local build to opt in. */
class CoreIntegrationTest {
    @get:Rule val root = TemporaryFolder()

    private class ProcessPipe(val process: Process) : BytePipe {
        override fun read(target: ByteArray, offset: Int, count: Int) =
            process.inputStream.read(target, offset, count).coerceAtLeast(0)
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            process.outputStream.write(bytes, offset, count)
            process.outputStream.flush()
        }
        override fun close() {
            process.outputStream.close()
            process.destroy()
        }
    }

    @Test fun attachWriteResizeSplitAndReconnect() = runBlocking {
        val binary = System.getenv("MOONSHIP_TEST_BIN").orEmpty()
        assumeTrue(File(binary).isAbsolute && File(binary).canExecute())
        val home = root.newFolder("isolated")
        fun start(vararg arguments: String): Process = ProcessBuilder(binary, *arguments).apply {
            directory(home)
            redirectError(ProcessBuilder.Redirect.INHERIT)
            environment().apply {
                clear()
                put("HOME", home.path)
                put("MOONSHIP_RUNTIME_DIR", File(home, "r").path)
                put("MOONSHIP_SETTINGS", File(home, "config/settings").path)
                put("MOONSHIP_RESTORE", File(home, "state").path)
                put("XDG_CONFIG_HOME", File(home, "config").path)
                put("PATH", "/usr/bin:/bin")
                put("SHELL", "/bin/sh")
                put("LANG", "C.UTF-8")
                put("TERM", "xterm-256color")
            }
        }.start()
        val dispatcher = coroutineContext[ContinuationInterceptor] as CoroutineDispatcher
        suspend fun connect(prior: Greeting? = null): Bridge = Bridge.prepare(
            ProcessPipe(start("bridge", "serve")), prior?.installation, prior?.keeper,
            dispatcher = dispatcher,
        )
        try {
            withTimeout(25_000) {
                var terminal: Int
                val greeting = connect().use { bridge ->
                    val sidebar = Inbox<Reply>(Inbox.UNLIMITED)
                    bridge.subscribe(Request.sidebar()) { it.onSuccess(sidebar::trySend) }
                    bridge.start()
                    assertTrue(bridge.ping() >= 0)
                    assertTrue(sidebar.receive() is Reply.Layout)
                    val opened = bridge.request(Request.open(listOf("sh", "-c", "stty raw -echo; echo READY; exec cat"), home.path))
                    terminal = (opened as Reply.Opened).id
                    val screen = Inbox<Reply>(Inbox.UNLIMITED)
                    bridge.subscribe(Request.attach(terminal)) { it.onSuccess(screen::trySend) }
                    assertTrue(screen.receive() is Reply.Attached)
                    val size = GridSize(73, 19, 10, 19, 0xe2e6f2, 0x10121a, 0xa5afff)
                    bridge.present(terminal, size, claim = true)
                    while (true) {
                        val next = screen.receive()
                        if (next is Reply.Attached && next.columns == 73 && next.rows == 19) break
                    }
                    suspend fun waitForText(text: String) {
                        while (true) {
                            val result = bridge.request(Request.text(terminal)) as Reply.Text
                            if (text in result.text) return
                            delay(10)
                        }
                    }
                    waitForText("READY")
                    assertTrue(bridge.write(terminal, "hello-".encodeToByteArray()))
                    assertTrue(bridge.write(terminal, "android".encodeToByteArray()))
                    waitForText("hello-android")
                    assertFalse(bridge.awaitingInput)
                    val found = bridge.request(Request.find(terminal, "android", Position(-1, 0), true)) as Reply.Match
                    assertNotNull(found.hit)
                    val first = found.hit!!.first
                    val copy = bridge.request(Request.copy(terminal, first, first.copy(column = first.column + 6))) as Reply.Text
                    assertEquals("android", copy.text)
                    assertEquals(Reply.Done, bridge.request(Request.rename(terminal, "Night build")))
                    assertEquals(Reply.Done, bridge.request(Request.pin(terminal, true)))
                    val neighbor = (bridge.request(Request.beside(terminal, Side.Right)) as Reply.Opened).id
                    while (true) {
                        val latest = sidebar.receive()
                        if (latest is Reply.Layout && latest.sidebar.rows.any { terminal in it.ids && neighbor in it.ids }) break
                    }
                    bridge.request(Request.close(neighbor, listOf()))
                    bridge.greeting
                }
                connect(greeting).use { bridge ->
                    bridge.start()
                    assertTrue(bridge.ping() >= 0)
                    val screen = bridge.request(Request.text(terminal)) as Reply.Text
                    assertTrue("hello-android" in screen.text)
                    assertEquals(1, Regex("hello-android").findAll(screen.text).count())
                    bridge.request(Request.close(terminal, listOf()))
                }
            }
        } finally {
            val shutdown = start("shutdown")
            if (!shutdown.waitFor(5, TimeUnit.SECONDS)) shutdown.destroy()
        }
        Unit
    }
}
