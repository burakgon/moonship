package com.bgnresearch.moonship.bridge

import java.io.Closeable

/** The bytes of one chat, both ways, as its socket on the computer carries them. */
interface ChatPipe : Closeable {
    /** False when the stream has ended: nothing of [bytes] went out. */
    fun write(bytes: ByteArray): Boolean
}
