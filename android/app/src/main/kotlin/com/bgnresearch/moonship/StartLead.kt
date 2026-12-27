package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.OneRow
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.Voice
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.keepsFocus
import com.bgnresearch.moonship.kit.lit
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.tells

/* The head of new work: the three ways to begin, and under them what it is for, on which computer and in which folder, with the one sentence that says what is so of it. Each of
 * these is in sight whatever is chosen, in the same place, and a press on it chooses another one. */

private val StartKind.tag get() = "new-workspace-kind-" + name.lowercase()

/** The three ways to begin: side by side, or in a [menu] where the letters are too large for that or the room too low. */
@Composable
internal fun StartKinds(page: StartFront, kind: StartKind, menu: Boolean, modifier: Modifier = Modifier) {
    val name = t(R.string.start_kinds)
    if (menu) {
        var open by remember { mutableStateOf(false) }
        val told = t(kind.words)
        Box(modifier) {
            Row(Modifier.heightIn(min = Measure.target).clip(CircleShape).background(Plane.field).clickable(role = Role.DropdownList) { open = true }.semantics {
                contentDescription = name
                stateDescription = told
            }.tagged("new-workspace-kind").padding(horizontal = Measure.margin), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                Text(told, Modifier.weight(1f, false).clearAndSetSemantics {}, color = ink.text, style = Type.row.copy(fontWeight = FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Glyph(G.ChevronDown, tint = ink.muted, size = 14.dp.grown())
            }
            MenuPopup(open, { open = false }, head = true) { group { for (one in page.kinds) item(t(one.words), tag = one.tag, chosen = one == kind) { page.kind(one) } } }
        }
        return
    }
    OneRow {
        Box(modifier.fillMaxWidth().heightIn(min = Measure.target).selectableGroup().semantics { contentDescription = name }.tagged("new-workspace-kind"), contentAlignment = Alignment.Center) {
            Row(Modifier.fillMaxWidth().height(36.dp).background(Plane.field, CircleShape)) {}
            Row(Modifier.fillMaxWidth().padding(horizontal = 2.dp)) {
                for (one in page.kinds) {
                    val chosen = one == kind
                    val press = remember { MutableInteractionSource() }
                    val tint = if (chosen) ink.text else ink.muted
                    Box(Modifier.weight(1f).height(Measure.target).selectable(chosen, press, null, role = Role.RadioButton) { page.kind(one) }.tagged(one.tag), contentAlignment = Alignment.Center) {
                        Box(Modifier.fillMaxWidth().height(32.dp).clip(CircleShape).background(if (!chosen) Color.Transparent else if (ink.dark) ink.text.copy(alpha = .14f) else Color.White)
                            .indication(press, LocalIndication.current).padding(horizontal = 6.dp), contentAlignment = Alignment.Center) {
                            BasicText(t(one.words), style = Type.second.copy(fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium), color = { tint }, overflow = TextOverflow.Ellipsis,
                                maxLines = 1, softWrap = false, autoSize = remember { TextAutoSize.StepBased(Type.second.fontSize * .7f, Type.second.fontSize, .5.sp) })
                        }
                    }
                }
            }
        }
    }
}

/** What the work is for: its sign and its name, the computer, the folder, and the sentence. Where the room is [low] there is one line of it, with the ways to begin before it. */
@Composable
internal fun StartLead(page: StartFront, view: StartView, hands: StartHands, low: Boolean, modifier: Modifier = Modifier) {
    val host = view.there?.let { page.fleet.lookup(it.id) }
    if (low) return OneRow {
        Row(modifier.fillMaxWidth().heightIn(min = Measure.target).padding(horizontal = Measure.margin), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            StartKinds(page, view.kind, menu = true)
            Box(Modifier.weight(1f, false)) { Named(page, view, hands, Type.heading) }
            if (view.kind != StartKind.None) Box(Modifier.weight(1f, false)) { OnComputer(page, view) }
        }
    }
    val words = StartTells(appWords(), LocalConfiguration.current.locales[0])
    Row(modifier.fillMaxWidth().padding(horizontal = Measure.margin), Arrangement.spacedBy(Measure.margin)) {
        // Large words have all of the width.
        if (!largeText) StartSign(view.tile, host, 44.dp)
        Column(Modifier.weight(1f)) {
            Named(page, view, hands, NAME)
            if (view.kind != StartKind.None) OnComputer(page, view)
            Goes(view, hands)
            Says(page, view, hands, words)
        }
    }
}

/** The name of what is chosen. */
private val NAME = Type.title.copy(fontSize = 21.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold)
/** How high a line of the head is at least: a press beside its words is one on them. */
private val LINE = 28.dp

// Its name.

@Composable
private fun Named(page: StartFront, view: StartView, hands: StartHands, style: androidx.compose.ui.text.TextStyle) {
    if (view.own != null) return OwnName(page, view, style)
    if (view.kind == StartKind.New) return NameField(page, style)
    // Without a project it is the computer that is large: that is all there is to choose.
    if (view.kind == StartKind.None) return Computers(page, view, "new-workspace-name") { Lead(visibleText(view.name), style, ink.text) }
    val none = view.name.isEmpty()
    val change = t(R.string.start_change_project)
    Box(Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = change, role = Role.Button) { hands.list() }.tagged("new-workspace-name")) {
        Lead(if (none) t(R.string.start_step_choose) else visibleText(view.name), style, if (none) ink.muted else ink.text)
    }
}

/** The folder of a conversation itself that becomes its project. Behind its name are the others that it made. */
@Composable
private fun OwnName(page: StartFront, view: StartView, style: androidx.compose.ui.text.TextStyle) {
    val all = view.turn?.look?.own.orEmpty()
    val name = visibleText(view.name)
    if (all.size < 2) return Box(Modifier.tagged("new-workspace-name")) { Lead(name, style, ink.text, more = false) }
    var open by remember { mutableStateOf(false) }
    val change = t(R.string.start_change_folder)
    val (works, made) = all.partition { it.works }
    val heading = t(R.string.turn_where_made)
    val now = t(R.string.turn_where_works)
    Box {
        Box(Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = change, role = Role.DropdownList) { open = true }.tagged("new-workspace-name")) { Lead(name, style, ink.text) }
        MenuPopup(open, { open = false }, head = true) {
            fun rows(of: List<com.bgnresearch.moonship.bridge.TurnLook.Own>, heading: String) = group(heading) {
                for (one in of) item(visibleText(one.name), tag = "new-workspace-own-" + one.name, note = visibleText(abbreviate(one.folder.over)), chosen = one.folder == view.own?.folder) { page.own(one.folder) }
            }
            if (works.isNotEmpty()) rows(works, now)
            if (made.isNotEmpty()) rows(made, heading)
        }
    }
}

@Composable
private fun Lead(name: String, style: androidx.compose.ui.text.TextStyle, tint: Color, more: Boolean = true) =
    Row(Modifier.heightIn(min = 32.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        // Of a long name both ends tell it from others that begin alike.
        if (largeText) NameText(name, Modifier.weight(1f, false), tint, style, maxLines = 2)
        else Text(name, Modifier.weight(1f, false), color = tint, style = style, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        if (more) Glyph(G.ChevronDown, tint = ink.muted, size = 16.dp.grown())
    }

/** What a new project is called. Return goes on to the words. */
@Composable
private fun NameField(page: StartFront, style: androidx.compose.ui.text.TextStyle) {
    val field = page.draft.name
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val hint = t(R.string.start_name)
    val shape = RoundedCornerShape(11.dp)
    KeyboardOnCall(page.nameCalls, focus, called = page::nameCalled)
    // Its words stand in line with those under them, and its edge outside of that.
    BasicTextField(field, Modifier.outside(if (largeText) 0.dp else INSET).fillMaxWidth().keepsFocus(field, asks = false, focus) {
        focused = it
        page.fields(StartFront.Field.Name, it)
    }.onPreviewKeyEvent { key ->
        if (key.key != Key.Enter && key.key != Key.NumPadEnter) return@onPreviewKeyEvent false
        if (key.type == KeyEventType.KeyDown && key.nativeKeyEvent.repeatCount == 0) page.nameDone()
        true
    }.semantics { contentDescription = hint }.tagged("new-workspace-project-name"), textStyle = style.copy(color = ink.text), cursorBrush = SolidColor(Brand.blue),
        lineLimits = TextFieldLineLimits.SingleLine, keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = if (page.stays) ImeAction.Done else ImeAction.Next), onKeyboardAction = { page.nameDone() },
        decorator = { words ->
            Box(Modifier.fillMaxWidth().heightIn(min = 34.dp.grown()).background(Plane.field, shape).then(if (focused) Modifier.border(1.5.dp, Brand.blue, shape) else Modifier)
                .padding(horizontal = INSET, vertical = 4.dp), contentAlignment = Alignment.CenterStart) {
                if (field.text.isEmpty()) Text(hint, color = ink.muted, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
                words()
            }
        })
}

/** From the edge of the field to its words. */
private val INSET = 11.dp

/** Begins so much before the place it has, and is as much wider. */
private fun Modifier.outside(by: Dp) = layout { content, limits ->
    val more = by.roundToPx()
    val placed = content.measure(limits.copy(maxWidth = limits.maxWidth + more, minWidth = 0))
    layout(placed.width - more, placed.height) { placed.placeRelative(-more, 0) }
}

// Where it goes.

/** The computer, brighter where that is another one than the one in front. */
@Composable
private fun OnComputer(page: StartFront, view: StartView) {
    if (page.stays) {
        val told = t(R.string.start_computer, visibleText(view.there?.name.orEmpty()))
        return Box(Modifier.semantics(mergeDescendants = true) { contentDescription = told }.tagged("new-workspace-computer")) {
            Box(Modifier.clearAndSetSemantics {}) { Line(G.Monitor, visibleText(view.there?.name.orEmpty()), ink.muted) }
        }
    }
    val other = view.there != null && view.there?.id != page.fleet.selected?.id
    Computers(page, view, "new-workspace-computer") {
        Line(G.Monitor, visibleText(view.there?.name.orEmpty()), if (other) ink.text else ink.muted, more = true)
    }
}

/** Whatever says the computer opens the menu of all of them, each with what it means to go on there. */
@Composable
private fun Computers(page: StartFront, view: StartView, tag: String, content: @Composable () -> Unit) {
    var open by remember { mutableStateOf(false) }
    val told = t(R.string.start_computer, visibleText(view.there?.name.orEmpty()))
    val change = t(R.string.start_change_computer)
    val locale = LocalConfiguration.current.locales[0]
    Box {
        Box(Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = change, role = Role.DropdownList) { open = true }.semantics(mergeDescendants = true) { contentDescription = told }.tagged(tag)) {
            Box(Modifier.clearAndSetSemantics {}) { content() }
        }
        MenuPopup(open, { open = false }, head = true) { computerRows(page, view, locale) }
    }
}

private fun MenuRows.computerRows(page: StartFront, view: StartView, locale: java.util.Locale) {
    val tells = StartTells({ key, values -> t(key, *values) }, locale)
    val rows = view.computers()
    group {
        for ((at, one) in rows.withIndex()) item(visibleText(one.name), tag = "new-workspace-on-" + one.id + if (rows.take(at).any { it.id == one.id }) "-$at" else "", note = one.means?.let(tells::say),
            chosen = one.chosen, enabled = one.enabled) { page.computer(one) }
    }
    group { item(t(R.string.add_computer_menu), G.Plus, "new-workspace-on-add") { page.fleet.open(Panel.Add) } }
}

/** The folder. Of one that is made the one over it can be chosen, and its room is kept while its computer has not said where that is. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Goes(view: StartView, hands: StartHands) {
    val where = view.where
    if (where == null) return if (view.waits) Box(Modifier.heightIn(min = LINE)) else Unit
    val over = where.over?.let { visibleText(abbreviate(it)) }
    if (over == null) {
        // The home folder is the whole of what is said there: "~" would name nothing.
        val path = visibleText(abbreviate(where.rest).takeUnless { it == "~" } ?: where.rest)
        val told = t(R.string.start_folder, path)
        return Box(Modifier.semantics(mergeDescendants = true) { contentDescription = told }.tagged("new-workspace-path")) { Box(Modifier.clearAndSetSemantics {}) { Line(null, path, ink.muted) } }
    }
    val leaf = visibleText(where.rest).ifEmpty { "…" }
    val told = t(R.string.start_folder, "$over/$leaf")
    val change = t(R.string.start_change_folder)
    FlowRow(Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = change, role = Role.Button) { hands.path() }.semantics(mergeDescendants = true) { contentDescription = told }.tagged("new-workspace-path"),
        horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Box(Modifier.clearAndSetSemantics {}) { Line(null, over, ink.muted, more = true) }
        Box(Modifier.weight(1f, false).clearAndSetSemantics {}) { Line(null, "/$leaf", ink.muted) }
    }
}

@Composable
private fun Line(sign: G?, words: String, tint: Color, more: Boolean = false) = Row(Modifier.heightIn(min = LINE), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
    if (sign != null) Glyph(sign, tint = tint, size = 15.dp.grown())
    if (largeText) NameText(words, Modifier.weight(1f, false), tint, maxLines = 3)
    else Text(words, Modifier.weight(1f, false), color = tint, style = Type.row, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
    if (more) Glyph(G.ChevronDown, tint = ink.muted, size = 14.dp.grown())
}

// What is so of it.

/** The sentence, which is read out as it changes and lights up where the button did nothing because of it; how far a clone is; and what can be done besides. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Says(page: StartFront, view: StartView, hands: StartHands, tells: StartTells) {
    val says = view.says
    val sentence = says.sentence?.let(tells::say).orEmpty()
    val voice = remember { Voice() }
    val light = lit(page.hints, voice, sentence)
    val over = ink.text
    val shape = 8.dp
    Box(Modifier.heightIn(min = LINE).drawBehind {
        val around = 6.dp.toPx()
        if (light.value > 0) drawRoundRect(over, Offset(-around, 0f), Size(size.width + around * 2, size.height), CornerRadius(shape.toPx()), alpha = light.value * .16f)
    }, contentAlignment = Alignment.CenterStart) {
        if (sentence.isNotEmpty()) Text(sentence, Modifier.padding(vertical = 4.dp).tells(sentence, voice = voice).tagged("new-workspace-says"), color = if (says.bad) ink.danger else ink.muted, style = Type.row)
    }
    says.percent?.let { Far(it) }
    if (says.acts.isNotEmpty()) FlowRow(Modifier.padding(top = 4.dp), Arrangement.spacedBy(Measure.gap)) {
        for (act in says.acts) Act(tells.say(act), "new-workspace-act-" + act.tag) { hands.act(act, view, sentence) }
    }
}

private val StartAct.tag get() = when (this) {
    StartAct.Stop -> "stop"
    StartAct.Details -> "details"
    StartAct.Publish -> "publish"
    StartAct.AlreadyThere -> "there"
    StartAct.InstallGit -> "install-git"
    is StartAct.SwitchTo -> "switch"
    is StartAct.CloneHere -> "clone-here"
}

/** What can be done beside a sentence, in as many letters as it needs; [close]: with something to press right over it, so that a finger's height is its own. */
@Composable
internal fun Act(words: String, tag: String, able: Boolean = true, close: Boolean = false, press: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(Modifier.heightIn(min = if (close || largeText) Measure.target else 40.dp).clickable(source, null, able, role = Role.Button, onClick = press).tagged(tag), contentAlignment = Alignment.Center) {
        Box(Modifier.heightIn(min = 32.dp).clip(RoundedCornerShape(16.dp)).background(Plane.field).indication(source, LocalIndication.current).padding(horizontal = 14.dp, vertical = 6.dp), contentAlignment = Alignment.Center) {
            Text(words, color = if (able) ink.text else ink.quiet, style = Type.second.copy(fontWeight = FontWeight.Medium))
        }
    }
}

/** How far a clone is, as its server tells it; [wide]: over as much of the row as there is. */
@Composable
internal fun Far(percent: Int, modifier: Modifier = Modifier, wide: Boolean = false) = Row(modifier.heightIn(min = 24.dp).semantics(mergeDescendants = true) { progressBarRangeInfo = ProgressBarRangeInfo(percent / 100f, 0f..1f) },
    Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    Box((if (wide) Modifier.weight(1f).widthIn(max = 240.dp) else Modifier.width(120.dp)).height(4.dp).clip(CircleShape).background(ink.text.copy(alpha = .12f))) { Box(Modifier.fillMaxHeight().fillMaxWidth(percent / 100f).background(Brand.blue, CircleShape)) }
    Text(t(R.string.start_percent, percent), Modifier.clearAndSetSemantics {}, color = ink.muted, style = Type.second)
}

// Its sign.

/** The sign beside what is chosen: that of a project, letters in a dashed edge for what is not there yet, or what kind of thing it is. */
@Composable
internal fun StartSign(tile: StartTile, host: Computer?, size: Dp) {
    val shape = RoundedCornerShape(size * .29f)
    when (tile) {
        is StartTile.Project -> Tile(tile.row.project, host?.hueOf(tile.row.root) ?: hue(tile.row.project), size, tile.row.mark)
        is StartTile.Folder -> Tile(tile.name, hue(tile.name), size)
        is StartTile.Soon -> Dashed(size) {
            val small = (size.value * .4f / LocalDensity.current.fontScale).sp
            Text(letters(tile.name), color = ink.muted, maxLines = 1, fontSize = small, lineHeight = small, fontWeight = FontWeight.SemiBold, letterSpacing = (-.3).sp)
        }
        StartTile.New -> Dashed(size) { Glyph(G.Plus, tint = ink.muted, size = size * .46f) }
        StartTile.Computer -> Box(Modifier.size(size).background(Brand.blue.copy(alpha = if (ink.dark) .26f else .13f), shape), contentAlignment = Alignment.Center) { Glyph(G.Monitor, tint = Brand.word, size = size * .48f) }
        StartTile.Nothing -> Box(Modifier.size(size).background(Plane.field, shape), contentAlignment = Alignment.Center) { Glyph(G.Folder, tint = ink.muted, size = size * .48f) }
    }
}

/** The colour a project takes by its name, for what is none yet. */
private fun hue(name: String) = ((fnv(name) shr 8) % 8u).toInt()

@Composable
private fun Dashed(size: Dp, content: @Composable () -> Unit) {
    val edge = ink.quiet.copy(alpha = .7f)
    Box(Modifier.size(size).drawBehind {
        val thick = 1.5.dp.toPx()
        drawRoundRect(edge, Offset(thick / 2, thick / 2), Size(this.size.width - thick, this.size.height - thick), CornerRadius(size.toPx() * .29f - thick / 2),
            Stroke(thick, cap = StrokeCap.Round, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 5.dp.toPx()))))
    }.clearAndSetSemantics {}, contentAlignment = Alignment.Center) { content() }
}
