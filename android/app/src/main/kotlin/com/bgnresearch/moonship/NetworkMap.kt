package com.bgnresearch.moonship

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Type

/** A device as the map shows it. It is told from the others by any of its [ids]: a computer has the number that it has on this phone, and that of its Moonship once that is
 * known. [words] is the quiet line under its name, and [press] what a press on it does. */
internal data class MapDevice(val ids: List<String>, val name: String, val kind: DeviceKind, val reach: Reach, val words: String, val tag: String, val key: String = ids.first(),
    val press: (() -> Unit)? = null)

/** Where the devices stand while the map is looked at: nobody changes place, whatever becomes of one meanwhile, and one that is new stands at the end. */
internal class MapPlaces {
    private class Place(val key: String, val ids: MutableSet<String>)

    private val places = ArrayList<Place>()

    /** These in their places, each by the key that it had there from the first. */
    fun order(devices: List<MapDevice>): List<MapDevice> {
        val left = devices.toMutableList()
        val all = places.mapNotNull { place ->
            val at = left.indexOfFirst { device -> device.ids.any(place.ids::contains) }
            if (at < 0) null else left.removeAt(at).copy(key = place.key)
        } + left
        for (device in all) {
            val place = places.firstOrNull { it.key == device.key } ?: Place(device.key, HashSet()).also(places::add)
            place.ids += device.ids
        }
        return all
    }
}

/** This phone at the foot, its computers over it, and a line to each ([MapPlan]). Green is connected, amber and dashed is on its way, grey is not connected now; what is pale
 * and dashed is not on this phone, and a press puts it there.
 *
 * A line that changes grows out of this phone, and one that goes fades. Nothing moves as the map comes in sight, nor for a person who wants no movement. TalkBack reads the
 * computers in the list below the map; here it finds what can be pressed for something else. */
@Composable
internal fun NetworkMap(phone: MapDevice, computers: List<MapDevice>, modifier: Modifier = Modifier) = BoxWithConstraints(modifier.fillMaxWidth(), Alignment.TopCenter) {
    val high = with(LocalDensity.current) { (NAME.lineHeight.toPx() + QUIET.lineHeight.toPx()).toDp().value }
    val columns = if (largeText) 2 else MapPlan.COLUMNS
    val plan = remember(computers.size, maxWidth, high, columns) { MapPlan(computers.size, maxWidth.value, high, columns) }
    // Those that are there as the map is first drawn stand; one that comes later moves in.
    val first = remember { booleanArrayOf(true) }
    SideEffect { first[0] = false }
    Box(Modifier.size(plan.wide.dp, plan.high.dp)) {
        computers.forEachIndexed { at, device ->
            key(device.key) {
                val whole = remember { first[0] }
                Line(device.reach, plan.lines[at], whole)
                Device(device, plan, plan.computers[at], whole)
            }
        }
        Device(phone, plan, plan.phone, whole = true, own = true)
    }
}

private val NAME = Type.second.copy(fontWeight = FontWeight.Medium)
private val QUIET = Type.small

private val Reach.dashed get() = this == Reach.Coming || this == Reach.Offered

/** The colour of a line, and of the dot of a computer. */
internal fun Reach.colour(ink: Ink): Color = when (this) {
    Reach.Connected -> ink.good
    Reach.Coming -> ink.warning
    Reach.Away -> ink.quiet
    Reach.Offered -> ink.quiet.copy(alpha = .6f)
}

private fun List<MapPlan.Turn>.path(density: Float) = Path().also { path ->
    firstOrNull()?.let { path.moveTo(it.x * density, it.y * density) }
    for (turn in this) if (turn.x == turn.toX) path.lineTo(turn.toX * density, turn.toY * density)
        else path.cubicTo(turn.x * density, turn.bend * density, turn.toX * density, turn.bend * density, turn.toX * density, turn.toY * density)
}

/** One line from this phone up to a computer. Another look goes over the one before from the phone on. */
@Composable
private fun Line(reach: Reach, line: List<MapPlan.Turn>, whole: Boolean) {
    val still = prefs.reduceMotion
    val ink = ink
    var now by remember { mutableStateOf(reach) }
    var before by remember { mutableStateOf<Reach?>(null) }
    val share = remember { Animatable(if (whole || still) 1f else 0f) }
    LaunchedEffect(reach) {
        if (now != reach) {
            before = now
            now = reach
            share.snapTo(if (still) 1f else 0f)
        }
        share.animateTo(1f, tween(if (reach == Reach.Offered) GOES else COMES, easing = FastOutSlowInEasing))
        before = null
    }
    Spacer(Modifier.fillMaxSize().drawWithCache {
        val path = line.path(density)
        val measure = PathMeasure().apply { setPath(path, false) }
        val dash = floatArrayOf(4.dp.toPx(), 6.dp.toPx())
        val part = Path()
        onDrawBehind {
            fun draw(look: Reach, from: Float, to: Float, alpha: Float = 1f) {
                if (to <= from) return
                part.rewind()
                if (from > 0f || to < 1f) measure.getSegment(measure.length * from, measure.length * to, part, true)
                // The dashes stand where they stand on the whole line.
                val effect = if (look.dashed) PathEffect.dashPathEffect(dash, measure.length * from) else null
                drawPath(if (from > 0f || to < 1f) part else path, look.colour(ink), alpha, Stroke(2.dp.toPx(), cap = StrokeCap.Round, pathEffect = effect))
            }
            val at = share.value
            val old = before
            when {
                at >= 1f -> draw(now, 0f, 1f)
                now == Reach.Offered -> {
                    if (old != null) draw(old, 0f, 1f, 1f - at)
                    draw(now, 0f, 1f, at)
                }
                else -> {
                    if (old != null) draw(old, at, 1f)
                    draw(now, 0f, at)
                }
            }
        }
    })
}

/** One device: its words over its tile, and under it where it is this phone's [own]. */
@Composable
private fun Device(device: MapDevice, plan: MapPlan, spot: MapPlan.Spot, whole: Boolean, own: Boolean = false) {
    val still = prefs.reduceMotion
    val seen = remember { Animatable(if (whole || still) 1f else 0f) }
    LaunchedEffect(Unit) { seen.animateTo(1f, tween(COMES)) }
    val offers = device.reach == Reach.Offered && device.press != null
    val add = t(R.string.net_add_one, device.name)
    val spoken = if (own) device.name + ", " + device.words else add
    val press = device.press
    val room = if (own) plan.own else plan.box
    // Beside its words is room for what stands at the corner of the tile.
    Box(Modifier.absoluteOffset((spot.x - room / 2 - BESIDE).dp, if (own) spot.top.dp else (spot.top - MapPlan.GAP - plan.words).dp).width((room + 2 * BESIDE).dp)
        .graphicsLayer { alpha = seen.value }, contentAlignment = Alignment.TopCenter) {
        Column(Modifier.clearAndSetSemantics {
            testTag = device.tag
            // The computers of this phone are read in the list.
            if (press != null && (own || offers)) {
                contentDescription = spoken
                role = Role.Button
                onClick { press(); true }
            }
        }.clip(RoundedCornerShape(12.dp)).then(if (press == null) Modifier else Modifier.clickable(role = Role.Button, onClick = press)).padding(horizontal = BESIDE.dp),
            horizontalAlignment = Alignment.CenterHorizontally) {
            if (own) Tile(device, plan, own = true)
            if (own) Spacer(Modifier.height(MapPlan.GAP.dp))
            Column(Modifier.height(plan.words.dp), Arrangement.Center, Alignment.CenterHorizontally) {
                Text(device.name, color = if (device.reach == Reach.Offered) ink.muted else ink.text, style = NAME, textAlign = TextAlign.Center, maxLines = 1, softWrap = false,
                    overflow = TextOverflow.MiddleEllipsis)
                Text(device.words, color = if (offers) Brand.word else ink.muted, style = if (offers) QUIET.copy(fontWeight = FontWeight.SemiBold) else QUIET,
                    textAlign = TextAlign.Center, maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis)
            }
            if (!own) Spacer(Modifier.height(MapPlan.GAP.dp))
            if (!own) Tile(device, plan, own = false)
        }
    }
}

@Composable
private fun Tile(device: MapDevice, plan: MapPlan, own: Boolean) {
    val round = (plan.tile * .28f).dp
    val edge = ink.quiet.copy(alpha = .6f)
    val pale = device.reach == Reach.Offered
    val ground = when {
        own -> Brand.blue.copy(alpha = if (ink.dark) .26f else .13f)
        pale -> Color.Transparent
        else -> ink.text.copy(alpha = if (ink.dark) .11f else .07f)
    }
    Box(Modifier.size(plan.tile.dp).background(ground, RoundedCornerShape(round)).then(if (!pale) Modifier else Modifier.drawBehind {
        val thick = 1.5.dp.toPx()
        drawRoundRect(edge, Offset(thick / 2, thick / 2), Size(size.width - thick, size.height - thick), CornerRadius(round.toPx() - thick / 2),
            Stroke(thick, cap = StrokeCap.Round, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 5.dp.toPx()))))
    }), contentAlignment = Alignment.Center) {
        Glyph(device.kind.sign, tint = if (own) Brand.word else if (pale) ink.quiet else if (device.reach == Reach.Away) ink.muted else ink.text, size = (plan.tile * .44f).dp)
        if (pale) { if (device.press != null) Plus() } else if (!own) Dot(device.reach.colour(ink))
    }
}

/** How a computer stands, at the corner of its tile. The ring of the card's ground keeps it apart from that. */
@Composable
private fun BoxScope.Dot(colour: Color) = Box(Modifier.align(Alignment.TopEnd).offset(3.dp, (-3).dp).size(15.dp).background(ink.layer, CircleShape).padding(2.5.dp)
    .background(colour, CircleShape))

@Composable
private fun BoxScope.Plus() = Box(Modifier.align(Alignment.TopEnd).offset(4.dp, (-4).dp).size(22.dp).background(ink.layer, CircleShape).padding(2.dp)
    .background(Brand.blue, CircleShape), contentAlignment = Alignment.Center) { Glyph(G.Plus, tint = Brand.onBlue, size = 13.dp) }

private const val BESIDE = 6f

/** How long a line needs to grow, and one that goes to fade, in milliseconds. */
private const val COMES = 240
private const val GOES = 160
