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
 * largest text the value goes under its name. Each choice has the tag `[tag]-[id]`, `[tag]-default` for the empty one. */
@Composable
internal fun MenuRow(name: String, value: String, choices: List<MenuChoice>, chosen: String, tag: String, locked: Boolean = false,
    choose: (String) -> Unit) {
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
                for (choice in choices) DropdownMenuItem(text = { Text(choice.title) }, onClick = { open = false; choose(choice.id) },
                    modifier = Modifier.testTag(tag + "-" + choice.id.ifEmpty { "default" }),
                    trailingIcon = { if (choice.id == chosen) Glyph(G.Check, tint = ink.tint, size = 18.dp) })
            }
        }
    }
}

/** "Starts with": the model and the effort, each a menu of the platform, and the profile's own arguments, in one group; under
 * it, where they are, where they are changed. No Effort row where the model chosen has none. The same rows where a start is
 * asked first, in the picker of a new workspace and in a chat that runs. */
@Composable
internal fun StartsWithRows(
    models: List<MenuChoice>, model: String, modelValue: String, chooseModel: (String) -> Unit,
    efforts: List<MenuChoice>, effort: String, effortValue: String, chooseEffort: (String) -> Unit,
    modelLocked: Boolean = false, effortLocked: Boolean = false,
    /** No Model row: an agent with no models to choose. */
    showsModel: Boolean = true,
    /** The profile's arguments; empty: no row. */
    arguments: String = "",
    tags: Pair<String, String> = "new-tab-model" to "new-tab-effort",
) {
    Column(Modifier.fillMaxWidth()) {
        SheetLabel(t(R.string.starts_with))
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(ink.group).padding(horizontal = 14.dp)) {
            val rule = ink.rule
            @Composable fun line() = Box(Modifier.fillMaxWidth().height(1.dp).background(rule))
            if (showsModel) {
                MenuRow(t(R.string.new_tab_model), modelValue, models, model, tags.first, modelLocked, chooseModel)
                if (efforts.isNotEmpty()) {
                    line()
                    MenuRow(t(R.string.new_tab_effort), effortValue, efforts, effort, tags.second, effortLocked, chooseEffort)
                }
            }
            if (arguments.isNotEmpty()) {
                if (showsModel) line()
                ArgumentsRow(arguments)
            }
        }
        if (arguments.isNotEmpty()) Text(t(R.string.arguments_note), Modifier.padding(start = 4.dp, end = 4.dp, top = 7.dp),
            color = ink.quiet, fontSize = 13.sp, lineHeight = 18.sp)
    }
}

/** The profile's arguments, as it starts with them: words, no control. At the largest text they go under the name, whole. */
@Composable
private fun ArgumentsRow(line: String) {
    val name = t(R.string.new_tab_arguments)
    val words = @Composable { modifier: Modifier, whole: Boolean ->
        Text(line, modifier, color = ink.muted, fontSize = 15.sp, fontFamily = FontFamily.Monospace, maxLines = if (whole) Int.MAX_VALUE else 1,
            overflow = if (whole) TextOverflow.Clip else TextOverflow.MiddleEllipsis, textAlign = if (whole) TextAlign.Start else TextAlign.End)
    }
    val spoken = Modifier.testTag("new-tab-arguments").clearAndSetSemantics { contentDescription = name; stateDescription = line }
    if (largeText) Column(Modifier.fillMaxWidth().then(spoken).padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(name, color = ink.text, fontSize = 16.5.sp)
        words(Modifier, true)
    } else Row(Modifier.fillMaxWidth().heightIn(min = 46.dp).then(spoken), verticalAlignment = Alignment.CenterVertically) {
        Text(name, Modifier.padding(end = 12.dp), color = ink.text, fontSize = 16.5.sp, maxLines = 1)
        // In line with the values above it, whose menu's sign stands at the end.
        words(Modifier.weight(1f).padding(end = 20.dp), false)
    }
}

/** "Starts with" for a profile, where a start is asked first and in the picker of a new workspace. */
@Composable
internal fun ProfileStartsWith(choices: ProfileChoices, chosen: ModelPick, tags: Pair<String, String> = "new-tab-model" to "new-tab-effort",
    choose: (ModelPick) -> Unit) {
    val profile = choices.profile
    val arguments = profile.arguments.trim()
    if (!choices.showsModel && arguments.isEmpty()) return
    StartsWithRows(
        choices.modelItems(chosen), chosen.id, choices.modelValue(chosen), { choose(choices.choosing(it, chosen)) },
        choices.effortItems(chosen), chosen.effort, choices.effortValue(chosen), { choose(chosen.copy(effort = it)) },
        showsModel = choices.showsModel, arguments = arguments, tags = tags,
    )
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
