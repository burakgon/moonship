package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PlanReading
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** "+" of a computer with Moonship: a Terminal, each agent as it is set up there with what its plan has left, Resume… and
 * the Browser; a profile's options for one start on its second page. Over the workspace it was opened from. */
internal class NewTab(val host: Computer) : Panel, Overlay {
    /** The options open of one profile, by its id; none while the list is seen. */
    var options by mutableStateOf<StartOptions?>(null)
}

/** What the options page holds for one start of a profile. */
internal class StartOptions(val profile: AgentProfile, chat: Boolean) {
    var chosen by mutableStateOf<ModelPick?>(null)
    var chat by mutableStateOf(chat)
    val arguments = TextFieldState()
    var sending by mutableStateOf(false)
    var refusal by mutableStateOf<String?>(null)
}

private const val FORM = "new-tab-chat"

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun NewTabSheet(fleet: Fleet, sheet: NewTab) {
    val host = sheet.host
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val prefs = fleet.settings.file
    // How agents open from here, remembered on this phone; a chat to begin with.
    var chat by remember { mutableStateOf(prefs.getBoolean(FORM, true)) }
    val page = sheet.options
    ModalBottomSheet(onDismissRequest = { if (fleet.panel === sheet) fleet.back() }, sheetState = state, containerColor = ink.card,
        contentColor = ink.text, sheetMaxWidth = 560.dp,
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = page == null),
        modifier = Modifier.testTag("new-tab-sheet").semantics { paneTitle = fleet.app.getString(R.string.new_tab_here) }) {
        // Asked while it is seen: a file changed by hand, what each plan has left, and what each profile's model is called.
        LaunchedEffect(sheet) {
            launch { host.readProfiles() }
            launch { host.readPlans() }
        }
        val named = host.agentProfiles.orEmpty().filter { it.model.isNotEmpty() }.map { it.program }.toSet()
        LaunchedEffect(named) { for (program in named) launch { host.readModels(program) } }
        BackHandler(page != null) { sheet.options = null }
        if (page == null) NewTabList(fleet, sheet, chat) {
            chat = it
            prefs.edit { putBoolean(FORM, it) }
        } else StartOptionsPage(fleet, sheet, page)
    }
}

/** The ink a plan's reading is said in. */
private val PlanInk.color: Color @Composable get() = when (this) {
    PlanInk.Second -> ink.muted
    PlanInk.Waiting -> ink.warning
    PlanInk.Failed -> ink.danger
    PlanInk.Third -> ink.quiet
}

/** The app's words for a plan's reading. */
@Composable
private fun words(): Words {
    val context = LocalContext.current
    LocalConfiguration.current
    return { id, values -> context.getString(id, *values) }
}

@Composable
private fun NewTabList(fleet: Fleet, sheet: NewTab, chat: Boolean, form: (Boolean) -> Unit) {
    val host = sheet.host
    val profiles = host.agentProfiles
    val say = words()
    fun go(then: () -> Unit) {
        if (fleet.panel === sheet) fleet.back()
        then()
    }
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 12.dp)) {
        Plain("launch-shell", t(R.string.terminal), { Glyph(G.SquareTerminal, tint = ink.muted, size = 20.dp) }) {
            go { host.projects.newTerminal(fleet) }
        }
        val agents = host.installedAgents
        if (!profiles.isNullOrEmpty() || profiles == null && agents.isNotEmpty()) {
            AgentsHeading(host.chatsFromPlus, chat, form)
            if (profiles != null) for (profile in profiles) ProfileRow(host, profile, say,
                press = { go { host.launchWords(AgentStarts.press(profile, chat, host.canChat(profile.program))) } },
                options = { sheet.options = StartOptions(profile, chat && host.canChat(profile.program)) })
            else for (agent in agents) Plain("new-tab-agent-" + agent.command, agent.label, { MakerMark(agent, 20.dp, ink.muted) }) {
                // As 0.24 started it: by its own word as a chat, else as its tab.
                go { if (chat && host.canChat(agent)) host.launchWords(AgentStarts.earlier(agent, true, true)) else host.launch(agent) }
            }
        }
        if (host.conversations.able) Plain("launch-resume", t(R.string.resume_menu), { Glyph(G.RotateCcwClock, tint = ink.muted, size = 20.dp) }) {
            go { fleet.resume(host) }
        }
        Plain("launch-browser", t(R.string.browser), { Glyph(G.Globe, tint = ink.muted, size = 20.dp) }) {
            go { fleet.open(BrowserPage(host)) }
        }
    }
}

/** A row of one line: a sign in the list's column of signs, and its name. */
@Composable
private fun Plain(tag: String, name: String, sign: @Composable () -> Unit, press: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button, onClick = press).testTag(tag)
        .padding(start = 20.dp, end = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(30.dp), contentAlignment = Alignment.Center) { sign() }
        Spacer(Modifier.width(12.dp))
        Text(name, fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.Medium, color = ink.text, maxLines = 2,
            overflow = TextOverflow.Ellipsis)
    }
}

/** "Agents", and how they open from here where one of them can be a chat. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AgentsHeading(chats: Boolean, chat: Boolean, form: (Boolean) -> Unit) {
    FlowRow(Modifier.fillMaxWidth().padding(start = 20.dp, end = 16.dp, top = 10.dp, bottom = 4.dp),
        horizontalArrangement = Arrangement.SpaceBetween, verticalArrangement = Arrangement.spacedBy(6.dp),
        itemVerticalAlignment = Alignment.CenterVertically) {
        Text(t(R.string.new_tab_agents), Modifier.padding(end = 12.dp).semantics { heading() }, color = ink.muted,
            style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.Medium)
        if (chats) FormControl(t(R.string.new_tab_open_agents_as), "new-tab-form", chat, choose = form)
    }
}

/** Chat | Terminal. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FormControl(label: String, tag: String, chat: Boolean, enabled: Boolean = true, choose: (Boolean) -> Unit) {
    val colors = SegmentedButtonDefaults.colors(
        activeContainerColor = ink.text.copy(alpha = .12f), activeContentColor = ink.text, activeBorderColor = ink.hairline,
        inactiveContainerColor = Color.Transparent, inactiveContentColor = ink.muted, inactiveBorderColor = ink.hairline,
    )
    SingleChoiceSegmentedButtonRow(Modifier.testTag(tag).semantics { contentDescription = label }) {
        for ((at, value) in listOf(true, false).withIndex()) SegmentedButton(selected = chat == value, onClick = { choose(value) },
            shape = SegmentedButtonDefaults.itemShape(at, 2), colors = colors, enabled = enabled, icon = {},
            modifier = Modifier.heightIn(min = 36.dp).testTag(tag + if (value) "-chat" else "-terminal")) {
            Text(t(if (value) R.string.new_tab_chat else R.string.terminal), fontSize = 14.sp, maxLines = 1)
        }
    }
}

/** A profile: its mark and title, what its plan has left and what it starts with under it, and its options at the end. A
 * reading that comes later moves nothing: an agent whose plan is asked keeps its second line, blank until then; one whose
 * plan is never asked and that names no model has none, its name centred in a row of the same height. */
@Composable
private fun ProfileRow(host: Computer, profile: AgentProfile, say: Words, press: () -> Unit, options: () -> Unit) {
    val model = host.startsWith(profile)
    val plan = PlanWords.row(host.plans[profile.id], say)
    val label = t(R.string.new_tab_options, profile.title)
    val value = listOf(plan?.first.orEmpty(), model).filter { it.isNotEmpty() }.joinToString(", ")
    val second = AgentStarts.secondLine(profile)
    // Every row as tall as one with two lines, whether it has a second line or not.
    val tall = with(LocalDensity.current) { (NAME.lineHeight.toDp() + LINE.lineHeight.toDp()) } + 12.dp
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min).heightIn(min = maxOf(60.dp, tall)), verticalAlignment = Alignment.CenterVertically) {
        // Said as one: its name, then what its plan has left and what it starts with. Each part has a tag for the flows alone.
        Row(Modifier.weight(1f).fillMaxHeight().testTag("new-tab-profile-" + profile.id).clickable(role = Role.Button, onClick = press)
            .semantics(mergeDescendants = true) {
                contentDescription = profile.title
                stateDescription = value
                role = Role.Button
                onClick { press(); true }
            }.padding(start = 20.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(30.dp).clearAndSetSemantics {}, contentAlignment = Alignment.Center) { MakerMark(profile.program, 20.dp, ink.muted) }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Box(Modifier.testTag("new-tab-name-" + profile.id).clearAndSetSemantics {}) {
                    Text(profile.title, style = NAME, fontWeight = FontWeight.Medium, color = ink.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (second) SecondLine(profile.id, plan, model)
            }
        }
        Box(Modifier.width(44.dp).fillMaxHeight().clickable(role = Role.Button, onClick = options)
            .semantics { contentDescription = label }.testTag("new-tab-options-" + profile.id), contentAlignment = Alignment.Center) {
            Glyph(G.SlidersHorizontal, tint = ink.quiet, size = 20.dp)
        }
        Spacer(Modifier.width(8.dp))
    }
}

private val NAME = TextStyle(fontSize = 16.sp, lineHeight = 21.sp)
private val LINE = TextStyle(fontSize = 14.sp, lineHeight = 19.sp)

/** Under the name: what the plan has left in its ink, then what the profile starts with in the second ink. The model gives
 * way, never the plan. Laid out also while empty, so that words that come later move nothing. */
@Composable
private fun SecondLine(id: String, plan: Pair<String, PlanInk>?, model: String) {
    Row(verticalAlignment = Alignment.Top) {
        if (plan != null) Box(Modifier.testTag("new-tab-plan-$id").clearAndSetSemantics {}) {
            Text(plan.first, style = LINE, color = plan.second.color, maxLines = 2)
        }
        val starts = if (plan != null && model.isNotEmpty()) " · $model" else model
        Box(Modifier.weight(1f, fill = false).then(if (model.isEmpty()) Modifier else Modifier.testTag("new-tab-starts-$id")).clearAndSetSemantics {}) {
            Text(starts.ifEmpty { if (plan == null) " " else "" }, style = LINE, color = ink.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** The options of one start of a profile: its plan window by window, a model and an effort, a chat or a Terminal, and
 * arguments of its own. */
@Composable
private fun StartOptionsPage(fleet: Fleet, sheet: NewTab, page: StartOptions) {
    val host = sheet.host
    val profile = page.profile
    val program = profile.program
    LaunchedEffect(page) { host.readModels(program) }
    val catalog = host.modelLists[profile.agent]
    val models = catalog.orEmpty()
    val hasModels = catalog?.isNotEmpty() ?: true
    val own = AgentStarts.own(profile, hasModels)
    val chosen = page.chosen ?: own
    val canChat = host.canChat(program)
    val chat = page.chat && canChat
    val takes = AgentStarts.takesArguments(profile, chat)
    val focus = LocalFocusManager.current
    Column(Modifier.fillMaxWidth().imePadding()) {
        Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Round(S.Back, t(R.string.back), Modifier.testTag("new-tab-back"), tint = ink.text) { sheet.options = null }
            Text(profile.title, Modifier.weight(1f).padding(start = 4.dp, end = 12.dp).semantics { heading() }, fontSize = 17.sp,
                fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            host.plans[profile.id]?.let { PlanPart(it) }
            Setting(t(R.string.new_tab_model)) {
                val title = models.firstOrNull { it.id == chosen.id }?.title ?: chosen.id.ifEmpty { t(R.string.new_tab_default) }
                Picker(title, "new-tab-model") { close ->
                    Item(t(R.string.new_tab_default), chosen.id.isEmpty(), "new-tab-model-default") {
                        close(); page.chosen = AgentStarts.pick(models, chosen, "")
                    }
                    for (model in models) Item(model.title, chosen.id == model.id, "new-tab-model-" + model.id) {
                        close(); page.chosen = AgentStarts.pick(models, chosen, model.id, program)
                    }
                    if (profile.model.isNotEmpty() && models.none { it.id == profile.model }) Item(profile.model,
                        chosen.id == profile.model, "new-tab-model-" + profile.model) { close(); page.chosen = ModelPick(profile.model) }
                }
            }
            val model = models.firstOrNull { it.id == chosen.id }
            val levels = model?.efforts.orEmpty()
            if (levels.isNotEmpty()) Setting(t(R.string.new_tab_effort)) {
                Picker(if (chosen.effort.isEmpty()) t(R.string.new_tab_default) else effortName(chosen.effort), "new-tab-effort") { close ->
                    if (AgentStarts.effortDefault(program, model)) Item(t(R.string.new_tab_default), chosen.effort.isEmpty(), "new-tab-effort-default") {
                        close(); page.chosen = chosen.copy(effort = "")
                    }
                    for (level in levels) Item(effortName(level), chosen.effort == level, "new-tab-effort-$level") {
                        close(); page.chosen = chosen.copy(effort = level)
                    }
                }
            }
            if (canChat) Setting(t(R.string.new_tab_open_as)) {
                FormControl(t(R.string.new_tab_open_as), "new-tab-open-as", chat, enabled = !page.sending) { page.chat = it; page.refusal = null }
            }
            Arguments(page, profile, takes)
        }
        val start = t(R.string.start)
        val ready = host.interactive && !page.sending
        Box(Modifier.padding(start = 18.dp, end = 18.dp, top = 10.dp, bottom = 14.dp).fillMaxWidth().heightIn(min = 50.dp)
            .clip(RoundedCornerShape(17.dp)).background(if (ready) ink.text else ink.text.copy(alpha = .2f))
            .clickable(enabled = ready, role = Role.Button) {
                focus.clearFocus()
                begin(fleet, sheet, page, AgentStarts.options(profile, chat, chosen, hasModels,
                    page.arguments.text.toString().takeIf { takes }.orEmpty()))
            }
            .semantics { contentDescription = start }.testTag("new-tab-start"), contentAlignment = Alignment.Center) {
            if (page.sending) CircularProgressIndicator(Modifier.size(20.dp), color = ink.base, strokeWidth = 2.dp)
            else Text(start, color = ink.base, fontWeight = FontWeight.SemiBold, fontSize = 17.sp)
        }
    }
}

/** Starts it with [words], the sheet up while it is on its way; it closes once the computer said yes, and says the computer's
 * sentence under the arguments where it refused. */
private fun begin(fleet: Fleet, sheet: NewTab, page: StartOptions, words: List<String>) {
    val host = sheet.host
    val session = host.selectedSession ?: return
    page.sending = true
    page.refusal = null
    host.scope.launch {
        try {
            val id = host.openWords(words, session)
            // What was chosen is the profile's own from now on.
            host.scope.launch { host.projects.refresh() }
            if (fleet.panel === sheet) fleet.back()
            host.selectOpened(id)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            page.refusal = (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
                ?: host.app.getString(error.projectMessage())
        } finally {
            page.sending = false
        }
    }
}

/** Every window of the plan on a line of its own, the row's first; the plan's name before them. Signed out: one line. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PlanPart(reading: PlanReading) {
    if (reading.problem == PlanReading.Problem.Other) return
    val say = words()
    val context = LocalContext.current
    val locale = LocalConfiguration.current.locales[0] ?: Locale.getDefault()
    val hours24 = android.text.format.DateFormat.is24HourFormat(context)
    val now = remember(reading) { System.currentTimeMillis() }
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp).testTag("new-tab-plan"),
        verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (reading.problem == PlanReading.Problem.SignedOut) {
            Text(t(R.string.new_tab_signed_out), color = ink.muted, fontSize = 15.sp, lineHeight = 20.sp)
            return@Column
        }
        if (reading.plan.isNotEmpty()) Text(reading.plan, color = ink.quiet, fontSize = 15.sp, lineHeight = 20.sp)
        for (window in reading.ordered) {
            val left = PlanWords.left(window, say) { ResetWords.at(it, now, TimeZone.getDefault(), locale, hours24) }
            FlowRow(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.SpaceBetween,
                itemVerticalAlignment = Alignment.CenterVertically) {
                Text(PlanWords.name(window, say), Modifier.padding(end = 12.dp), color = ink.text, fontSize = 15.sp, lineHeight = 20.sp)
                Text(left, color = PlanWords.ink(window).color, fontSize = 15.sp, lineHeight = 20.sp)
            }
        }
    }
}

/** A line of the page: its name, and the control at its end; under the name where both do not fit. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Setting(name: String, control: @Composable () -> Unit) {
    FlowRow(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 20.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.SpaceBetween, verticalArrangement = Arrangement.spacedBy(6.dp),
        itemVerticalAlignment = Alignment.CenterVertically) {
        Text(name, Modifier.padding(end = 12.dp), fontSize = 16.sp, color = ink.text)
        control()
    }
}

/** A menu of a line: what is chosen, and what can be. */
@Composable
private fun Picker(chosen: String, tag: String, items: @Composable ColumnScope.(() -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    Box {
        Row(Modifier.heightIn(min = 38.dp).clip(RoundedCornerShape(13.dp)).background(ink.text.copy(alpha = .07f))
            .clickable(role = Role.Button) { focus.clearFocus(); open = true }.testTag(tag).padding(horizontal = 13.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(chosen, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 220.dp))
            Sign(S.Down, tint = ink.quiet, size = 12.dp)
        }
        Menu(open, { open = false }) { items { open = false } }
    }
}

@Composable
private fun Item(name: String, chosen: Boolean, tag: String, choose: () -> Unit) {
    DropdownMenuItem(text = { Text(name) }, onClick = choose, modifier = Modifier.testTag(tag),
        trailingIcon = { if (chosen) Glyph(G.Check, tint = ink.tint, size = 18.dp) })
}

/** One line of arguments as they are typed, passed on as they are: a fixed-width face, no correction, no capitals. */
@Composable
private fun Arguments(page: StartOptions, profile: AgentProfile, takes: Boolean) {
    val label = t(R.string.new_tab_arguments)
    // A refusal is of the words it was given.
    LaunchedEffect(page) { snapshotFlow { page.arguments.text.toString() }.collect { page.refusal = null } }
    Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(label, fontSize = 16.sp, color = ink.text)
        val style = TextStyle(color = ink.text, fontSize = 15.sp, lineHeight = 20.sp, fontFamily = FontFamily.Monospace)
        BasicTextField(page.arguments, Modifier.fillMaxWidth().clip(RoundedCornerShape(11.dp))
            .background(ink.text.copy(alpha = if (takes) .07f else .035f)).semantics { contentDescription = label }
            .testTag("new-tab-arguments").alpha(if (takes) 1f else .5f), enabled = takes && !page.sending,
            textStyle = style, cursorBrush = SolidColor(ink.tint), lineLimits = TextFieldLineLimits.SingleLine,
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false,
                keyboardType = KeyboardType.Ascii, imeAction = ImeAction.Done),
            decorator = { field ->
                Box(Modifier.padding(horizontal = 12.dp, vertical = 11.dp)) {
                    if (page.arguments.text.isEmpty()) Text("--add-dir ../shared", style = style.copy(color = ink.quiet), maxLines = 1)
                    field()
                }
            })
        val note = when {
            !takes -> t(R.string.new_tab_no_arguments, profile.program.label)
            profile.arguments.isNotEmpty() -> t(R.string.new_tab_after_own, profile.arguments)
            else -> null
        }
        if (note != null) Text(note, color = ink.quiet, fontSize = 13.sp, lineHeight = 18.sp)
        page.refusal?.let {
            Text(said(it), Modifier.testTag("new-tab-refusal"), color = ink.danger, fontSize = 13.sp, lineHeight = 18.sp)
        }
    }
}
