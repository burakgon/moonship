package com.bgnresearch.moonship

import java.text.Normalizer
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/** Only fold display strings for search. A checkout may have two files with
 * canonically equivalent names. Always open the exact original string. */
internal fun String.fileFold(): String {
    if (all { it.code < 128 }) return lowercase()
    val normalized = Normalizer.normalize(this, Normalizer.Form.NFD).lowercase()
    return buildString(normalized.length) {
        for (unit in normalized) when (unit) {
            in '\u0300'..'\u036f' -> Unit
            'ı' -> append('i')
            else -> append(unit)
        }
    }
}

internal class FileQuery private constructor(val name: String, val line: Int?) {
    companion object {
        fun parse(value: String): FileQuery {
            val text = value.trim()
            val part = text.substringAfterLast(':', "")
            val line = part.takeIf { it.isNotEmpty() && it.all { c -> c in '0'..'9' } }
                ?.toIntOrNull()?.takeIf { it > 0 }
            val path = if (line != null) text.substringBeforeLast(':').trimEnd() else text
            return FileQuery(path.removePrefix("./"), line)
        }
    }
}

/** Per-terminal memory only. Opening a file never records source text
 * or a project path in preferences or logs. */
internal class DocumentRecents {
    private val items = ArrayList<Pair<String, String>>()

    fun add(key: String, path: String) {
        val item = key to path
        items.remove(item)
        items.add(0, item)
        if (items.size > 96) items.removeAt(items.lastIndex)
    }

    /** The last ones as [shown] names each by its project and its path, without those it has no name for. */
    fun recent(shown: (key: String, path: String) -> String?) = items.asSequence().mapNotNull { (key, path) -> shown(key, path) }.take(12).toList()

    fun clear() = items.clear()
}

internal class ProjectHits(val query: String, val line: Int?, val paths: List<String>, val recentCount: Int)

/** Prepared once per listing off the UI thread. The packed sort key avoids
 * allocating comparator objects and one row model per file on every key. */
internal class ProjectNames private constructor(
    private val paths: List<String>,
    private val index: List<String>,
    /** Where the path in its repository begins, and the file's own name. */
    private val head: IntArray,
    private val base: IntArray,
    private val depth: IntArray,
) {
    companion object {
        private const val INDEX_BITS = 23
        private const val DEPTH_BITS = 12
        private const val COST_BITS = 20
        private const val INDEX_MASK = (1 shl INDEX_BITS) - 1

        suspend fun prepare(paths: List<String>) = together(listOf(null to paths))

        /** The paths of several repositories together, each after the name of its own; those of the only one, and of a folder they lie in, have none. */
        suspend fun together(groups: List<Pair<String?, List<String>>>): ProjectNames {
            val count = groups.sumOf { it.second.size }
            require(count < 1 shl INDEX_BITS)
            val context = currentCoroutineContext()
            val shown = ArrayList<String>(count)
            val index = ArrayList<String>(count)
            val head = IntArray(count)
            val base = IntArray(count)
            val depth = IntArray(count)
            for ((name, paths) in groups) {
                val before = if (name == null) "" else "$name/"
                val start = before.fileFold()
                for (path in paths) {
                    val at = index.size
                    if (at % 256 == 0) context.ensureActive()
                    val folded = start + path.fileFold()
                    head[at] = start.length
                    base[at] = folded.lastIndexOf('/') + 1
                    depth[at] = folded.count { it == '/' }
                    index += folded
                    shown += before + path
                }
            }
            return ProjectNames(shown, index, head, base, depth)
        }

        private fun score(group: Int, recent: Int, cost: Int): Long =
            ((group.toLong() shl 4 or recent.toLong()) shl COST_BITS) or cost.coerceAtMost(0xfffff).toLong()

        private fun rank(value: String, head: Int, start: Int, query: String, recent: Int): Long {
            if (value == query || value.length - head == query.length && value.startsWith(query, head)) return score(0, recent, 0)
            if (value.startsWith(query, start)) {
                val extra = value.length - start - query.length
                return score(if (extra == 0) 1 else 2, recent, extra)
            }
            val within = value.indexOf(query, start)
            if (within >= 0) return score(3, recent, within - start)
            val folder = value.indexOf(query)
            if (folder >= 0) return score(4, recent, folder)
            var next = 0
            var cost = 0
            for (letter in query) {
                if (letter.isWhitespace()) continue
                val found = value.indexOf(letter, next)
                if (found < 0) return -1
                if (found > next) cost += found - next + if (value[found - 1] in "/._- ") 1 else 7
                next = found + 1
            }
            return score(5, recent, cost)
        }
    }

    suspend fun search(input: String, recent: List<String>): ProjectHits {
        val parsed = FileQuery.parse(input)
        val term = parsed.name.fileFold()
        val prior = recent.take(12)
        val context = currentCoroutineContext()
        val results = ArrayList<String>(paths.size)
        if (term.isEmpty()) {
            results.addAll(prior)
            for (i in paths.indices) {
                if (i % 512 == 0) context.ensureActive()
                if (paths[i] !in prior) results.add(paths[i])
            }
        } else {
            val keys = LongArray(index.size)
            var count = 0
            for (i in index.indices) {
                if (i % 256 == 0) context.ensureActive()
                val order = prior.indexOf(paths[i]).let { if (it < 0) 12 else it }
                val score = rank(index[i], head[i], base[i], term, order)
                if (score < 0) continue
                keys[count++] = ((score shl DEPTH_BITS or depth[i].toLong()) shl INDEX_BITS) or i.toLong()
            }
            context.ensureActive()
            keys.sort(0, count)
            context.ensureActive()
            for (i in 0 until count) results.add(paths[keys[i].toInt() and INDEX_MASK])
        }
        return ProjectHits(input, parsed.line, results, if (term.isBlank()) prior.size else 0)
    }
}
