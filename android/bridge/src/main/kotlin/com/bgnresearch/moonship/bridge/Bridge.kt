package com.bgnresearch.moonship.bridge

import java.io.Closeable
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel as Queue
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

private typealias Delivery = (Result<Reply>) -> Unit

/** A sidebar and each grid need their own evidence of progress. A finished
 * view can stay idle forever, until even one byte of the next frame arrives. */
internal class ReadProgress(start: Long, val sidebar: Boolean = false) {
    private var lastByte: Long? = start
    // null until a sidebar layout or terminal snapshot header arrives.
    private var remaining: Long? = null

    fun received(now: Long) {
        if (lastByte != null) lastByte = now
    }

    fun observe(reply: Reply, now: Long) {
        if (sidebar) {
            if (reply is Reply.Layout) remaining = 0
        } else when (reply) {
            is Reply.Attached -> remaining = reply.length
            is Reply.Output -> remaining = remaining?.let { (it - reply.data.size).coerceAtLeast(0L) }
            is Reply.Exited, Reply.Done -> remaining = 0
            else -> Unit
        }
        finishPacket(false, now)
    }

    fun finishPacket(partial: Boolean, now: Long) {
        lastByte = if (partial || remaining != 0L) now else null
    }

    fun stalled(now: Long, budget: Long) = lastByte?.let { now - it >= budget } == true
}

private class Subscription(
    val single: Boolean,
    val projectLimit: Int?,
    val blocksRecovery: Boolean,
    val expires: Long?,
    val deliver: Delivery,
    val progress: ReadProgress? = null,
    val blocksUpgrade: Boolean = single,
) {
    val tail = ByteQueue()
    var received = 0
}

/** One Bridge per verified route, with all mutable protocol state on the UI
 * dispatcher. The blocking reader hands off one bounded batch at a time.
 * Network writes are ordered and belong only to the current connection. */
class Bridge private constructor(
    private val pipe: BytePipe,
    val greeting: Greeting,
    private var resumed: Int?,
    private val dispatcher: CoroutineDispatcher,
    private val clock: () -> Long,
) : Closeable {
    private val scope = CoroutineScope(SupervisorJob() + dispatcher)
    private val queue = Queue<ByteArray>(512)
    private val queued = AtomicInteger()
    private val streams = mutableMapOf<Int, Subscription>()
    private val chats = mutableMapOf<Int, ChatWire>()
    private var next = if (resumed == null) 1 else 3
    private var pending = 0
    private var listening = false
    private val initialPackets = ArrayList<Packet>()
    private var initialBytes = 0
    private var upgrade: UpgradeCheck? = null
    private var started = false
    private var stopped = false
    private var paused = false
    private var pingSerial = 0
    private var pingAt: Long? = null
    private var pongAt: Long? = null
    private var pingResult: CompletableDeferred<Double>? = null
    private var quietReported = false
    private var quietCheck: Job? = null
    private var lastAttempt: Long? = null
    private var lastActivity: Long? = null
    private var lastWrite: Long? = null
    private var returning = false
    private var writer: Int? = null
    private val receipts = Receipts()
    private var presentation: Int? = null
    private var supportsPresentation: Boolean? = null
    /** The computer said that it knows no request for what is above a program's screen: it is an older one, and not asked again. */
    private var lacksAbove = false
    private val sizes = mutableMapOf<Int, GridSize>()
    private val offers = ArrayDeque<Int>()

    val active get() = !stopped
    var interactive = true
        set(value) {
            field = value
            if (!value) cancelQuietCheck()
        }
    var fastRecovery = false
    var conserving = false
    val pendingWrites get() = receipts.count
    val quietMillis get() = (clock() - lastProgress).coerceAtLeast(0L)
    val awaitingInput get() = receipts.awaitingKey
    val canReplace get() = active && !awaitingInput && streams.values.none { it.blocksRecovery }
    val allowsUpgrade get() = active && started && interactive && !paused && !returning && !quietReported &&
        receipts.empty && streams.values.none { it.blocksUpgrade } && lastWrite?.let { clock() - it < 650 } != true
    var inputRevision = 0L
        private set
    var lastProgress = clock()
        private set
    var latency: Double? = null
        private set
    var receivedBytes = 36L
        private set
    var sentBytes = 0L
        private set

    var onClosed: (LinkException) -> Unit = {}
    var onLostInput: (Set<Int>) -> Unit = {}
    var onReceiptTimeout: (hadKeys: Boolean) -> Unit = {}
    var onLatency: (Double) -> Unit = {}
    var onQuiet: (() -> Unit)? = null
    var onProgress: () -> Unit = {}
    var onSizeError: (Int) -> Unit = {}

    companion object {
        /** Open only the two read-only subscriptions eligible for Direct resume. */
        fun resumeProof(greeting: Greeting, id: Int): ByteArray =
            greeting.encoded() + Packet.request(Request.sidebar(), 1) + Packet.request(Request.attach(id), 2)

        suspend fun prepare(
            pipe: BytePipe,
            installation: String? = null,
            keeper: String? = null,
            resumed: Int? = null,
            timeoutMillis: Long = 12_000,
            dispatcher: CoroutineDispatcher = Dispatchers.Main.immediate,
            clock: () -> Long = { System.nanoTime() / 1_000_000 },
        ): Bridge {
            try {
                val greeting = withTimeoutOrNull(timeoutMillis) {
                    suspendCancellableCoroutine<Greeting> { c ->
                        c.invokeOnCancellation { pipe.close() }
                        Dispatchers.IO.dispatch(c.context) {
                            if (c.isActive) c.resumeWith(runCatching { Greeting.read(pipe) })
                        }
                    }
                } ?: throw LinkException(Failure.Timeout)
                greeting.verifyWith(installation, keeper)
                return Bridge(pipe, greeting, resumed, dispatcher, clock)
            } catch (error: Throwable) {
                pipe.close()
                throw error
            }
        }
    }

    /** An idle route has no subscriptions or input. During a handover only
     * the read-only sidebar and selected snapshot can be reserved. Buffer
     * their initial packets until a fresh, matching pong proves the route
     * and the owner registers the real stream callbacks. */
    suspend fun proveRoute(timeoutMillis: Long, reserve: Int? = null): Double {
        verify(active && !started && streams.isEmpty(), Failure.Offline)
        verify(reserve == null || resumed == null || reserve == resumed, Failure.Conflict)
        if (!listening) listen()
        return try {
            if (reserve != null && resumed == null) {
                verify(next == 1 && reserve >= 0)
                resumed = reserve
                next = 3
                send(Packet.request(Request.sidebar(), 1) + Packet.request(Request.attach(reserve), 2))
            }
            ping(timeoutMillis)
        } catch (failure: Throwable) {
            close()
            throw failure
        }
    }

    /** A voluntary route change must prove both liveness and a complete
     * selected screen before the existing viewer is retired. SSH can reserve
     * the same read streams as a Direct resume, without writing to the PTY. */
    suspend fun proveUpgrade(timeoutMillis: Long, reserve: Int? = null) {
        try {
            verify(!listening && !started && active)
            val check = UpgradeCheck(resumed ?: reserve ?: throw LinkException(Failure.Invalid))
            upgrade = check
            withTimeoutOrNull(timeoutMillis) {
                proveRoute(timeoutMillis, reserve)
                check.awaitFrame()
                verify(active, Failure.Ended)
            } ?: throw LinkException(Failure.Timeout)
        } catch (error: Throwable) {
            close()
            throw error
        } finally {
            upgrade = null
        }
    }

    /** Register the initial sidebar and selected grid callbacks before start(). */
    fun start() {
        verify(active && !started)
        started = true
        if (resumed != null) {
            for (id in 1..2) if (id !in streams) send(Packet.make(3, id))
        }
        if (!listening) listen()
        for (packet in initialPackets) if (active) {
            try {
                receive(packet)
            } catch (error: LinkException) {
                stop(error)
            }
        }
        initialPackets.clear()
        initialBytes = 0
        if (!active) return
        scope.launch {
            while (isActive) {
                delay(heartbeatInterval(clock()))
                if (active && !paused) tick()
            }
        }
        probe()
    }

    private fun listen() {
        listening = true
        scope.launch(Dispatchers.IO) {
            try {
                for (bytes in queue) {
                    pipe.write(bytes)
                    queued.addAndGet(-bytes.size)
                }
            } catch (error: Exception) {
                if (isActive) withContext(dispatcher) { stop(error.asLinkError()) }
            }
        }
        scope.launch(Dispatchers.IO) {
            val input = ByteArray(128 shl 10)
            val bytes = ByteQueue()
            try {
                while (isActive) {
                    val count = pipe.read(input)
                    verify(count > 0, Failure.Ended)
                    bytes.append(input, count)
                    val batch = ArrayList<Packet>()
                    while (true) batch.add(bytes.packet() ?: break)
                    withContext(dispatcher) {
                        if (!active) return@withContext
                        receivedBytes += count
                        lastProgress = clock()
                        if (quietReported) cancelQuietCheck()
                        for (packet in batch) if (active) {
                            if (!started && packet.kind in 2..3) {
                                verify(packet.kind == 2 && resumed != null && packet.id in 1..2, Failure.Ended)
                                initialBytes += packet.body.size
                                verify(initialBytes <= 2 * MIB && initialPackets.size < 512, Failure.Overflow)
                                initialPackets += packet
                                upgrade?.accept(packet)
                            } else receive(packet)
                        }
                    }
                }
            } catch (error: Exception) {
                if (isActive) withContext(dispatcher) { stop(error.asLinkError()) }
            }
        }
    }

    private fun send(bytes: ByteArray) {
        if (!active) return
        if (queued.addAndGet(bytes.size) > 8 * MIB || !queue.trySend(bytes).isSuccess) {
            stop(LinkException(Failure.Overflow))
            return
        }
        sentBytes += bytes.size
    }

    private fun allocate(): Int {
        verify(active, Failure.Offline)
        verify(next < Int.MAX_VALUE && streams.size < 192, Failure.Overflow)
        return next++
    }

    private fun open(request: Request, single: Boolean, receive: Delivery): Int {
        verify(active, Failure.Offline)
        if (request.projectGreeting != null && request.projectGreeting != greeting)
            throw DocumentException(DocumentIssue.Changed)
        val reserved = resumed
        val offered = if (started || single || reserved == null) null else when {
            request.tag == 19 && 1 !in streams -> 1
            request.tag == 9 && 2 !in streams && request.frame.contentEquals(Request.attach(reserved).frame) -> 2
            else -> null
        }
        val id = offered ?: allocate()
        streams[id] = Subscription(
            single, request.projectLimit, single && request.blocksRecovery,
            if (single) clock() + request.timeout else null, receive,
            if (!single && (request.tag == 9 || request.tag == 19)) ReadProgress(clock(), request.tag == 19) else null,
            single && request.blocksUpgrade,
        )
        if (offered == null) send(Packet.request(request, id))
        return id
    }

    fun subscribe(request: Request, receive: Delivery): Closeable {
        val id = open(request, false, receive)
        // An old subscription can close after a pane switch. Stream ids are
        // never reused within this Bridge.
        return Closeable { discard(id) }
    }

    /** A chat's own socket on the host, its lines passed through both ways
     * from the first byte, with no Reply frames (CONTRACT §2). [opening]
     * goes out with the request, so the hello needs no round trip. A host
     * before 0.18 ends the stream at once; a Terminal without a chat says
     * one line `{"error":…}` and ends it. Never blocks recovery or an
     * upgrade: a chat comes back by itself on the next Bridge. */
    fun chat(terminal: Int, opening: ByteArray, receive: (ByteArray) -> Unit, end: (LinkException) -> Unit): ChatPipe {
        verify(active, Failure.Offline)
        verify(terminal > 0)
        val id = allocate()
        val wire = ChatWire(id, receive, end)
        chats[id] = wire
        send(Packet.request(Request.chat(terminal), id))
        // A credit of nothing makes the stream two-way: the host then
        // credits what it passed on, as it does for a browser's stream.
        send(Packet.make(4, id, Writer(4).apply { int(0) }.data()))
        wire.write(opening)
        return wire
    }

    /** What there is of simulators and emulators there. Only a Moonship of 0.61.0 or newer is asked. */
    suspend fun deviceGlance(): DeviceGlance? = (request(Request.devices) as? Reply.Text)?.let { DeviceGlance.of(it.text) }

    /** What this computer can hear with. One before 0.30 cannot, and refuses. */
    suspend fun hearModels(): HearModels = HearModels.of((request(Request.hear("models")) as? Reply.Text ?: throw LinkException(Failure.Unsupported)).text)

    /** Somebody is heard by this computer with [model], in [language] as a tag or "auto". Sound may go once it listens; each piece goes as a whole, for nothing credits it, and no more
     * waits here than a slow connection brings away within a minute. */
    fun hear(model: String, language: String, tell: (HeardThere) -> Unit): HearPipe {
        verify(active, Failure.Offline)
        val id = allocate()
        val lines = HearLines(tell)
        val wire = ChatWire(id, lines::take) { lines.ended() }
        chats[id] = wire
        send(Packet.request(Request.hear("listen", model, language, "0"), id))
        return object : HearPipe {
            override fun sound(samples: FloatArray): Boolean {
                if (!active || chats[id] !== wire || queued.get() > 4 * MIB) return false
                for (from in samples.indices step SOUND) send(Packet.request(Request.sound(samples.copyOfRange(from, minOf(samples.size, from + SOUND))), id, open = false))
                return active
            }
            override val waits get() = queued.get()
            override fun finish() { if (active && chats[id] === wire) send(Packet.request(Request.sound(FloatArray(0)), id, open = false)) }
            override fun close() = wire.close()
        }
    }

    /** One chat stream of this Bridge. Writes after its end are refused. */
    private inner class ChatWire(val id: Int, val receive: (ByteArray) -> Unit, val end: (LinkException) -> Unit) : ChatPipe {
        var received = 0
        /** Sent and not yet passed on by the host: at most its window. */
        private var flying = 0
        private val held = ArrayDeque<ByteArray>()

        override fun write(bytes: ByteArray): Boolean {
            if (!active || chats[id] !== this) return false
            var at = 0
            while (at < bytes.size) {
                val n = minOf(Packet.CHUNK, bytes.size - at)
                held.addLast(bytes.copyOfRange(at, at + n))
                at += n
            }
            flush()
            return active
        }

        fun credit(n: Int) {
            verify(n in 0..flying, Failure.Invalid)
            flying -= n
            flush()
        }

        private fun flush() {
            while (held.isNotEmpty() && flying + held.first().size <= CHAT_WINDOW) {
                val piece = held.removeFirst()
                flying += piece.size
                send(Packet.make(2, id, piece))
            }
        }

        override fun close() {
            if (chats.remove(id) === this) send(Packet.make(3, id))
        }
    }

    /** Reopen only an ended or stalled list. Never repeat a mutation or
     * treat malformed input, a service error or a dead link as a slow read. */
    fun watchSidebar(onRetry: () -> Unit, receive: Delivery): Closeable {
        var since = clock()
        var attempts = 0
        var current: Closeable? = null
        fun listen() {
            current = subscribe(Request.sidebar()) { result ->
                val error = result.exceptionOrNull() as? LinkException
                if (active && (error?.failure == Failure.Ended || error?.failure == Failure.Timeout)) {
                    val now = clock()
                    if (now - since > 20_000) attempts = 0
                    if (attempts < 2) {
                        if (attempts++ == 0) since = now
                        try {
                            listen()
                        } catch (failure: LinkException) {
                            receive(Result.failure(failure))
                            return@subscribe
                        }
                        if (active) onRetry()
                        return@subscribe
                    }
                }
                when (result.getOrNull()) {
                    is Reply.Layout, is Reply.Info -> receive(result)
                    else -> {
                        current?.close()
                        receive(Result.failure(error ?: LinkException(Failure.Invalid)))
                    }
                }
            }
        }
        listen()
        return Closeable { current?.close() }
    }

    /** Use for UI operations that want an immediate, ordered send. */
    fun submit(request: Request, receive: Delivery = {}) {
        try {
            open(request, true, receive)
        } catch (error: LinkException) {
            receive(Result.failure(error))
        }
    }

    /**
     * The rows of the screen that Claude Code in that Terminal would have if it were so many [rows] tall. Null where the computer has no such, or
     * knows no such request.
     */
    fun above(id: Int, rows: Int, receive: (Reply.Above?) -> Unit) {
        if (!active || lacksAbove) return receive(null)
        submit(Request.above(id, rows)) { result ->
            val error = result.exceptionOrNull() as? LinkException
            if (active && error != null && (error.failure == Failure.Ended || error.detail == "malformed request")) lacksAbove = true
            receive(result.getOrNull() as? Reply.Above)
        }
    }

    suspend fun request(request: Request): Reply = withContext(dispatcher) {
        suspendCancellableCoroutine { continuation ->
            val id = open(request, true) { result -> continuation.resumeWith(result) }
            continuation.invokeOnCancellation { scope.launch { discard(id) } }
        }
    }

    private fun discard(id: Int) {
        val stream = streams.remove(id) ?: return
        pending -= stream.tail.available
        send(Packet.make(3, id))
    }

    private fun receive(packet: Packet) {
        val id = packet.id
        // Marks and pings carry serials, not stream ids.
        chats[id]?.takeIf { packet.kind in 2..4 }?.let { chat ->
            when (packet.kind) {
                2 -> {
                    verify(packet.body.isNotEmpty())
                    chat.receive(packet.body)
                    chat.received += packet.body.size
                    if (chat.received >= 128 shl 10 && chats[id] === chat) {
                        send(Packet.make(4, id, Writer(4).apply { int(chat.received) }.data()))
                        chat.received = 0
                    }
                }
                3 -> if (chats.remove(id) === chat) chat.end(LinkException(Failure.Ended))
                4 -> {
                    verify(packet.body.size == 4)
                    chat.credit(java.nio.ByteBuffer.wrap(packet.body).order(java.nio.ByteOrder.LITTLE_ENDIAN).int)
                }
            }
            return
        }
        if (packet.kind == 2) {
            verify(packet.body.isNotEmpty())
            val stream = streams[id] ?: return // reply crossed a close
            pending += packet.body.size
            verify(pending <= 80 * MIB, Failure.Overflow)
            if (stream.progress?.sidebar == false) lastActivity = lastProgress
            stream.progress?.received(lastProgress)
            stream.tail.append(packet.body)
            while (streams[id] === stream) {
                val frame = try {
                    stream.tail.frame(stream.projectLimit ?: 64 * MIB) ?: break
                } catch (error: LinkException) {
                    if (stream.projectLimit == null && stream.progress == null && id != writer) throw error
                    discard(id)
                    stream.deliver(Result.failure(error))
                    return
                }
                pending -= frame.size + 4
                val reply = try {
                    if (stream.projectLimit != null) Reply.Project(frame) else Reply.decode(frame)
                } catch (error: LinkException) {
                    if (stream.progress == null && id != writer) throw error
                    discard(id)
                    stream.deliver(Result.failure(error))
                    return
                }
                stream.progress?.observe(reply, lastProgress)
                if (stream.single) discard(id)
                if (reply is Reply.Failed) {
                    stream.deliver(Result.failure(LinkException(Failure.Remote, reply.reason)))
                } else stream.deliver(Result.success(reply))
            }
            stream.progress?.finishPacket(stream.tail.available != 0, lastProgress)
            stream.received += packet.body.size
            if (stream.received >= 128 shl 10 && id in streams) {
                send(Packet.make(4, id, Writer(4).apply { int(stream.received) }.data()))
                stream.received = 0
            }
            return
        }
        verify(packet.body.isEmpty())
        when (packet.kind) {
            3 -> streams.remove(id)?.let {
                pending -= it.tail.available
                it.deliver(Result.failure(LinkException(Failure.Ended)))
            }
            6 -> {
                val sent = pingAt
                if (id == pingSerial && sent != null) {
                    val now = clock()
                    val measured = (now - sent).coerceAtLeast(0).toDouble()
                    pingAt = null
                    pongAt = now
                    receipts.pong()
                    latency = measured
                    returning = false
                    val waiter = pingResult
                    pingResult = null
                    waiter?.complete(measured)
                    onLatency(measured)
                }
            }
            7 -> send(Packet.make(8, id))
            9 -> { verify(id == 0); stop(LinkException(Failure.Ended)) }
            else -> throw LinkException(Failure.Invalid)
        }
    }

    /** False means the bytes were not accepted. A lost receipt disables
     * typing only for the affected panes. Wheel activity never implies a lost key.
     *
     * [told] hears once what became of bytes that were accepted: true when the computer has them, false when the connection ended before
     * it said so. They may have arrived even then. */
    fun write(id: Int, bytes: ByteArray, wheel: Boolean = false, told: ((Boolean) -> Unit)? = null): Boolean {
        if (!active || !started || paused || returning) return false
        if (bytes.isEmpty()) {
            told?.invoke(true)
            return true
        }
        if (!receipts.canWrite(bytes.size, wheel)) return false
        val opening = writer == null
        if (opening) {
            val stream = try { allocate() } catch (_: LinkException) { return false }
            writer = stream
            streams[stream] = Subscription(false, null, false, null, ::written)
        }
        val frame = Packet.request(Request.write(id, bytes), writer ?: return false, opening)
        val sent = clock()
        inputRevision++
        lastActivity = sent
        if (!wheel) lastWrite = sent
        receipts.add(id, bytes.size, wheel, sent, told)
        send(frame)
        return active
    }

    private fun written(result: Result<Reply>) {
        if (result.getOrNull() === Reply.Done && receipts.acknowledge(clock())) return
        writer?.let { discard(it) }
        writer = null
        val lost = receipts.clear()
        if (lost.isNotEmpty()) onLostInput(lost)
    }

    /** Keep one offer stream for the lifetime of this window. Null withdraws
     * a pane's size. Passive previews never enter this method. */
    fun present(id: Int, size: GridSize?, claim: Boolean = false) {
        if (!active || (!claim && sizes[id] == size)) return
        if (size == null) sizes.remove(id) else sizes[id] = size
        if (supportsPresentation == false) {
            if (size != null) legacySize(id, size)
            return
        }
        if (offers.size >= 128) { onSizeError(id); return }
        val opening = presentation == null
        if (opening) {
            val stream = try { allocate() } catch (_: LinkException) { onSizeError(id); return }
            presentation = stream
            streams[stream] = Subscription(false, null, false, null, ::presented)
        }
        offers.addLast(id)
        send(Packet.request(Request.present(id, size, claim), presentation ?: return, opening))
    }

    private fun presented(result: Result<Reply>) {
        if (!active) return
        val id = offers.removeFirstOrNull()
        val error = result.exceptionOrNull() as? LinkException
        if (error == null) {
            supportsPresentation = true
        } else if (error.failure == Failure.Ended || error.detail == "malformed request") {
            presentation?.let { discard(it) }
            presentation = null
            offers.clear()
            supportsPresentation = false
            for ((terminal, size) in sizes.toMap()) legacySize(terminal, size)
        } else if (id != null) onSizeError(id)
    }

    private fun legacySize(id: Int, size: GridSize) = submit(Request.resize(id, size)) {
        if (it.isFailure && active) onSizeError(id)
    }

    fun pause() {
        paused = true
        cancelQuietCheck()
        pingAt = null
        pingResult?.cancel()
        pingResult = null
    }

    fun probe(fresh: Boolean = false) {
        if (!active || !listening) return
        if (fresh) {
            returning = returning || paused
            if (paused) {
                val resume = clock()
                for (stream in streams.values) stream.progress?.received(resume)
                receipts.progress(resume)
            }
            paused = false
            pingResult?.cancel()
            pingResult = null
        }
        if (paused || (!fresh && pingAt != null)) return
        cancelQuietCheck()
        pingAt = clock()
        send(Packet.make(5, ++pingSerial))
        if (active && started && interactive) checkSilence(pingSerial)
    }

    suspend fun ping(millis: Long = 3_000): Double = withContext(dispatcher) {
        verify(active && listening, Failure.Offline)
        probe(fresh = true)
        verify(active, Failure.Offline)
        val waiter = CompletableDeferred<Double>()
        pingResult = waiter
        try {
            withTimeoutOrNull(millis) { waiter.await() } ?: throw LinkException(Failure.Timeout)
        } finally {
            if (pingResult === waiter) pingResult = null
        }
    }

    private val fast get() = interactive && !paused && fastRecovery

    private fun recent(now: Long) = !conserving && lastActivity?.let { now - it < 1_000 } == true

    internal fun heartbeatInterval(now: Long) = PathChecks.heartbeat(fast, recent(now), latency?.toLong())

    private fun cancelQuietCheck() {
        quietCheck?.cancel()
        quietCheck = null
        if (quietReported) {
            quietReported = false
            onProgress()
        }
    }

    private fun checkSilence(serial: Int) {
        val check = onQuiet ?: return
        val now = clock()
        if (lastAttempt?.let { now - it < 15_000 } == true) return
        val wait = PathChecks.quietDelay(latency?.toLong(), returning, fast, recent(now)) ?: return
        quietCheck = scope.launch {
            var remaining = wait
            while (isActive) {
                delay(remaining)
                if (!interactive || paused || serial != pingSerial || pingAt == null || !canReplace) return@launch
                // A single late response between keystrokes is insufficient
                // evidence for replacing an active, ordered transport.
                val at = clock()
                val grace = if (returning) null else lastWrite?.plus(1_000L)
                remaining = maxOf(lastProgress + wait, grace ?: 0L) - at
                if (remaining > 0) continue
                quietReported = true
                lastAttempt = at
                check()
                return@launch
            }
        }
    }

    private fun tick() {
        val now = clock()
        val sent = pingAt
        if (sent != null) {
            val waiting = now - sent
            val silent = now - lastProgress
            val recentKey = receipts.lastKeyAt?.let { now - it }
            val budget = if (awaitingInput) 5_000L else 2_000L
            val slow = minOf(1_500L, latency?.toLong() ?: 0) * 8
            val grace = recentKey != null && recentKey < 2_000L && waiting < 6_500L
            if (waiting >= 12_000L || (interactive && !grace && waiting >= maxOf(budget, slow) && silent >= 2_000L)) {
                stop(LinkException(Failure.Timeout))
                return
            }
        } else if (interactive || now - (pongAt ?: 0) >= 5_000) probe()
        if (writer != null && receipts.stalled(now, latency?.toLong() ?: 0L)) {
            // Close just this stream. Late receipts keep their old stream id.
            val hadKeys = awaitingInput
            written(Result.failure(LinkException(Failure.Timeout)))
            onReceiptTimeout(hadKeys)
            if (!active) return
        }
        val budget = maxOf(2_000L, minOf(1_000L, latency?.toLong() ?: 0L) * 6)
        val expired = streams.filterValues {
            it.progress?.stalled(now, budget) == true || it.expires?.let { end -> now >= end } == true
        }.keys
        for (id in expired) {
            val stream = streams[id] ?: continue
            discard(id)
            stream.deliver(Result.failure(LinkException(Failure.Timeout)))
        }
    }

    fun stop(error: LinkException) {
        if (stopped) return
        stopped = true
        upgrade?.end(error)
        cancelQuietCheck()
        queue.cancel()
        pipe.close()
        scope.cancel()
        pingResult?.completeExceptionally(error)
        pingResult = null
        val remaining = streams.toMap()
        streams.clear()
        val ended = chats.values.toList()
        chats.clear()
        for (chat in ended) chat.end(error)
        pending = 0
        val lost = receipts.clear()
        if (lost.isNotEmpty()) onLostInput(lost)
        for ((id, subscription) in remaining) {
            if (id != writer && id != presentation) subscription.deliver(Result.failure(error))
        }
        onClosed(error)
    }

    override fun close() = stop(LinkException(Failure.Offline))
}

/** What the host takes from a two-way stream before it credits any back. */
private const val CHAT_WINDOW = 1 shl 20
/** So many samples go in one frame of a hearing at most: a second. */
private const val SOUND = 16_000

internal fun Throwable.asLinkError(): LinkException = when (this) {
    is LinkException -> this
    is CancellationException -> LinkException(Failure.Offline)
    else -> LinkException(Failure.Invalid)
}

/** Store only counts, timestamps, destinations and who asked to be told. A receipt can never
 * resubmit a key to this or a replacement connection. */
internal class Receipts {
    private class Entry(val terminal: Int?, val size: Int, val at: Long, val told: ((Boolean) -> Unit)?)
    private val queue = ArrayDeque<Entry>()
    private var bytes = 0
    private var keys = 0
    private var progressAt = 0L
    // A pong and a receipt can share a clock millisecond. Remember their
    // actual ordering, including when we have just resumed from background.
    private var pongSinceProgress = false
    val count get() = queue.size
    val awaitingKey get() = keys != 0
    val empty get() = queue.isEmpty()
    val lastKeyAt get() = queue.lastOrNull { it.terminal != null }?.at
    fun canWrite(size: Int, wheel: Boolean): Boolean {
        val budget = if (wheel) MIB else 2 * MIB
        return size in 1..(budget - bytes) && if (wheel) queue.size < 32 else keys < 64
    }
    fun add(id: Int, size: Int, wheel: Boolean, now: Long, told: ((Boolean) -> Unit)? = null) {
        if (queue.isEmpty()) progress(now)
        queue.addLast(Entry(if (wheel) null else id, size, now, told))
        if (!wheel) keys++
        bytes += size
    }
    fun progress(now: Long) {
        progressAt = now
        pongSinceProgress = false
    }
    fun pong() { pongSinceProgress = true }
    fun stalled(now: Long, latency: Long): Boolean {
        if (!pongSinceProgress || queue.isEmpty()) return false
        val age = now - progressAt
        val last = lastKeyAt
        val limit = maxOf(if (last == null) 2_500L else 6_000L, minOf(1_500L, latency) * 8)
        if (age < limit) return false
        // Give a recent key time to return, with a firm cap even if new
        // writes keep arriving on a stream that no longer acknowledges.
        return last == null || now - last >= 2_000L || age >= 12_000L
    }
    fun acknowledge(now: Long): Boolean {
        val entry = queue.removeFirstOrNull() ?: return false
        progress(now)
        bytes -= entry.size
        if (entry.terminal != null) keys--
        entry.told?.invoke(true)
        return true
    }
    fun clear(): Set<Int> {
        val entries = queue.toList()
        queue.clear()
        progress(0)
        keys = 0
        bytes = 0
        for (entry in entries) entry.told?.invoke(false)
        return entries.mapNotNullTo(mutableSetOf()) { it.terminal }
    }
}
