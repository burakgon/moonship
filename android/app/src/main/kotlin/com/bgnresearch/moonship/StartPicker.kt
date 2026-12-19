package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentModel
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.PlanReading

/** The words of the chip of a new workspace: the model, then in the second ink the effort and the profile's name ("Opus 5.5",
 * "High · Work"); the agent's name where no model is named; "Terminal" for a Terminal only. */
internal data class StartChip(val main: String, val dim: String) {
    companion object {
        fun words(profile: AgentProfile?, agent: String, chosen: ModelPick, models: List<AgentModel>?, words: Words): StartChip {
            if (agent.isEmpty()) return StartChip(words(R.string.terminal, emptyArray()), "")
            profile ?: return StartChip(AgentProgram.named(agent)?.label ?: agent, "")
            val model = if (chosen.id.isEmpty()) profile.program.label else models?.firstOrNull { it.id == chosen.id }?.title ?: chosen.id
            val effort = if (chosen.effort.isEmpty()) "" else effortName(chosen.effort)
            return StartChip(model, listOf(effort, profile.account).filter { it.isNotEmpty() }.joinToString(" · "))
        }

        /** What TalkBack hears after the profile's title: its words, then what the plan has left in the row's words. */
        fun spoken(words: StartChip, left: String?) = listOf(words.main, words.dim, left.orEmpty()).filter { it.isNotEmpty() }.joinToString(", ")
    }
}

/** Who does a new workspace, on a computer of profiles: the profile's tile, the model, the effort and the profile's name, and
 * what its plan has left; a press opens the picker. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun StartChipButton(form: StartForm) {
    val host = form.host
    val say = appWords()
    val profile = form.profile
    val words = StartChip.words(profile, form.agent, form.choice, host.modelLists[profile?.agent ?: ""], say)
    val left = profile?.let { host.planLeft(it, say) } ?: PlanLeft.None
    val name = if (form.agent.isEmpty()) t(R.string.terminal) else profile?.title ?: words.main
    val value = StartChip.spoken(words, profile?.let { PlanWords.row(host.reading(it), say)?.first })
    val keyboard = LocalSoftwareKeyboardController.current
    val focus = LocalFocusManager.current
    Row(Modifier.heightIn(min = 42.dp).clip(RoundedCornerShape(14.dp)).background(ink.group)
        .clickable(role = Role.Button) { keyboard?.hide(); focus.clearFocus(); form.choosing = true }
        .semantics(mergeDescendants = true) {
            contentDescription = name
            stateDescription = value
        }.testTag("new-agent").padding(start = 10.dp, end = 13.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        AgentTile(profile?.program, 22.dp)
        // At the largest text the words wrap, the chip growing taller, so that the profile's name is never cut.
        if (largeText) FlowRow(Modifier.weight(1f, fill = false).padding(vertical = 6.dp).clearAndSetSemantics {},
            horizontalArrangement = Arrangement.spacedBy(7.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            Text(words.main, color = ink.text, fontSize = 16.sp)
            if (words.dim.isNotEmpty()) Text(words.dim, color = ink.muted, fontSize = 16.sp)
        } else Row(Modifier.weight(1f, fill = false).clearAndSetSemantics {}, horizontalArrangement = Arrangement.spacedBy(7.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Text(words.main, color = ink.text, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false))
            if (words.dim.isNotEmpty()) Text(words.dim, color = ink.muted, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false))
        }
        PlanRing(left, 18.dp)
        Sign(S.Down, tint = ink.quiet, size = 13.dp)
    }
}

/** The picker of a new workspace, over its sheet: every profile of the computer with what its plan has left, and a Terminal
 * only; under them what the one chosen starts with; at its foot that profile's windows. What is chosen is kept at once; Done,
 * a pull down or Back put it away; nothing goes to the computer until the workspace starts. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun StartPicker(form: StartForm) {
    val host = form.host
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val profile = form.profile
    // A hidden profile is offered by no picker; one chosen already stays in sight.
    val profiles = host.agentProfiles.orEmpty().filter { !it.hidden || it.id == profile?.id }
    val say = appWords()
    LaunchedEffect(host) { host.readPlans() }
    LaunchedEffect(host, profile?.program) { profile?.program?.let { host.readModels(it) } }
    ModalBottomSheet(onDismissRequest = { form.choosing = false }, sheetState = state, containerColor = ink.sheet, contentColor = ink.text,
        sheetMaxWidth = 560.dp, modifier = Modifier.sheetEdge().testTag("picker-sheet")) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(t(R.string.start_with), Modifier.weight(1f).semantics { heading() }, color = ink.text, fontSize = 17.sp,
                fontWeight = FontWeight.SemiBold, maxLines = 2)
            val done = t(R.string.done)
            Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { form.choosing = false }
                .semantics { contentDescription = done }.testTag("picker-done").padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                Text(done, color = ink.tint, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            }
        }
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 18.dp)) {
            SheetLabel(t(R.string.picker_agent), Modifier.padding(top = 0.dp))
            for (row in profiles) PickerRow(host, row, profile?.id == row.id, say) {
                // Another profile starts at its own model; the same keeps what was chosen.
                if (profile?.id != row.id) form.model = null
                form.says = null
                form.agent = row.id
            }
            PickerTerminal(profile == null) {
                form.says = null
                form.agent = ""
                form.model = null
            }
            if (profile != null) {
                val choices = ProfileChoices(profile, host.modelLists[profile.agent], t(R.string.new_tab_default))
                ProfileStartsWith(choices, form.choice, "new-model" to "new-effort") { form.model = it; form.says = null }
                PickerFoot(host.reading(profile), profile.program)
            }
        }
    }
}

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
    val resets = usedUp?.takeIf { it > 0 }?.let { ResetWords.at(it, System.currentTimeMillis(), clock.zone, clock.locale, clock.hours24, ending = false) }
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

@Composable
private fun PickerTerminal(chosen: Boolean, choose: () -> Unit) {
    val name = t(R.string.picker_terminal_only)
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button, onClick = choose)
        .semantics(mergeDescendants = true) { selected = chosen }.testTag("picker-terminal").padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically) {
        AgentTile(null, 26.dp)
        Spacer(Modifier.width(12.dp))
        Text(name, Modifier.weight(1f), color = ink.text, fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium)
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

/** The chosen profile's windows in a line of small meters, or its problem's sentence. */
@Composable
private fun PickerFoot(reading: PlanReading?, agent: AgentProgram) {
    val sentence = PlanProblem.sentence(reading, agent, appWords())
    if (sentence == null && reading?.windows.isNullOrEmpty()) return
    if (sentence == null && reading?.problem != null) return
    Column(Modifier.fillMaxWidth().testTag("picker-meters")) {
        Box(Modifier.padding(top = 16.dp, bottom = 10.dp).fillMaxWidth().height(1.dp).background(ink.rule))
        PlanMeters(reading, agent, Modifier.padding(horizontal = 4.dp))
    }
}
