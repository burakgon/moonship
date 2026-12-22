package com.bgnresearch.moonship.terminal

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.util.Locale

/** No protocol bytes are chosen until the complete destination screen is available. */
internal sealed interface TerminalCommand {
    val text: String
    fun encode(screen: TerminalScreen): ByteArray

    data class Key(val code: Int, val modifiers: Int, override val text: String, val action: Int) : TerminalCommand {
        override fun encode(screen: TerminalScreen): ByteArray {
            val chars = if (modifiers and TerminalKey.SHIFT != 0 && text.length == 1) text.uppercase(Locale.ROOT) else text
            val bytes = screen.key(code, modifiers, chars, action)
            // A legacy Alt chord needs an ESC prefix when the mobile bridge
            // returns plain typed text. Leave protocol-specific encodings intact.
            return if (code == 0 && modifiers and TerminalKey.ALT != 0 && chars.isNotEmpty() &&
                bytes.contentEquals(chars.encodeToByteArray())) byteArrayOf(27) + bytes else bytes
        }
    }

    /** IME edits have no later key-up. Close each synthetic hold in the
     * same transport write, and only if the terminal requests key events. */
    data class Keys(
        val code: Int, val modifiers: Int, override val text: String = "",
        val count: Int = 1, val locked: Int = modifiers,
    ) : TerminalCommand {
        init { require(count in 1..256) }
        override fun encode(screen: TerminalScreen): ByteArray {
            if (modifiers != locked && count > 1) {
                return Keys(code, modifiers, text).encode(screen) + Keys(code, locked, text, count - 1).encode(screen)
            }
            val first = Key(code, modifiers, text, TerminalKey.PRESS).encode(screen)
            if (code == TerminalKey.CHAR && modifiers == 0 && text.codePointCount(0, text.length) > 1) {
                // In Kitty's report-all mode a key ID names just the first
                // scalar. An IME cluster must reach the PTY as a whole.
                return if (first.contentEquals(text.encodeToByteArray())) first else screen.paste(text)
            }
            val release = Key(code, modifiers, text, TerminalKey.RELEASE).encode(screen)
            if (count == 1) return if (release.isEmpty()) first else first + release
            val rest = Key(code, modifiers, text, TerminalKey.REPEAT).encode(screen)
            val data = first.copyOf(first.size + rest.size * (count - 1) + release.size)
            repeat(count - 1) { rest.copyInto(data, first.size + it * rest.size) }
            release.copyInto(data, data.size - release.size)
            return data
        }
    }

    data class Paste(override val text: String, val enter: Boolean) : TerminalCommand {
        override fun encode(screen: TerminalScreen): ByteArray {
            val data = if (text.isEmpty()) byteArrayOf() else screen.paste(text)
            return if (enter) data + Keys(TerminalKey.ENTER, 0).encode(screen) else data
        }
    }
}

/**
 * One deliberately enabled handoff, never a reconnect queue. Time starts on
 * the first command. Refuse the entire unsent line on overflow or timeout.
 */
internal class FirstGridInput(private val rejected: () -> Unit) {
    private val handler = Handler(Looper.getMainLooper())
    private val commands = ArrayDeque<TerminalCommand>()
    private var size = 0
    private var deadline = 0L
    var failed = false
        private set
    private val expire = Runnable { cancel() }

    val pending get() = commands.isNotEmpty()

    fun begin() {
        check(!pending)
        failed = false
    }

    fun offer(command: TerminalCommand): Boolean {
        if (failed) return false
        val now = SystemClock.elapsedRealtime()
        val remaining = MAX_BYTES - size
        val cost = if (command.text.length > remaining) remaining + 1 else command.text.encodeToByteArray().size
        if (commands.size >= MAX_COMMANDS || cost > remaining || pending && now >= deadline) {
            fail()
            return false
        }
        if (!pending) {
            deadline = now + WINDOW_MS
            handler.postDelayed(expire, WINDOW_MS)
        }
        commands.addLast(command)
        size += cost
        return true
    }

    fun cancel() {
        if (pending) fail()
    }

    private fun fail() {
        clear()
        failed = true
        rejected()
    }

    private fun clear() {
        handler.removeCallbacks(expire)
        commands.clear()
        size = 0
    }

    /** Take ownership before a write callback can synchronously change the target. */
    fun drain(valid: () -> Boolean, send: (TerminalCommand) -> Boolean, onFailure: () -> Unit) {
        if (!pending) return
        val batch = commands.toList()
        val until = deadline
        clear()
        for (command in batch) {
            if (SystemClock.elapsedRealtime() >= until || !valid() || !send(command)) {
                onFailure()
                return
            }
        }
    }

    private companion object {
        const val MAX_COMMANDS = 32
        const val MAX_BYTES = 16 * 1024
        const val WINDOW_MS = 1000L
    }
}
