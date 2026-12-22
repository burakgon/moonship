package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.WorkspaceInfo

/** A colour for each project that stays with its name, the next free one where two would look the same. */
internal fun hues(all: List<WorkspaceInfo>): Map<String, Int> {
    val taken = mutableListOf<Int>()
    val roots = linkedMapOf<String, String>()
    for (row in all) roots.getOrPut(row.root) { row.project }
    val chosen = all.mapNotNull { row -> row.color?.let { row.root to it } }.toMap()
    // As the window: each project's own by its name, the next free where two would look the same; the colour a project chose
    // (0.29) in its place.
    return roots.mapValues { (root, project) ->
        val first = ((fnv(project) shr 8) % 8u).toInt()
        val own = (0 until 8).map { (first + it) % 8 }.minBy { hue -> taken.count { it == hue } }.also(taken::add)
        chosen[root] ?: own
    }
}

/** The mark a project chose for its tile (0.29), "" where it goes by its name's letters. */
internal fun marks(all: List<WorkspaceInfo>): Map<String, String> =
    all.filter { it.mark.isNotEmpty() }.associate { it.root to it.mark }

internal fun fnv(text: String): UInt = text.encodeToByteArray().fold(2166136261u) { hash, byte ->
    (hash xor byte.toUByte().toUInt()) * 16777619u
}

/** The window's eight (`Theme::hue`): its letters in the dark, in the light, and the colour under them. */
private val hueColors = listOf(
    Triple(0xFF91B2FF, 0xFF2452D6, 0xFF4F7DFF), Triple(0xFFFFB86B, 0xFF9D5600, 0xFFFF9F0A),
    Triple(0xFFD7A6FF, 0xFF764BB8, 0xFFBF5AF2), Triple(0xFF8FE0FF, 0xFF0B6F96, 0xFF4CBEF0),
    Triple(0xFFFF9D95, 0xFFB4342B, 0xFFFF453A), Triple(0xFF8BE3A4, 0xFF1C7539, 0xFF30D158),
    Triple(0xFFFF9CCF, 0xFFB22E6B, 0xFFFF5FA8), Triple(0xFFEED472, 0xFF785F00, 0xFFFFCC00),
)

/** The first letters of a project's name: of its first two words, or the
 * first two of its only one. */
internal fun letters(name: String): String {
    val words = name.substringAfterLast('/').split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }
    val first = words.firstOrNull() ?: return "·"
    fun cut(word: String, count: Int) = word.take(word.offsetByCodePoints(0, minOf(count, word.codePointCount(0, word.length))))
    val one = cut(first, 1)
    return if (words.size > 1) one.uppercase() + cut(words[1], 1).uppercase()
        else one.uppercase() + cut(first, 2).drop(one.length)
}

@Composable
internal fun Tile(project: String, hue: Int, size: Dp = 38.dp, mark: String = "") {
    val (dark, light, base) = hueColors[hue % hueColors.size]
    val text = Color(if (ink.dark) dark else light)
    val fill = Color(base).copy(alpha = if (ink.dark) 0x2b / 255f else 0x22 / 255f)
    // The tile keeps its size at any size of text, and so do its letters: the name beside it says them.
    val small = (size.value * 0.4f / LocalDensity.current.fontScale).sp
    Box(Modifier.size(size).background(fill, RoundedCornerShape(size * 0.29f)).clearAndSetSemantics {},
        contentAlignment = Alignment.Center) {
        Text(mark.ifEmpty { letters(project) }, color = text, maxLines = 1, fontSize = small, lineHeight = small,
            fontWeight = FontWeight.SemiBold, letterSpacing = (-.3).sp)
    }
}

@Composable
internal fun SessionMark(session: Session, size: Dp = 20.dp, quiet: Boolean = false) = SignalMark(session.signal, size, quiet)

/** The sign of what an agent is doing, as the app has it everywhere. */
@Composable
internal fun SignalMark(signal: Signal, size: Dp = 20.dp, quiet: Boolean = false) {
    val description = if (signal == Signal.None) null else t(signal.label)
    val mark = Modifier.semantics { if (description != null) contentDescription = description }
    when (signal) {
        // A plan's stop is no failure: the clock, in the warning's ink, as the window marks it.
        Signal.Plan, Signal.PlanNeedsYou -> Glyph(G.Clock3, mark, ink.warning, size)
        Signal.Failed -> Sign(S.Failed, mark, ink.danger, size)
        Signal.Working -> WorkSign(mark, size)
        Signal.Waiting -> AskSign(mark, size)
        Signal.Done -> Sign(S.Check, mark, ink.good, size)
        Signal.None -> if (quiet) Spacer(Modifier.size(size))
    }
}

/** An agent's mark, its maker's in one ink; any other program has the app's spark. */
@Composable
internal fun MakerMark(maker: AgentProgram?, size: Dp, tint: Color) {
    val drawable = when (maker) {
        AgentProgram.Claude -> R.drawable.agent_claude
        AgentProgram.Codex -> R.drawable.agent_codex
        AgentProgram.OpenCode -> R.drawable.agent_opencode
        AgentProgram.Pi -> R.drawable.agent_pi
        AgentProgram.Antigravity -> R.drawable.agent_antigravity
        null -> null
    }
    if (drawable == null) Sign(S.Star, tint = tint, size = size)
    else Icon(painterResource(drawable), null, Modifier.size(size), tint = tint)
}

/** The colour a project has in the list of its computer. */
internal fun Computer.hueOf(root: String): Int = hues(projects.listing.workspaces)[root] ?: 0
