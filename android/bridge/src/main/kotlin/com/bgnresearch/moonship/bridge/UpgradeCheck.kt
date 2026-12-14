package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.channels.Channel

/** Leave the healthy viewer in place until a new path can deliver a complete
 * replacement. Inspect only the two preauthorized read streams. Their
 * original packets are retained by Bridge and delivered once on adoption. */
internal class UpgradeCheck(private val terminal: Int) {
    private val list = ByteQueue()
    private val grid = ByteQueue()
    private val arrivals = Channel<Unit>(Channel.CONFLATED)
    private var listed = false
    private var remaining: Long? = null
    val complete get() = listed && remaining == 0L && list.available == 0 && grid.available == 0

    fun accept(packet: Packet) {
        verify(packet.kind == 2 && packet.id in 1..2 && packet.body.isNotEmpty(), Failure.Ended)
        val tail = if (packet.id == 1) list else grid
        tail.append(packet.body)
        while (true) {
            val frame = tail.frame(2 * MIB) ?: break
            val value = Reply.decode(frame)
            if (packet.id == 1) when (value) {
                is Reply.Layout -> {
                    verify(terminal in value.sidebar.ordered, Failure.Ended)
                    listed = true
                }
                is Reply.Info -> verify(value.facts.id != terminal || value.facts.exitStatus == null, Failure.Ended)
                else -> throw LinkException(Failure.Invalid)
            } else when (value) {
                is Reply.Attached -> {
                    verify(remaining == null || remaining == 0L)
                    verify(value.length <= 2 * MIB, Failure.Overflow)
                    remaining = value.length
                }
                is Reply.Numbered -> verify(remaining != null)
                is Reply.Output -> {
                    val left = remaining ?: throw LinkException(Failure.Invalid)
                    if (left > 0) {
                        verify(value.data.size <= left)
                        remaining = left - value.data.size
                    }
                }
                else -> throw LinkException(Failure.Ended)
            }
        }
        if (complete) arrivals.trySend(Unit)
    }

    suspend fun awaitFrame() {
        while (!complete) arrivals.receive()
    }

    fun end(error: LinkException) { arrivals.close(error) }
}
