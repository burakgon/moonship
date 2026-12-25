package com.bgnresearch.moonship

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
private fun Sky(centerX: Float = 0.5f, centerY: Float = 0.29f) {
    val accent = ink.tint
    val dark = ink.dark
    Canvas(Modifier.fillMaxSize()) {
        val anchor = Offset(size.width * centerX, size.height * centerY)
        val dawn = (if (dark) Color(0xFF6876FF) else Color(0xFF8595FF)).copy(alpha = if (dark) 0.24f else 0.21f)
        val padding = 90.dp.toPx()
        drawRect(
            Brush.radialGradient(listOf(dawn, Color.Transparent), center = anchor, radius = 398.dp.toPx()),
            Offset(-padding, -padding), Size(size.width + 2 * padding, size.height + 2 * padding),
        )
        for (i in 0 until 116) {
            val x = ((i * i * 307 + i * 43) % 997) / 997f
            val y = ((i * 79 + 23) % 163) / 163f
            val point = Offset(size.width * x, size.height * y)
            val radius = if (i % 11 == 0) 1.1.dp else 0.68.dp
            drawCircle(accent.copy(alpha = if (y < 0.48) 0.44f else 0.12f), radius.toPx(), point)
        }
        rotate(-21f, anchor) {
            for (distance in listOf(155, 223, 329, 457)) {
                val radius = distance.dp.toPx()
                drawOval(
                    accent.copy(alpha = if (distance == 155) 0.15f else 0.095f),
                    anchor - Offset(radius, radius * 0.38f), Size(radius * 2f, radius * 0.76f),
                    style = Stroke(width = 0.8.dp.toPx()),
                )
            }
        }
    }
}

@Composable
private fun Brand(short: Boolean, compact: Boolean = false) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        val width = if (compact) 118.dp else if (short) 156.dp else 250.dp
        Image(
            painterResource(R.drawable.moonship_mark), null,
            Modifier.size(width, width * 0.54f).wrapContentSize(unbounded = true).requiredSize(width),
        )
        Spacer(Modifier.height(if (short) 4.dp else 14.dp))
        Text("Moonship", Modifier.semantics { heading() }, fontSize = if (largeText) 30.sp else if (compact) 34.sp else 39.sp,
            lineHeight = if (largeText || compact) 38.sp else 46.sp, fontWeight = FontWeight.Bold, letterSpacing = (-1.25).sp)
        Spacer(Modifier.height(if (compact) 4.dp else 9.dp))
        Text(
            t(R.string.start_pair), Modifier.widthIn(max = 328.dp).padding(horizontal = 8.dp),
            color = ink.muted, fontSize = if (compact) 15.sp else 17.sp,
            lineHeight = if (compact) 20.sp else 24.sp, textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun NewConnection(fleet: Fleet, compact: Boolean = false) {
    // The two ways that need no more than the computer's code come first.
    var other by remember { mutableStateOf(false) }
    Action(t(R.string.pair_scan), icon = G.ScanQrCode, modifier = Modifier.testTag("welcome-pair")) {
        fleet.open(Pairing(scanner = true))
    }
    Action(t(R.string.pair_paste), icon = G.TextCursorInput, secondary = true, modifier = Modifier.testTag("paste-card")) {
        fleet.open(Pairing())
    }
    if (!other) TextButton({ other = true }, Modifier.fillMaxWidth().testTag("pair-another-way")) { Text(t(R.string.pair_another_way)) }
    else Group {
        Detail(t(R.string.discover_title), Modifier.testTag("welcome-discover"),
            subtitle = if (compact) null else t(R.string.discover_hint), icon = G.Wifi,
        ) { fleet.open(DiscoveryPage(fleet)) }
        Rule()
        Detail(t(R.string.net_way_address), Modifier.testTag("sign-in-ssh"), subtitle = if (compact) null else t(R.string.net_way_address_hint), icon = G.LogIn) {
            fleet.open(Address())
        }
    }
}

@Composable
internal fun Welcome(fleet: Fleet) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val sideBySide = maxWidth > 720.dp && (maxHeight < 620.dp || maxWidth >= 900.dp) && !largeText
        val short = maxHeight < 716.dp || largeText
        val compact = maxHeight < 636.dp || largeText
        val height = maxHeight
        Sky(if (sideBySide) 0.27f else 0.5f, if (sideBySide) 0.4f else if (short) 0.26f else 0.29f)
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.Center) {
            if (sideBySide) {
                Row(
                    Modifier.widthIn(max = 1060.dp).fillMaxWidth().heightIn(min = height)
                        .padding(horizontal = 44.dp, vertical = 48.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(46.dp),
                ) {
                    Box(Modifier.weight(1f)) { Brand(height < 460.dp) }
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(13.dp)) {
                        NewConnection(fleet)
                    }
                }
            } else {
                Column(
                    Modifier.widthIn(max = 454.dp).fillMaxWidth().heightIn(min = height)
                        .padding(horizontal = if (largeText) 16.dp else 24.dp, vertical = if (compact) 14.dp else 38.dp),
                    verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Brand(short, compact)
                    Spacer(Modifier.height(if (compact) 14.dp else if (short) 28.dp else 30.dp))
                    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(if (compact) 10.dp else 14.dp)) {
                        NewConnection(fleet, compact = compact)
                    }
                }
            }
        }
        Tool(G.Settings, t(R.string.settings), Modifier.align(Alignment.TopEnd).padding(10.dp),
            color = ink.muted) { fleet.open(Panel.Settings) }
    }
}

@Composable
internal fun Add(fleet: Fleet) {
    Page(t(R.string.add_computer), fleet::back) {
        NewConnection(fleet)
    }
}
