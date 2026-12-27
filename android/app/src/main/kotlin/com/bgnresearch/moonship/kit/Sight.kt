package com.bgnresearch.moonship.kit

/** From the top of something to its foot, in px from the top of a list as it is seen. */
internal data class Span(val top: Float, val foot: Float) {
    operator fun contains(y: Float) = y >= top && y < foot
}

/** What is seen of a list while one of its [rows] is held: where each of them stands, without the space over it, and none for one that is not there; from where to where the
 * list itself is seen; and how [tall] that is which is held. */
internal class Sight(val rows: List<Span?>, private val whole: Span, private val tall: Float) {
    private class Seen(val span: Span, val all: Boolean)

    /** From where to where these rows are seen, but for the one at [own], and whether all of them are; none where nothing of them is. */
    private fun of(places: IntRange, own: Int): Seen? {
        var top = Float.POSITIVE_INFINITY
        var foot = Float.NEGATIVE_INFINITY
        var all = true
        for (at in places) {
            if (at == own) continue
            val row = rows[at]
            if (row == null || row.top < whole.top || row.foot > whole.foot) all = false
            if (row == null || minOf(row.foot, whole.foot) <= maxOf(row.top, whole.top)) continue
            top = minOf(top, maxOf(row.top, whole.top))
            foot = maxOf(foot, minOf(row.foot, whole.foot))
        }
        return if (top < foot) Seen(Span(top, foot), all) else null
    }

    /** How many of these the row at [own] is past, its middle at [y]. Each makes way as the near edge of what is held goes past its middle; one that is not all in sight, as the
     * middle of that goes past the middle of what is seen of it. */
    fun passed(mates: List<IntRange>, own: Int, y: Float): Int {
        val first = rows.indexOfFirst { it != null && it.foot > whole.top }
        return 1 + mates.indexOfLast { places ->
            val seen = of(places, own) ?: return@indexOfLast places.first < first
            val reach = if (seen.all) tall / 2 else 0f
            val middle = (seen.span.top + seen.span.foot) / 2
            if (places.first > own) y + reach > middle else y - reach >= middle
        }
    }
}
