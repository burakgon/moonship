package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PlanReading
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** "+" of a computer with Moonship: each agent as it is set up there, with what a press starts and what its plan has left,
 * started at once by a press or asked first; then a Terminal, Resume… and the Browser. Over the workspace it was opened from. */
internal class NewTab(val host: Computer) : Panel, Overlay {
    /** The start asked first, of one profile; none while the list is seen. */
    var options by mutableStateOf<StartOptions?>(null)
}

/** What the page that asks first holds for one start of a profile. */
internal class StartOptions(val profile: AgentProfile, chat: Boolean) {
    var chosen by mutableStateOf<ModelPick?>(null)
    var chat by mutableStateOf(chat)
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
        } else AskedFirst(fleet, sheet, page)
    }
}

@Composable
private fun NewTabList(fleet: Fleet, sheet: NewTab, chat: Boolean, form: (Boolean) -> Unit) {
    val host = sheet.host
    val profiles = host.agentProfiles
    val say = appWords()
    fun go(then: () -> Unit) {
        if (fleet.panel === sheet) fleet.back()
        then()
    }
    // A hardware keyboard begins at what the project was last started with, as "+" does on the computer; nothing is drawn
    // differently for it, and nothing moves.
    val last = remember(host) { host.lastStarted(host.projects.active?.folder).profile }
    val first = remember { FocusRequester() }
    val input = LocalInputModeManager.current
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(top = 4.dp, bottom = 12.dp)) {
        val agents = host.installedAgents
        if (!profiles.isNullOrEmpty() || profiles == null && agents.isNotEmpty()) {
            AgentsHeading(host.chatsFromPlus, chat, form)
            if (profiles != null) for (profile in profiles) ProfileRow(host, profile, say, first.takeIf { profile.id == last },
                press = { go { host.launchWords(AgentStarts.press(profile, chat, host.canChat(profile.program))) } },
                options = { sheet.options = StartOptions(profile, chat && host.canChat(profile.program)) })
            else for (agent in agents) Plain("new-tab-agent-" + agent.command, agent.label, { AgentTile(agent, 30.dp) }, Modifier) {
                // As 0.24 started it: by its own word as a chat, else as its tab.
                go { if (chat && host.canChat(agent)) host.launchWords(AgentStarts.earlier(agent, true, true)) else host.launch(agent) }
            }
            Box(Modifier.padding(horizontal = 20.dp, vertical = 6.dp).fillMaxWidth().height(1.dp).background(ink.rule))
        }
        Plain("launch-shell", t(R.string.terminal), { Glyph(G.SquareTerminal, tint = ink.muted, size = 22.dp) }) {
            go { host.projects.newTerminal(fleet) }
        }
        if (host.conversations.able) Plain("launch-resume", t(R.string.resume_menu), { Glyph(G.RotateCcwClock, tint = ink.muted, size = 22.dp) }) {
            go { fleet.resume(host) }
        }
        Plain("launch-browser", t(R.string.browser), { Glyph(G.Globe, tint = ink.muted, size = 22.dp) }) {
            go { fleet.open(BrowserPage(host)) }
        }
    }
    LaunchedEffect(last) { if (last != null && input.inputMode == InputMode.Keyboard) runCatching { first.requestFocus() } }
}

/** A row of one line: a sign in the list's column of signs, and its name. */
@Composable
private fun Plain(tag: String, name: String, sign: @Composable () -> Unit, modifier: Modifier = Modifier, press: () -> Unit) {
    Row(modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button, onClick = press).testTag(tag)
        .padding(start = 20.dp, end = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(30.dp), contentAlignment = Alignment.Center) { sign() }
        Spacer(Modifier.width(14.dp))
        Text(name, fontSize = 17.sp, lineHeight = 22.sp, color = ink.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

/** "Agents", and how they open from here where one of them can be a chat. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AgentsHeading(chats: Boolean, chat: Boolean, form: (Boolean) -> Unit) {
    FlowRow(Modifier.fillMaxWidth().padding(start = 20.dp, end = 16.dp, top = 6.dp, bottom = 4.dp),
        horizontalArrangement = Arrangement.SpaceBetween, verticalArrangement = Arrangement.spacedBy(6.dp),
        itemVerticalAlignment = Alignment.CenterVertically) {
        Text(t(R.string.new_tab_agents).uppercase(LocalConfiguration.current.locales[0] ?: Locale.getDefault()),
            Modifier.padding(end = 12.dp).semantics { heading() }, color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold,
            letterSpacing = .5.sp)
        if (chats) FormControl(t(R.string.new_tab_open_agents_as), "new-tab-form", chat, choose = form)
    }
}

/** Chat | Terminal: the platform's segmented control, as wide as its words or as the sheet. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun FormControl(label: String, tag: String, chat: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true, wide: Boolean = false,
    choose: (Boolean) -> Unit) {
    val colors = SegmentedButtonDefaults.colors(
        activeContainerColor = ink.text.copy(alpha = .12f), activeContentColor = ink.text, activeBorderColor = ink.hairline,
        inactiveContainerColor = Color.Transparent, inactiveContentColor = ink.muted, inactiveBorderColor = ink.hairline,
    )
    SingleChoiceSegmentedButtonRow(modifier.then(if (wide) Modifier.fillMaxWidth() else Modifier).testTag(tag)
        .semantics { contentDescription = label }) {
        for ((at, value) in listOf(true, false).withIndex()) SegmentedButton(selected = chat == value, onClick = { choose(value) },
            shape = SegmentedButtonDefaults.itemShape(at, 2), colors = colors, enabled = enabled, icon = {},
            modifier = Modifier.heightIn(min = if (wide) 42.dp else 36.dp).then(if (wide) Modifier.weight(1f) else Modifier)
                .testTag(tag + if (value) "-chat" else "-terminal")) {
            Text(t(if (value) R.string.new_tab_chat else R.string.terminal), fontSize = if (wide) 15.sp else 14.sp,
                fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
    }
}

/** A profile: its tile, the agent's name and the profile's after it, under them what a press starts; at its end what its plan
 * has left, and the button that asks first. At the largest text what is left goes under the name, and the button stays a
 * press of its own. One signed out is drawn faint. A reading that comes later moves nothing: while it is asked, the ring's
 * track and the room of its percentage stand. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ProfileRow(host: Computer, profile: AgentProfile, say: Words, first: FocusRequester?, press: () -> Unit, options: () -> Unit) {
    val reading = host.reading(profile)
    val left = host.planLeft(profile, say)
    val starts = AgentStarts.pressStarts(profile, reading, host.modelLists[profile.agent], say)
    val value = AgentStarts.spoken(PlanWords.row(reading, say)?.first, left, starts)
    val faint = if (reading?.problem == PlanReading.Problem.SignedOut) .5f else 1f
    val tall = largeText
    val label = t(R.string.new_tab_options, profile.title)
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), verticalAlignment = Alignment.CenterVertically) {
        // Said as one: its name, then what its plan has left and what it starts. Each part has a tag for the flows alone.
        Row(Modifier.weight(1f).heightIn(min = 60.dp).then(if (first != null) Modifier.focusRequester(first) else Modifier)
            .clickable(role = Role.Button, onClick = press).testTag("new-tab-profile-" + profile.id)
            .semantics(mergeDescendants = true) {
                contentDescription = profile.title
                stateDescription = value
            }.padding(start = 20.dp, end = 6.dp, top = if (tall) 8.dp else 6.dp, bottom = if (tall) 8.dp else 6.dp),
            verticalAlignment = Alignment.CenterVertically) {
            AgentTile(profile.program, 30.dp, Modifier.alpha(faint))
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f).clearAndSetSemantics {}) {
                FlowRow(Modifier.alpha(faint).testTag("new-tab-name-" + profile.id), horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                    Text(profile.program.label, color = ink.text, fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                    if (profile.account.isNotEmpty()) Text(profile.account, color = ink.muted, fontSize = 17.sp, lineHeight = 22.sp, maxLines = 1,
                        overflow = TextOverflow.Ellipsis)
                }
                Text(starts, Modifier.testTag("new-tab-starts-" + profile.id), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp,
                    maxLines = if (tall) 2 else 1, overflow = TextOverflow.Ellipsis)
                if (tall) PlanShare(left, Modifier.padding(top = 4.dp).testTag("new-tab-plan-" + profile.id))
            }
            if (!tall) {
                Spacer(Modifier.width(8.dp))
                PlanShare(left, Modifier.testTag("new-tab-plan-" + profile.id).clearAndSetSemantics {})
            }
        }
        Box(Modifier.width(44.dp).fillMaxHeight().clickable(role = Role.Button, onClick = options)
            .semantics { contentDescription = label }.testTag("new-tab-options-" + profile.id), contentAlignment = Alignment.Center) {
            Glyph(G.SlidersHorizontal, tint = ink.muted, size = 21.dp)
        }
        Spacer(Modifier.width(10.dp))
    }
}

/** Asked first: one start of a profile with a model and an effort of its own, the profile's arguments, its plan window by
 * window, and Open, as a chat or in a Terminal, always in sight, also with nothing changed. */
@Composable
private fun AskedFirst(fleet: Fleet, sheet: NewTab, page: StartOptions) {
    val host = sheet.host
    val profile = page.profile
    val program = profile.program
    LaunchedEffect(page) { host.readModels(program) }
    val choices = ProfileChoices(profile, host.modelLists[profile.agent], t(R.string.new_tab_default))
    val chosen = page.chosen ?: AgentStarts.own(profile, choices.hasModels)
    val canChat = host.canChat(program)
    val chat = page.chat && canChat
    Column(Modifier.fillMaxWidth().imePadding()) {
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 14.dp, end = 20.dp), verticalAlignment = Alignment.CenterVertically) {
            val back = t(R.string.back)
            Box(Modifier.size(40.dp).clip(CircleShape).background(ink.text.copy(alpha = if (ink.dark) .1f else .06f))
                .clickable(role = Role.Button) { sheet.options = null }.semantics { contentDescription = back }.testTag("new-tab-back"),
                contentAlignment = Alignment.Center) {
                Sign(S.Back, tint = ink.text, size = 22.dp)
            }
            Spacer(Modifier.width(12.dp))
            ProfileHead(program, profile.account, Modifier.weight(1f))
        }
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
            ProfileStartsWith(choices, chosen) { page.chosen = it; page.refusal = null }
            PlanSection(host.reading(profile), program, host.clockNow, Modifier.testTag("new-tab-plan"))
            Spacer(Modifier.height(8.dp))
        }
        Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 10.dp, bottom = 14.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            // The computer's refusal, in its words: the sheet stays.
            page.refusal?.let {
                Text(said(it), Modifier.testTag("new-tab-refusal"), color = ink.danger, fontSize = 13.sp, lineHeight = 18.sp)
            }
            if (canChat) FormControl(t(R.string.new_tab_open_as), "new-tab-open-as", chat, enabled = !page.sending, wide = true) {
                page.chat = it; page.refusal = null
            }
            val open = t(R.string.open)
            val ready = host.interactive && !page.sending
            Box(Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(RoundedCornerShape(18.dp))
                .background(if (ready) ink.text else ink.text.copy(alpha = .2f))
                .clickable(enabled = ready, role = Role.Button) { begin(fleet, sheet, page, AgentStarts.options(profile, chat, chosen, choices.hasModels)) }
                .semantics { contentDescription = open }.testTag("new-tab-start"), contentAlignment = Alignment.Center) {
                if (page.sending) CircularProgressIndicator(Modifier.size(20.dp), color = ink.base, strokeWidth = 2.dp)
                else Text(open, color = ink.base, fontWeight = FontWeight.SemiBold, fontSize = 17.sp)
            }
        }
    }
}

/** Starts it with [words], the sheet up while it is on its way; it closes once the computer said yes, and says the computer's
 * sentence over Open where it refused. */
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
