package com.bgnresearch.moonship

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.bridge.PlanWindow
import java.util.Locale
import java.util.TimeZone

/** The agents that run on a key of their own and so tell no limits. */
private val OWN_KEY = setOf(AgentProgram.Pi, AgentProgram.OpenCode)

/** What stands beside a profile where one starts: the share of the shown window that is left in the ink of its words, short
 * words for a problem, the ring's track alone while it is asked for the first time, or nothing. */
internal sealed interface PlanLeft {
    /** Whole percent left, and the ink it is said in. */
    data class Share(val left: Int, val ink: PlanInk) : PlanLeft
    /** "Sign in", "Its own key": in the third ink. */
    data class Said(val words: String) : PlanLeft
    data object Asking : PlanLeft
    data object None : PlanLeft

    /** The share as the ring draws it, 0 to 1; none where it draws no arc. */
    val share: Float? get() = (this as? Share)?.let { it.left.coerceIn(0, 100) / 100f }

    companion object {
        /** By the computer's reading of a profile of [agent]; [Asking] while it is asked and none was read before. */
        fun of(reading: PlanReading?, agent: AgentProgram, asking: Boolean, words: Words): PlanLeft {
            reading ?: return if (asking) Asking else None
            return when (reading.problem) {
                PlanReading.Problem.SignedOut -> Said(words(R.string.plan_sign_in, emptyArray()))
                PlanReading.Problem.Unsupported -> if (agent in OWN_KEY) Said(words(R.string.plan_own_key, emptyArray())) else None
                PlanReading.Problem.Other -> None
                null -> reading.shown?.let { Share(if (it.usedUp) 0 else it.left, PlanWords.ink(it)) } ?: None
            }
        }
    }
}

/** A window of a plan on a line of its own: its name, what is left in its ink, a bar of the share left with a tick where it
 * would be at even use, and when it starts anew. */
internal data class LimitLine(
    val name: String,
    /** "81% left", "used up". */
    val left: String,
    /** The share left, 0 to 1. */
    val share: Float,
    val ink: PlanInk,
    /** Where the share left would be if the plan were used evenly: the time left of the window over its length, where both
     * are known. */
    val pace: Float?,
    /** "13:00", "Thu 22:00", "26 Dec"; empty where the computer names none. */
    val resets: String,
) {
    companion object {
        /** The length of a window, in seconds, where it is known. */
        fun length(kind: PlanWindow.Kind): Long? = when (kind) {
            PlanWindow.Kind.FiveHours -> 5 * 3600L
            PlanWindow.Kind.Week -> 7 * 86400L
            PlanWindow.Kind.Month, PlanWindow.Kind.Other -> null
        }

        /** Where the tick stands: none without a time of starting anew or a known length. */
        fun pace(window: PlanWindow, now: Long): Float? {
            val resets = window.resets ?: return null
            val length = length(window.kind) ?: return null
            return minOf(1f, (resets - now).coerceAtLeast(0).toFloat() / length)
        }

        /** [now] by the computer's clock, in seconds since 1970. */
        fun of(window: PlanWindow, now: Long, words: Words, zone: TimeZone, locale: Locale): LimitLine {
            val out = window.usedUp
            return LimitLine(
                PlanWords.name(window, words),
                if (out) words(R.string.plan_gone, emptyArray()) else words(R.string.plan_left_alone, arrayOf<Any>(window.left)),
                if (out) 0f else window.left.coerceIn(0, 100) / 100f,
                PlanWords.ink(window),
                pace(window, now),
                window.resets?.let { ResetWords.at(it, now * 1000, zone, locale, ending = false) }.orEmpty(),
            )
        }
    }
}

/** How a window is called in a meter at the picker's foot: `5 h`, `Week`, or its scope alone, `Fable`. */
internal object MeterWords {
    fun name(window: PlanWindow, words: Words): String {
        val scope = window.scope
        return when {
            window.kind == PlanWindow.Kind.FiveHours && scope.isEmpty() -> words(R.string.meter_five_hours, emptyArray())
            window.kind == PlanWindow.Kind.FiveHours -> words(R.string.meter_five_hours_of, arrayOf(scope))
            scope.isNotEmpty() -> scope
            window.kind == PlanWindow.Kind.Week -> words(R.string.plan_week, emptyArray())
            window.kind == PlanWindow.Kind.Month -> words(R.string.plan_month, emptyArray())
            else -> words(R.string.meter_other, emptyArray())
        }
    }
}

/** How old a reading is: "just now" under a minute, then minutes, hours and days. */
internal object ReadingAge {
    fun words(read: Long, now: Long, words: Words): String {
        val seconds = (now - read).coerceAtLeast(0)
        return when {
            seconds < 60 -> words(R.string.age_just_now, emptyArray())
            seconds < 3600 -> words(R.string.age_minutes, arrayOf<Any>((seconds / 60).toInt()))
            seconds < 86400 -> words(R.string.age_hours, arrayOf<Any>((seconds / 3600).toInt()))
            else -> words(R.string.age_days, arrayOf<Any>((seconds / 86400).toInt()))
        }
    }
}

/** What a plan says where its windows would stand: 0.25's sentence for one signed out, one for an agent on its own key; none
 * for others. */
internal object PlanProblem {
    fun sentence(reading: PlanReading?, agent: AgentProgram, words: Words): String? = when (reading?.problem) {
        PlanReading.Problem.SignedOut -> words(R.string.new_tab_signed_out, emptyArray())
        PlanReading.Problem.Unsupported -> if (agent in OWN_KEY) words(R.string.plan_own_key_sentence, arrayOf(agent.label)) else null
        else -> null
    }

    /** The heading over a plan's windows: "Max plan", or "Plan". */
    fun heading(plan: String, words: Words): String =
        if (plan.isEmpty()) words(R.string.plan_other, emptyArray()) else words(R.string.plan_heading, arrayOf(plan))
}

// The marks.

/** The app's words for a plan's reading, filled in. */
@Composable
internal fun appWords(): Words {
    val resources = androidx.compose.ui.platform.LocalResources.current
    return { id, values -> resources.getString(id, *values) }
}

/** The computer's clock as the marks read it: when a window starts anew, in this phone's zone and words, its time by
 * [CLOCK]. */
internal class PlanClock(val now: Long, val zone: TimeZone, val locale: Locale)

@Composable
internal fun planClock(now: Long): PlanClock {
    val locale = LocalConfiguration.current.locales[0] ?: Locale.ROOT
    return PlanClock(now, TimeZone.getDefault(), locale)
}

/** The ink a plan's reading is said in. */
internal val PlanInk.color: Color @Composable get() = when (this) {
    PlanInk.Second -> ink.muted
    PlanInk.Waiting -> ink.warning
    PlanInk.Failed -> ink.danger
    PlanInk.Third -> ink.quiet
}

/** The line of a track and between rows, as seen on a sheet in every theme. */
internal val Ink.rule: Color get() = if (dark) Color.White.copy(alpha = .1f) else Color(0xFF0F1A37).copy(alpha = .1f)

/** The ground of a group of rows on a sheet: a little lighter in the dark and darker in the light, so that it shows on the
 * raised ground of OLED too. */
internal val Ink.group: Color get() = if (dark) Color.White.copy(alpha = .07f) else Color(0xFF0F1A37).copy(alpha = .05f)

/** Figures that stand in a column. */
internal val FIGURES = TextStyle(fontFeatureSettings = "tnum")

/** The ground and the ink an agent's glyph has on a tile; on no tile the glyph alone keeps that ink. Its tints are the drawing's. */
@Composable
internal fun makerInks(program: AgentProgram?): Pair<Color, Color> {
    val dark = ink.dark
    return when (program) {
        AgentProgram.Claude -> if (dark) Color(0x38D97757) to Color(0xFFEE9A7B) else Color(0xFFFBE3D9) to Color(0xFFB9532F)
        AgentProgram.Antigravity -> if (dark) Color(0x386E8CFF) to Color(0xFF93ABFF) else Color(0xFFDFE6FF) to Color(0xFF3D5BD6)
        AgentProgram.Pi -> if (dark) Color(0x33AA82FF) to Color(0xFFC0A8FF) else Color(0xFFECE4FF) to Color(0xFF6A45C4)
        else -> (if (dark) Color.White.copy(alpha = if (ink.base == Color.Black) .11f else .10f) else Color(0xFF14285A).copy(alpha = .075f)) to ink.text
    }
}

/** The agent's glyph on a rounded square in its maker's tint: 30 in lists, 26 in the picker's list, 22 in a chip. A
 * Terminal with no agent has the prompt's sign. */
@Composable
internal fun AgentTile(program: AgentProgram?, size: Dp = 30.dp, modifier: Modifier = Modifier) {
    val (ground, glyph) = makerInks(program)
    val (radius, sign) = when {
        size >= 30.dp -> 9f / 30 to 20f / 30
        size >= 26.dp -> 8f / 26 to 17f / 26
        else -> 7f / 22 to 15f / 22
    }
    Box(modifier.size(size).clip(RoundedCornerShape(size * radius)).background(ground).clearAndSetSemantics {},
        contentAlignment = Alignment.Center) {
        if (program == null) {
            // Its line as tall as the sign, also at the largest text sizes, so that it stays in the middle of the tile.
            val type = with(LocalDensity.current) { (size * .4f).toSp() }
            Text(">_", color = glyph, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.SemiBold,
                fontSize = type, lineHeight = type, maxLines = 1, softWrap = false)
        } else MakerMark(program, size * sign, glyph)
    }
}

/** A circle whose arc from 12 o'clock is the share left of the shown window, in its ink; its track alone while it is asked;
 * nothing else. Used up: no arc, the track itself in the ink of the words, so that it is never taken for a reading on its
 * way. */
@Composable
internal fun PlanRing(left: PlanLeft, size: Dp = 18.dp, modifier: Modifier = Modifier) {
    if (left !is PlanLeft.Share && left != PlanLeft.Asking) return
    val track = ink.rule
    val color = (left as? PlanLeft.Share)?.ink?.color ?: track
    val share = left.share ?: 0f
    Canvas(modifier.size(size)) {
        // As the drawing: a circle of 12 in 16, its line 2.6.
        val line = this.size.width * 2.6f / 16
        val radius = this.size.width * 6f / 16
        drawCircle(if (left is PlanLeft.Share && left.left <= 0) color.copy(alpha = .55f) else track, radius, style = Stroke(line))
        if (share > 0f) drawArc(color, -90f, 360f * share, useCenter = false, topLeft = center - Offset(radius, radius),
            size = Size(radius * 2, radius * 2), style = Stroke(line, cap = StrokeCap.Round))
    }
}

/** The ring and the percentage beside it, or the words for a problem. While it is asked the ring's track and the room of the
 * percentage stand, so that nothing moves when the reading comes. */
@Composable
internal fun PlanShare(left: PlanLeft, modifier: Modifier = Modifier, ring: Dp = 18.dp) {
    val column = with(LocalDensity.current) { 36.sp.toDp() }
    when (left) {
        is PlanLeft.Share -> Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            PlanRing(left, ring)
            Text("${left.left}%", Modifier.widthIn(min = column), color = left.ink.color, fontSize = 15.sp, style = FIGURES,
                textAlign = TextAlign.End, maxLines = 1, softWrap = false)
        }
        is PlanLeft.Said -> Text(left.words, modifier, color = ink.quiet, fontSize = 14.sp, lineHeight = 18.sp, maxLines = 2)
        PlanLeft.Asking -> Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            PlanRing(left, ring)
            Spacer(Modifier.width(column))
        }
        PlanLeft.None -> Unit
    }
}

/** A heading of a part of a sheet: small capitals in the third ink, and at its end what belongs to it, quiet. */
@Composable
internal fun SheetLabel(words: String, modifier: Modifier = Modifier, trailing: @Composable RowScope.() -> Unit = {}) {
    Row(modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 14.dp, bottom = 7.dp), verticalAlignment = Alignment.Bottom) {
        Text(words.uppercase(LocalConfiguration.current.locales[0] ?: Locale.ROOT), Modifier.weight(1f).semantics { heading() },
            color = ink.quiet, fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight.SemiBold, letterSpacing = .5.sp)
        trailing()
    }
}

/** How wide the columns of limit rows stand in [width]: what is left and the times as wide as the widest of them, the times
 * never narrower than [leastTime]; the names give way first, and never below what [leastBar] needs; the bar takes the rest. */
internal data class LimitColumns(val names: Int, val lefts: Int, val bar: Int, val times: Int) {
    companion object {
        fun fit(width: Int, names: Int, lefts: Int, times: Int, gap: Int, leastBar: Int, leastTime: Int): LimitColumns {
            val time = maxOf(leastTime, times)
            val name = minOf(names, (width - lefts - time - leastBar - 3 * gap).coerceAtLeast(0))
            return LimitColumns(name, lefts, (width - name - lefts - time - 3 * gap).coerceAtLeast(0), time)
        }
    }
}

/** Every window of a plan, a line each, its columns straight: the names, what is left, the bars and the times each as wide
 * as the widest of them, and of [columns] where several plans stand one under the other. At the largest text each line
 * stands in two. */
@Composable
internal fun LimitRows(lines: List<LimitLine>, modifier: Modifier = Modifier, columns: List<LimitLine> = lines) {
    val text = ink.text
    @Composable fun leftInk(line: LimitLine) = if (line.ink == PlanInk.Second) text else line.ink.color
    if (largeText) {
        Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            for (line in lines) Column(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {},
                verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(line.name, Modifier.weight(1f).padding(end = 10.dp), color = ink.muted, fontSize = 14.5.sp)
                    Text(line.left, color = leftInk(line), fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold, style = FIGURES)
                }
                LimitBar(line, Modifier.fillMaxWidth())
                if (line.resets.isNotEmpty()) Text(line.resets, color = ink.quiet, fontSize = 13.sp)
            }
        }
        return
    }
    // The widest words of the other plans, where the columns are shared: as the cells below draw them.
    val measurer = rememberTextMeasurer()
    val nameStyle = LocalTextStyle.current.merge(TextStyle(fontSize = 14.5.sp))
    val leftStyle = FIGURES.merge(TextStyle(fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold))
    val timeStyle = FIGURES.merge(TextStyle(fontSize = 13.sp))
    val shared = remember(columns, lines, measurer, nameStyle) {
        if (columns == lines) Triple(0, 0, 0) else {
            fun widest(words: List<String>, style: TextStyle) =
                words.filter { it.isNotEmpty() }.maxOfOrNull { measurer.measure(it, style, softWrap = false, maxLines = 1).size.width } ?: 0
            Triple(widest(columns.map { it.name }, nameStyle), widest(columns.map { it.left }, leftStyle), widest(columns.map { it.resets }, timeStyle))
        }
    }
    Layout(content = {
        for (line in lines) {
            Text(line.name, color = ink.muted, fontSize = 14.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(line.left, color = leftInk(line), fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold, style = FIGURES, maxLines = 1,
                softWrap = false)
            LimitBar(line)
            Text(line.resets, color = ink.quiet, fontSize = 13.sp, style = FIGURES, maxLines = 1, softWrap = false, textAlign = TextAlign.End)
        }
    }, modifier.fillMaxWidth().semantics {
        contentDescription = lines.joinToString("; ") { listOf(it.name, it.left, it.resets).filter(String::isNotEmpty).joinToString(", ") }
    }) { parts, constraints ->
        val gap = 10.dp.roundToPx()
        val row = 28.dp.roundToPx()
        val rows = parts.chunked(4)
        val width = constraints.maxWidth
        val fit = LimitColumns.fit(width,
            names = maxOf(shared.first, rows.maxOfOrNull { it[0].maxIntrinsicWidth(row) } ?: 0),
            lefts = maxOf(shared.second, rows.maxOfOrNull { it[1].maxIntrinsicWidth(row) } ?: 0),
            times = maxOf(shared.third, rows.maxOfOrNull { it[3].maxIntrinsicWidth(row) } ?: 0),
            gap = gap, leastBar = 40.dp.roundToPx(), leastTime = 60.dp.roundToPx())
        val names = fit.names
        val lefts = fit.lefts
        val times = fit.times
        val bar = fit.bar
        val placed = rows.map { (name, left, track, time) ->
            listOf(name.measure(Constraints.fixedWidth(names)), left.measure(Constraints.fixedWidth(lefts)),
                track.measure(Constraints.fixedWidth(bar)), time.measure(Constraints.fixedWidth(times)))
        }
        val heights = placed.map { cells -> maxOf(row, cells.maxOf { it.height }) }
        layout(width, heights.sum()) {
            var y = 0
            placed.forEachIndexed { at, cells ->
                var x = 0
                for (cell in cells) {
                    cell.place(x, y + (heights[at] - cell.height) / 2)
                    x += cell.width + gap
                }
                y += heights[at]
            }
        }
    }
}

/** The bar of a window: its track, the share left in its ink, and a tick where even use would be. */
@Composable
internal fun LimitBar(line: LimitLine, modifier: Modifier = Modifier, height: Dp = 7.dp) {
    val track = ink.rule
    val fill = if (line.ink == PlanInk.Second) ink.muted else line.ink.color
    val tick = ink.text.copy(alpha = .55f)
    Canvas(modifier.height(height + 6.dp).widthIn(min = 40.dp)) {
        val bar = height.toPx()
        val top = (size.height - bar) / 2
        val corner = CornerRadius(bar / 2)
        drawRoundRect(track, Offset(0f, top), Size(size.width, bar), corner)
        if (line.share > 0f) drawRoundRect(fill, Offset(0f, top), Size(maxOf(bar, size.width * line.share), bar), corner)
        line.pace?.let { pace ->
            val wide = 2.dp.toPx()
            val x = (size.width * pace - wide / 2).coerceIn(0f, size.width - wide)
            drawRoundRect(tick, Offset(x, 0f), Size(wide, size.height), CornerRadius(wide / 2))
        }
    }
}

/** A plan, where one starts: its heading and a line for every window, or its problem's sentence; nothing where there is
 * neither. [now] is the computer's clock. */
@Composable
internal fun PlanSection(reading: PlanReading?, agent: AgentProgram, now: Long, modifier: Modifier = Modifier) {
    val words = appWords()
    val sentence = PlanProblem.sentence(reading, agent, words)
    if (sentence != null) Column(modifier.fillMaxWidth()) {
        SheetLabel(PlanProblem.heading("", words))
        Text(sentence, Modifier.padding(horizontal = 4.dp), color = ink.muted, fontSize = 15.sp, lineHeight = 20.sp)
    } else if (reading != null && reading.problem == null && reading.windows.isNotEmpty()) Column(modifier.fillMaxWidth()) {
        SheetLabel(PlanProblem.heading(reading.plan, words))
        val clock = planClock(now)
        LimitRows(reading.windows.map { LimitLine.of(it, clock.now, words, clock.zone, clock.locale) })
    }
}

/** One line of small meters for a profile's windows, at the picker's foot; its problem's sentence in their place. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PlanMeters(reading: PlanReading?, agent: AgentProgram, modifier: Modifier = Modifier) {
    val words = appWords()
    val sentence = PlanProblem.sentence(reading, agent, words)
    if (sentence != null) Text(sentence, modifier, color = ink.muted, fontSize = 13.sp, lineHeight = 18.sp)
    else if (reading != null && reading.problem == null && reading.windows.isNotEmpty())
        FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp),
            itemVerticalAlignment = Alignment.CenterVertically) {
            for (window in reading.windows) {
                val left = if (window.usedUp) 0 else window.left
                val windowInk = PlanWords.ink(window)
                val fill = if (windowInk == PlanInk.Second) ink.muted else windowInk.color
                val track = ink.rule
                val spoken = PlanWords.words(window, words).first
                Row(Modifier.semantics(mergeDescendants = true) { contentDescription = spoken }, verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(MeterWords.name(window, words), Modifier.clearAndSetSemantics {}, color = ink.muted, fontSize = 13.sp, maxLines = 1)
                    Box(Modifier.size(34.dp, 5.dp).clip(RoundedCornerShape(3.dp)).background(track)) {
                        Box(Modifier.fillMaxHeight().fillMaxWidth(left / 100f).clip(RoundedCornerShape(3.dp)).background(fill))
                    }
                    Text("$left%", Modifier.clearAndSetSemantics {}, color = if (left < 25) windowInk.color else ink.text, fontSize = 13.sp,
                        fontWeight = FontWeight.Medium, style = FIGURES, maxLines = 1)
                }
            }
        }
}
