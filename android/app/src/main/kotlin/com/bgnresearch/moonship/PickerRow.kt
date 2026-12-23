package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.PlanReading

/** A profile: its tile, the agent's and the profile's names, what its plan has left, and a check where it is the one chosen. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PickerRow(host: Computer, profile: AgentProfile, chosen: Boolean, say: Words, choose: () -> Unit) {
    val reading = host.reading(profile)
    val left = host.planLeft(profile, say)
    val faint = if (reading?.problem == PlanReading.Problem.SignedOut) .5f else 1f
    val tall = largeText
    val value = listOf(PlanWords.row(reading, say)?.first ?: (left as? PlanLeft.Said)?.words.orEmpty(), profile.arguments.trim())
        .filter { it.isNotEmpty() }.joinToString(", ")
    // The profile's own arguments, which go with every start; what the one chosen starts with is under the list.
    val arguments = profile.arguments.trim()
    // A used-up plan says when it starts anew, in red, and what starts in its place (0.29).
    val usedUp = host.usedUp(profile)
    val instead = usedUp?.let { host.startsInstead(profile) }
    val clock = planClock(System.currentTimeMillis() / 1000)
    val resets = usedUp?.takeIf { it > 0 }?.let { ResetWords.at(it, System.currentTimeMillis(), clock.zone, clock.locale, ending = false) }
    val outWords = when {
        usedUp == null -> null
        resets != null && instead != null -> t(R.string.picker_until_instead, resets, instead.title)
        resets != null -> t(R.string.picker_until, resets)
        instead != null -> t(R.string.picker_instead, instead.title)
        else -> null
    }
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button, onClick = choose)
        .semantics(mergeDescendants = true) {
            contentDescription = profile.title
            stateDescription = value
            selected = chosen
        }.testTag("picker-" + profile.id).padding(vertical = if (tall) 6.dp else 4.dp), verticalAlignment = Alignment.CenterVertically) {
        AgentTile(profile.program, 26.dp, Modifier.alpha(faint))
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f).clearAndSetSemantics {}, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            FlowRow(Modifier.alpha(faint), horizontalArrangement = Arrangement.spacedBy(7.dp), verticalArrangement = Arrangement.Center) {
                Text(profile.program.label, color = ink.text, fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                ProfileDot(profile, Modifier.align(Alignment.CenterVertically))
                if (profile.account.isNotEmpty()) Text(profile.account, color = ink.muted, fontSize = 17.sp, lineHeight = 22.sp, maxLines = 1,
                    overflow = TextOverflow.Ellipsis)
            }
            if (arguments.isNotEmpty()) Text(codeAfter(arguments, 0), Modifier.testTag("picker-arguments-" + profile.id), color = ink.muted,
                fontSize = 14.sp, lineHeight = 19.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (outWords != null) Text(outWords, Modifier.testTag("picker-out-" + profile.id), color = ink.danger, fontSize = 14.sp,
                lineHeight = 19.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (tall) PlanShare(left)
        }
        if (!tall) {
            Spacer(Modifier.width(8.dp))
            PlanShare(left, Modifier.testTag("picker-plan-" + profile.id).clearAndSetSemantics {})
        }
        Check(chosen)
    }
}

/** The mark of the one chosen; its room stands on every row. */
@Composable
private fun Check(chosen: Boolean) {
    Box(Modifier.padding(start = 8.dp).width(22.dp), contentAlignment = Alignment.Center) {
        if (chosen) Glyph(G.Check, tint = ink.tint, size = 20.dp)
    }
}
