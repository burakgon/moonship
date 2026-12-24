package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram

/** A row of a group whose value is a menu of the platform: its name, and at its right the value with the menu's sign. At the
 * largest text the value goes under its name. Each choice has the tag `[tag]-[id]`, `[tag]-default` for the empty one. One that takes no
 * choice now says [why] under it, where that is told. */
@Composable
internal fun MenuRow(name: String, value: String, choices: List<MenuChoice>, chosen: String, tag: String, locked: Boolean = false,
    why: String? = null, choose: (String) -> Unit) {
    if (why != null) Column {
        MenuValue(name, value, choices, chosen, tag, locked, choose)
        Text(why, Modifier.padding(bottom = 12.dp).testTag("$tag-why"), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
    } else MenuValue(name, value, choices, chosen, tag, locked, choose)
}

@Composable
private fun MenuValue(name: String, value: String, choices: List<MenuChoice>, chosen: String, tag: String, locked: Boolean, choose: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    val able = !locked && choices.size > 1
    Box {
        val press = Modifier.clickable(enabled = able, role = Role.DropdownList) { focus.clearFocus(); open = true }
        val sign = @Composable { Sign(S.UpDown, Modifier.alpha(if (locked) 0f else 1f), tint = ink.quiet, size = 14.dp) }
        if (largeText) Column(Modifier.fillMaxWidth().heightIn(min = 46.dp).then(press).testTag(tag).semantics(mergeDescendants = true) {}
            .padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(name, color = ink.text, fontSize = 16.5.sp)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(value, Modifier.weight(1f, fill = false), color = ink.muted, fontSize = 16.5.sp)
                sign()
            }
        } else Row(Modifier.fillMaxWidth().heightIn(min = 46.dp).then(press).testTag(tag).semantics(mergeDescendants = true) {},
            verticalAlignment = Alignment.CenterVertically) {
            Text(name, Modifier.padding(end = 12.dp), color = ink.text, fontSize = 16.5.sp, maxLines = 1)
            Text(value, Modifier.weight(1f), color = ink.muted, fontSize = 16.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.End)
            Spacer(Modifier.width(6.dp))
            sign()
        }
        Box(Modifier.align(Alignment.BottomEnd)) {
            Menu(open, { open = false }) {
                for (choice in choices) DropdownMenuItem(text = {
                    Column {
                        Text(choice.title)
                        if (choice.why != null) Text(choice.why, fontSize = 14.sp, lineHeight = 19.sp)
                    }
                }, onClick = { open = false; choose(choice.id) }, enabled = choice.why == null, modifier = Modifier.testTag(tag + "-" + choice.id.ifEmpty { "default" }),
                    trailingIcon = { if (choice.id == chosen) Glyph(G.Check, tint = ink.tint, size = 18.dp) })
            }
        }
    }
}

/** "Starts with": the model and the effort, each a menu of the platform, in one group. No Effort row where the model chosen has none, and nothing is said of that. */
@Composable
internal fun StartsWithRows(
    models: List<MenuChoice>, model: String, modelValue: String, chooseModel: (String) -> Unit,
    efforts: List<MenuChoice>, effort: String, effortValue: String, chooseEffort: (String) -> Unit,
    modelLocked: Boolean = false, effortLocked: Boolean = false, modelWhy: String? = null, effortWhy: String? = null, tags: Pair<String, String>,
) {
    Column(Modifier.fillMaxWidth()) {
        SheetLabel(t(R.string.starts_with))
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(ink.group).padding(horizontal = 14.dp)) {
            MenuRow(t(R.string.new_tab_model), modelValue, models, model, tags.first, modelLocked, modelWhy, chooseModel)
            if (efforts.isNotEmpty() || effortWhy != null) {
                Box(Modifier.fillMaxWidth().height(1.dp).background(ink.rule))
                MenuRow(t(R.string.new_tab_effort), effortValue, efforts, effort, tags.second, effortLocked, effortWhy, chooseEffort)
            }
        }
    }
}

/** The head of a form of the picker: the agent's tile, its name, and the profile's in the second ink. */
@Composable
internal fun ProfileHead(program: AgentProgram, profile: String, modifier: Modifier = Modifier) {
    Row(modifier.semantics(mergeDescendants = true) { heading() }, verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        AgentTile(program, 30.dp)
        Text(program.label, color = ink.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        if (profile.isNotEmpty()) Text(profile, Modifier.weight(1f, fill = false), color = ink.muted, fontSize = 16.sp, maxLines = 1,
            overflow = TextOverflow.Ellipsis)
    }
}

/** The profile, as people read it after the agent's name: its name, else what follows the `@` of its id; none for the agent
 * as it is. */
internal val AgentProfile.account get() = name.ifEmpty { slug }

/** [line] with the profile's arguments, which stand after [lead] characters, in the code font, a little smaller so that
 * both sit as one line. */
internal fun codeAfter(line: String, lead: Int): AnnotatedString = buildAnnotatedString {
    append(line)
    if (lead in 0 until line.length) addStyle(SpanStyle(fontFamily = FontFamily.Monospace, fontSize = 0.94.em), lead, line.length)
}

/** The main button of a sheet: white on the dark inks, dark on the light, its words bold; faint while it cannot be pressed,
 * turning while what it asked is on its way. One for every start, as 0.25's sheet drew it. */
@Composable
internal fun MainButton(label: String, tag: String, ready: Boolean, busy: Boolean = false, modifier: Modifier = Modifier, press: () -> Unit) {
    Box(modifier.fillMaxWidth().heightIn(min = 50.dp).clip(RoundedCornerShape(17.dp))
        .background(if (ready) ink.text else ink.text.copy(alpha = .2f))
        .clickable(enabled = ready, role = Role.Button, onClick = press)
        .semantics { contentDescription = label }.testTag(tag), contentAlignment = Alignment.Center) {
        if (busy) androidx.compose.material3.CircularProgressIndicator(Modifier.size(20.dp), color = ink.base, strokeWidth = 2.dp)
        else Text(label, color = ink.base, fontWeight = FontWeight.SemiBold, fontSize = 17.sp)
    }
}
