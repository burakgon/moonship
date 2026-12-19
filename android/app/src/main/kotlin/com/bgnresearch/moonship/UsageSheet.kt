package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.PlanReading
import kotlinx.coroutines.launch

/** What a computer's heading and its Usage sheet show of its profiles. */
internal object UsageList {
    /** One profile for each reading (0.27): profiles that are one reading are shown once, named by the profile the others
     * read as, else by the first of them. */
    fun readings(profiles: List<AgentProfile>): List<AgentProfile> =
        profiles.distinctBy { it.usageOf }.map { first -> profiles.firstOrNull { it.id == first.usageOf } ?: first }

    /** The profiles whose plan has windows to show, one for each reading, in the computer's order. [plans] by reading. */
    fun shown(profiles: List<AgentProfile>, plans: Map<String, PlanReading>): List<AgentProfile> =
        readings(profiles).filter { plans[it.usageOf]?.let { reading -> reading.problem == null && reading.windows.isNotEmpty() } == true }

    /** The heading's rings: of the profiles shown, the first four. */
    fun rings(profiles: List<AgentProfile>, plans: Map<String, PlanReading>): List<AgentProfile> =
        shown(profiles, plans).filter { plans[it.usageOf]?.shown != null }.take(4)

    /** One quiet sentence for the profiles left out that can say why: one signed out, one on its own key. */
    fun leftOut(profiles: List<AgentProfile>, plans: Map<String, PlanReading>, words: Words): String =
        readings(profiles).mapNotNull { profile ->
            when (plans[profile.usageOf]?.problem) {
                PlanReading.Problem.SignedOut -> words(R.string.usage_signed_out, arrayOf(profile.title))
                PlanReading.Problem.Unsupported -> if (profile.program == AgentProgram.Pi || profile.program == AgentProgram.OpenCode)
                    words(R.string.plan_own_key_sentence, arrayOf(profile.title)) else null
                else -> null
            }
        }.joinToString(" ")

    /** When the oldest of the readings shown was read: the age the sheet says is never younger than any of them. */
    fun read(shown: List<AgentProfile>, plans: Map<String, PlanReading>): Long? = shown.mapNotNull { plans[it.usageOf]?.read }.minOrNull()
}

/** The rings in a computer's heading: one for each profile whose plan has a reading, in a capsule that opens its Usage sheet.
 * Nothing where none has one, or the computer is not connected. */
@Composable
internal fun HeadingRings(host: Computer, open: Boolean, press: () -> Unit) {
    val profiles = host.agentProfiles ?: return
    if (!host.online) return
    val rings = UsageList.rings(profiles, host.plans)
    if (rings.isEmpty()) return
    val say = appWords()
    val label = t(R.string.usage)
    val value = rings.joinToString("; ") { listOf(it.title, PlanWords.row(host.reading(it), say)?.first.orEmpty()).joinToString(", ") }
    Row(Modifier.heightIn(min = 34.dp).clip(CircleShape).background(if (open) ink.group else androidx.compose.ui.graphics.Color.Transparent)
        .clickable(role = Role.Button, onClick = press)
        .semantics(mergeDescendants = true) {
            contentDescription = label
            stateDescription = value
        }.testTag("usage-rings").padding(start = 10.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        for (profile in rings) PlanRing(host.planLeft(profile, say), 15.dp)
    }
}

/** Usage: every profile of a computer with what each window of its plan has left, how old that is, and a way to ask anew. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
internal fun UsageSheet(host: Computer, close: () -> Unit) {
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val profiles = host.agentProfiles.orEmpty()
    val shown = UsageList.shown(profiles, host.plans)
    val say = appWords()
    val fine = UsageList.leftOut(profiles, host.plans, say)
    ModalBottomSheet(onDismissRequest = close, sheetState = state, containerColor = ink.sheet, contentColor = ink.text, sheetMaxWidth = 560.dp,
        modifier = Modifier.sheetEdge().testTag("usage-sheet")) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 20.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            val age = UsageList.read(shown, host.plans)?.let { ReadingAge.words(it, host.clockNow, say) }
            val title = t(R.string.usage)
            val where = listOfNotNull(host.profile.name, age).joinToString(" · ")
            // At the largest text where the computer is and how old its readings are stand under the title, whole.
            FlowRow(Modifier.weight(1f).semantics(mergeDescendants = true) { heading() }.testTag("usage-age"),
                horizontalArrangement = Arrangement.spacedBy(10.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                Text(title, color = ink.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                Text(where, color = ink.muted, fontSize = 15.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Refresh(host)
        }
        // One set of columns for every plan: the bars of all of them start and end in one place.
        val clock = planClock(host.clockNow)
        val lines = shown.associate { profile ->
            profile.id to host.reading(profile)?.windows.orEmpty().map { LimitLine.of(it, clock.now, say, clock.zone, clock.locale, clock.hours24) }
        }
        val all = lines.values.flatten()
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 18.dp)) {
            shown.forEachIndexed { index, profile ->
                if (index > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(ink.rule))
                Block(host, profile, lines[profile.id].orEmpty(), all)
            }
            if (fine.isNotEmpty()) Text(fine, Modifier.padding(start = 4.dp, end = 4.dp, top = 10.dp).testTag("usage-left-out"),
                color = ink.quiet, fontSize = 13.sp, lineHeight = 18.sp)
        }
    }
}

/** Asks every profile anew, the computer not answering from what it read a moment ago; turning while it is asked. */
@Composable
private fun Refresh(host: Computer) {
    val asking = host.askingPlans.isNotEmpty()
    val label = t(R.string.refresh)
    val able = !asking && host.interactive
    Box(Modifier.size(44.dp).clip(CircleShape).clickable(enabled = able, role = Role.Button) { host.scope.launch { host.readPlans(fresh = true) } }
        .semantics { contentDescription = label }.testTag("usage-refresh"), contentAlignment = Alignment.Center) {
        if (asking) CircularProgressIndicator(Modifier.size(18.dp), color = ink.muted, strokeWidth = 2.dp)
        else Sign(S.Refresh, tint = if (able) ink.text else ink.quiet, size = 20.dp)
    }
}

/** A profile: its tile, the agent's and the profile's names and the plan's name at the right, then a row for each window, in
 * the columns of [all] the plans shown. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Block(host: Computer, profile: AgentProfile, lines: List<LimitLine>, all: List<LimitLine>) {
    val reading = host.reading(profile)
    Column(Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 8.dp).testTag("usage-" + profile.id), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) { heading() }, verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            AgentTile(profile.program, 22.dp)
            FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(profile.program.label, color = ink.text, fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                if (profile.account.isNotEmpty()) Text(profile.account, color = ink.muted, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            val plan = reading?.plan.orEmpty()
            if (plan.isNotEmpty()) Text(plan, color = ink.quiet, fontSize = 14.sp, maxLines = 1)
        }
        LimitRows(lines, columns = all)
    }
}
