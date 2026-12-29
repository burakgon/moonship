package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatMedia
import com.bgnresearch.moonship.bridge.ChatMediaPart
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit

/** The way of a film or a sound from its computer to this phone's player: that asks for the stretch it is at, and nothing comes that nobody asked for. What came stays in [file] for as long as
 * it stands open, so that one goes back in it at once. [ask] brings a stretch, and [told] hears once that it stands still for good. */
internal class ChatMediaRoad(media: ChatMedia, scope: CoroutineScope, private val file: File, private val told: (ChatMediaRoad) -> Unit, private val ask: suspend (from: Long, most: Int) -> ChatMediaPart) {
    private val lock = ReentrantLock()
    /** Something came, or does not. */
    private val news = lock.newCondition()
    private val work = CoroutineScope(scope.coroutineContext + Job(scope.coroutineContext.job) + Dispatchers.IO)
    private val line = Semaphore(AT_ONCE)
    private val store = RandomAccessFile(file, "rw")
    private var stamp: String? = null
    private var bytes = media.bytes
    /** The stretches that are here, those on their way, and why one did not come. */
    private val here = HashSet<Int>()
    private val coming = HashSet<Int>()
    private val gone = HashMap<Int, Exception>()
    private var over = false
    /** Why it stands still. */
    @Volatile var lost: Exception? = null
        private set
    /** The file was written anew meanwhile: what came of it is of the old one. */
    @Volatile var another = false
        private set

    /** How large it is, as its file said last: it may have grown since it was named. */
    val size: Long get() = lock.withLock { bytes }

    /** Puts what stands at [at] [into] a player's hands, and waits for it to be here: how much that was, or -1 at its end. It is asked from the player's own threads. */
    fun read(at: Long, into: ByteArray, offset: Int, size: Int): Int {
        if (size <= 0) return 0
        val n = (at / STRETCH).toInt()
        lock.withLock {
            while (true) {
                if (over || another) throw IOException()
                if (at >= bytes) return -1
                if (n in here) break
                gone.remove(n)?.let { why ->
                    lost = why
                    told(this)
                    throw IOException(why)
                }
                wants(n)
                news.await()
            }
            // The next two come with it: over a long line one after the other would be slow.
            wants(n)
            val end = minOf(bytes, (n + 1L) * STRETCH)
            store.seek(at)
            return store.read(into, offset, minOf(size.toLong(), end - at).toInt())
        }
    }

    private fun wants(n: Int) {
        for (next in n until n + AT_ONCE) if (next.toLong() * STRETCH < bytes && next !in here && next !in coming && (next == n || next !in gone)) {
            coming += next
            work.launch { bring(next) }
        }
    }

    private suspend fun bring(n: Int) {
        try {
            line.withPermit {
                val from = n.toLong() * STRETCH
                var got = 0
                // An answer may bring less than was asked for.
                while (got < STRETCH) {
                    val part = ask(from + got, STRETCH - got)
                    lock.withLock {
                        if (over || another) return
                        if (stamp != null && stamp != part.stamp) {
                            another = true
                            news.signalAll()
                            return told(this)
                        }
                        stamp = part.stamp
                        bytes = part.bytes
                        store.seek(from + got)
                        store.write(part.data)
                    }
                    got += part.data.size
                    if (part.data.isEmpty() || from + got >= part.bytes) break
                }
                lock.withLock { here += n }
            }
        } catch (stopped: CancellationException) { throw stopped } catch (why: Exception) { lock.withLock { gone[n] = why } } finally {
            lock.withLock {
                coming -= n
                news.signalAll()
            }
        }
    }

    /** Nobody plays it any more: what is on its way is given up, whoever waits hears so, and what came goes. */
    fun end() {
        lock.withLock {
            if (over) return
            over = true
            news.signalAll()
        }
        work.cancel()
        lock.withLock { try { store.close() } catch (_: IOException) {} }
        file.delete()
    }

    companion object {
        /** How much one answer brings, and how many are waited for at once. */
        const val STRETCH = 256 shl 10
        const val AT_ONCE = 3
    }
}
