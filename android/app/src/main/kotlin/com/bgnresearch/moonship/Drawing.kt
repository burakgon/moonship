package com.bgnresearch.moonship

import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/** What came of a text that was to be drawn: a [Drawing], or why there is none. */
internal sealed interface Drawn

/** Why a diagram or a formula is not drawn. */
internal sealed interface NotDrawn : Drawn {
    /** It could not be read, in this line where that is known, and what is wrong there in the reader's own words. */
    data class Line(val at: Int?, val said: String = "") : NotDrawn
    /** Of a kind that is not drawn yet. */
    data object Kind : NotDrawn
    data object Large : NotDrawn
    data object Formula : NotDrawn
    /** It took too long, which it may not do another time. */
    data object Slow : NotDrawn
    /** What draws them failed. */
    data object Failed : NotDrawn

    companion object {
        fun of(said: JSONObject): NotDrawn = when (said.opt("no")) {
            "line" -> Line(said.optInt("line").takeIf { it > 0 }, visible(said.optString("said"), breaks = false).trim().trimEnd('.'))
            "kind" -> Kind
            "large" -> Large
            "formula" -> Formula
            "slow" -> Slow
            else -> Failed
        }
    }
}

/** A diagram or a formula as `draw/` gives it: shapes and words in numbers, from its upper left corner on, as large as words of [POINTS] ask for.
 * [DrawingPainter] paints them. */
internal class Drawing(
    /** What it is: "flowchart", "sequence" and so on, or "formula". */
    val kind: String,
    val wide: Float,
    val high: Float,
    /** How far down a formula the line of its words lies. */
    val base: Float,
    /** All of it is in the colour of words. */
    val plain: Boolean,
    val items: List<Item>,
) : Drawn {
    sealed interface Item

    /** Colours are ARGB; one without a [stroke] has no line around it, one without a [fill] nothing in it. */
    class Shape(
        val steps: Steps, val fill: Int?, val stroke: Int?, val width: Float, val dash: FloatArray, val round: Boolean,
        /** Left, top, right and bottom of what is left out of it, one after another. */
        val holes: FloatArray,
    ) : Item

    class Words(
        val text: String, val x: Float, val y: Float, val size: Float, val ink: Int, val bold: Boolean, val italic: Boolean,
        /** How much of it stands before that point: 0 for none, 0.5 for one in the middle of it, 1 for all. */
        val before: Float,
        /** Clockwise, in degrees. */
        val turn: Float,
        /** It is set narrower where it is wider than this; 0 for as wide as it is. */
        val room: Float,
    ) : Item

    /** A path: M to begin at, L a line, C a curve and Z the way back, and what each goes by, two numbers or six. */
    class Steps(val kinds: CharArray, val numbers: FloatArray)

    /** How much there is to paint. */
    val weight get() = items.size

    /** The room it takes, with nothing in it. */
    fun room() = Drawing(kind, wide, high, base, plain, emptyList())

    /** How much larger or smaller it is among words of so many dp: no higher than any is, and no wider than its [room]. */
    fun fit(points: Float, room: Float = Float.POSITIVE_INFINITY): Float = min(min(points / POINTS, room / wide), HIGHEST / high)

    companion object {
        const val POINTS = 14f
        /** The highest one is among the words of a chat, in dp. */
        const val HIGHEST = 2_400f
        /** The longest side a picture of one has, and the most pixels. */
        const val SIDE = 8_000f
        const val PIXELS = 10_000_000f
        /** The most pixels all of an answer have together. */
        const val SHARED = 48_000_000f

        /** The most pixels across and down that each unit of a [wide] and [high] picture has. */
        fun finest(wide: Float, high: Float): Float = min(SIDE / max(wide, high), sqrt(PIXELS / wide / high))

        /** The pixels of a picture that is shown so [wide] and [high]: as many, or as memory bears. */
        fun pixels(wide: Int, high: Int): Pair<Int, Int> {
            val by = min(1f, finest(wide.toFloat(), high.toFloat()))
            return max(1, (wide * by).toInt()) to max(1, (high * by).toInt())
        }

        /** How much smaller those of an answer are that would have so many [pixels] together: 1 for any that is meant to be read. In steps, so that one more does
         * not have each of them painted anew. */
        fun share(pixels: Float): Float {
            var share = 1f
            while (pixels * share * share > SHARED) share *= .7f
            return share
        }

        /** What the library says, [ink] the colour of the words it was asked with. */
        fun read(said: JSONObject, ink: Int): Drawn {
            val wide = said.number("w")
            val high = said.number("h")
            val list = said.opt("items") as? JSONArray
            val kind = said.opt("kind") as? String
            if (kind == null || list == null || wide == null || high == null || wide <= 0 || high <= 0) return NotDrawn.of(said)
            val items = (0 until list.length()).mapNotNull { at -> list.optJSONObject(at)?.let(::item) }
            val words = ink or OPAQUE
            val plain = items.all { if (it is Words) it.ink == words else it is Shape && (it.fill ?: words) == words && (it.stroke ?: words) == words }
            return Drawing(kind, wide, high, said.number("base") ?: high, plain, items)
        }

        private const val OPAQUE = 0xff shl 24

        private fun item(said: JSONObject): Item? {
            (said.opt("d") as? String)?.let { steps ->
                val holes = said.optJSONArray("holes")
                return Shape(steps(steps), color(said.opt("f")), color(said.opt("s")), said.number("w") ?: 1f,
                    said.optJSONArray("dash")?.let { dash -> FloatArray(dash.length()) { number(dash.opt(it)) ?: 0f } } ?: FloatArray(0), said.opt("round") == true,
                    (0 until (holes?.length() ?: 0)).mapNotNull { at ->
                        val hole = holes?.optJSONArray(at)?.takeIf { it.length() == 4 } ?: return@mapNotNull null
                        val (x, y, wide, high) = List(4) { number(hole.opt(it)) ?: 0f }
                        listOf(x, y, x + wide, y + high)
                    }.flatten().toFloatArray())
            }
            val text = said.opt("t") as? String ?: return null
            return Words(text, said.number("x") ?: return null, said.number("y") ?: return null, said.number("z") ?: return null, color(said.opt("f")) ?: return null,
                said.opt("b") == true, said.opt("i") == true, said.optInt("a") / 2f, said.number("turn") ?: 0f, said.number("room") ?: 0f)
        }

        private fun JSONObject.number(name: String) = number(opt(name))
        private fun number(value: Any?): Float? = (value as? Number)?.toFloat()?.takeIf(Float::isFinite)

        /** "rrggbbaa", the last two for how much of it covers. */
        private fun color(value: Any?): Int? {
            val said = (value as? String)?.takeIf { it.length == 8 }?.toLongOrNull(16)?.toInt() ?: return null
            return said ushr 8 or (said shl 24)
        }

        /** "M1 2L3 4C1 2 3 4 5 6Z": where to begin, lines, curves and the way back. A step that is none of these is left out. */
        fun steps(text: String): Steps {
            val most = text.count { it in 'A'..'Z' }
            val kinds = CharArray(most)
            val numbers = FloatArray(most * 6)
            var steps = 0
            var used = 0
            var at = 0
            while (at < text.length) {
                val kind = text[at++]
                if (kind !in 'A'..'Z') continue
                var count = 0
                while (at < text.length && text[at] !in 'A'..'Z') {
                    val from = at
                    while (at < text.length && text[at] != ' ' && text[at] !in 'A'..'Z') at++
                    if (at == from) { at++; continue }
                    if (count < 6) numbers[used + count] = number(text, from, at)
                    count++
                }
                val whole = when (kind) { 'M', 'L' -> count == 2; 'C' -> count == 6; 'Z' -> steps > 0; else -> false }
                if (!whole) continue
                kinds[steps++] = kind
                if (kind != 'Z') used += count
            }
            return Steps(kinds.copyOf(steps), numbers.copyOf(used))
        }

        /** There are very many of them, of a few digits each: those are read here, and any other as the system reads it. */
        private fun number(text: String, from: Int, to: Int): Float {
            var digits = 0L
            var by = 1.0
            var point = false
            for (at in (if (text[from] == '-') from + 1 else from) until to) {
                val c = text[at]
                if (to - from > 15 || c !in '0'..'9' && (c != '.' || point)) return text.substring(from, to).toFloatOrNull()?.takeIf(Float::isFinite) ?: 0f
                if (c == '.') { point = true; continue }
                digits = digits * 10 + (c - '0')
                if (point) by *= 10.0
            }
            return (if (text[from] == '-') -digits / by else digits / by).toFloat()
        }

        /** What the library is asked: a [text] as one of [what], in these [colors] and as wide as the font it is painted with sets each letter ([letter], in
         * thousandths of its size). [now] is the time here, for a plan that marks the day it is. */
        fun asking(what: ChatDrawing.What, text: String, colors: ChatDrawing.Colors, now: Long, letter: (String, bold: Boolean) -> Int): ByteArray {
            val more = JSONObject()
            var at = 0
            while (at < text.length && more.length() < 2_000) {
                val code = text.codePointAt(at)
                at += Character.charCount(code)
                if (code < 0x7f || code in 0xd800..0xdfff) continue
                val one = String(Character.toChars(code))
                if (!more.has(one)) more.put(one, JSONArray(listOf(letter(one, false), letter(one, true))))
            }
            fun plain(bold: Boolean) = JSONArray((0x20..0x7e).map { letter(it.toChar().toString(), bold) })
            val asked = JSONObject().put("what", what.word).put("text", text).put("dark", colors.dark).put("paper", hex(colors.paper)).put("ink", hex(colors.ink))
                .put("accent", hex(colors.accent)).put("widths", JSONObject().put("plain", plain(false)).put("bold", plain(true)).put("more", more))
            if (what == ChatDrawing.What.Diagram) asked.put("now", now)
            return asked.toString().toByteArray()
        }

        /** A colour as the library reads it. */
        fun hex(rgb: Int): String = (rgb and 0xffffff).toString(16).padStart(6, '0')
    }
}
