package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.BrowserProfile
import com.bgnresearch.moonship.bridge.BrowserProfiles
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.CardNote
import com.bgnresearch.moonship.kit.CardPress
import com.bgnresearch.moonship.kit.ChoiceRow
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameAlert
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.OnOff
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PageRow
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SwitchRow
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.card
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.toEnd

/* The profiles of a computer's browser on this phone (ADR-0088): the mark at the head of a page's address, whose menu has the page in another one at a press, and the pages that say
 * which agents may use each. */

/** The profiles of a computer's browser: each with the agents that may use it. */
internal class PageProfilesPage(val host: Computer) : Panel { override val subject get() = "page-profiles" to host }

/** One of them: its name and colour, which agents may use it, and which pages open in it. */
internal class PageProfilePage(val host: Computer, val id: String) : Panel { override val subject get() = Triple("page-profile", host, id) }

private val BrowserProfile.hue get() = hue(colour ?: 0)
private fun hue(colour: Int) = Color(0xFF000000 or BrowserProfiles.COLOURS[colour].toLong())

/** What stands for a profile before its name: the first letter of one of the person's on its colour, a head for Default, a hat over glasses for Private. The window draws the same. */
@Composable
internal fun PageProfileMark(profile: BrowserProfile, size: Dp = 22.dp, modifier: Modifier = Modifier) {
    Box(modifier.size(size).then(if (profile.own) Modifier.background(profile.hue, RoundedCornerShape(size * .3f)) else Modifier).clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
        val name = profile.name
        when {
            profile.id == BrowserProfiles.SECRET -> Sign(S.Private, tint = ink.muted, size = size)
            !profile.own -> Glyph(G.User, tint = ink.muted, size = size * .9f)
            else -> {
                val type = with(LocalDensity.current) { (size * .58f).toSp() }
                Text(name.substring(0, name.offsetByCodePoints(0, 1)).uppercase(), color = Color.White, maxLines = 1, softWrap = false,
                    style = TextStyle(fontSize = type, lineHeight = type, fontWeight = FontWeight.Bold))
            }
        }
    }
}

/** The accounts of its agents, as the profiles know them and as they are called. */
private val Computer.pageAgents: List<AgentProfile> get() = agentProfiles.orEmpty()
private fun Computer.mayUse(profile: BrowserProfile, words: Words) = PageProfileWords.agents(profile.agents, pageAgents.map { it.id to visibleText(it.title) }, words)

/** As a page about them opens, and once their computer is there again: they and the accounts of the agents are changed there and on other phones, too. What could not be changed is
 * said as it is known. */
@Composable
internal fun FollowsPageProfiles(fleet: Fleet, host: Computer) {
    LaunchedEffect(host, host.connectionId) {
        host.readProfiles()
        host.pageProfiles.read()
    }
    val refusal = host.pageProfiles.refusal ?: return
    val words = said(refusal)
    LaunchedEffect(refusal) {
        host.pageProfiles.refusal = null
        fleet.notices.say(Notice(words, failed = true, tag = "page-profile-refused"))
    }
}

/** The profile that the page in sight is in, or the next one opens in, at the head of its address: a press shows those that it can be in instead. Nothing where the computer tells of
 * none. Where an address is written on a sheet ([line]) it is a line with its name, and has nothing to say of the profile itself. */
@Composable
internal fun PageProfileSwitch(fleet: Fleet, page: BrowserPage, line: Boolean = false) {
    val host = page.host
    val list = host.pageProfiles.list ?: return
    val now = list[page.profile] ?: list[BrowserProfiles.STANDARD] ?: return
    var open by remember { mutableStateOf(false) }
    var names by remember { mutableStateOf(false) }
    val label = t(R.string.web_profile)
    val name = PageProfileWords.name(now, appWords())
    Box {
        val pressed = Modifier.clickable(role = Role.DropdownList) { open = true }.semantics(mergeDescendants = true) {
            contentDescription = label
            stateDescription = name
        }.testTag("browser-profile")
        if (line) Row(Modifier.clip(RoundedCornerShape(Measure.corner)).then(pressed).heightIn(min = Measure.target).padding(horizontal = 8.dp),
            Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            PageProfileMark(now)
            NameText(name, Modifier.weight(1f, fill = false), style = Type.body)
            Glyph(G.ChevronsUpDown, tint = ink.quiet, size = 16.dp.grown())
        } else Box(Modifier.size(40.dp).clip(CircleShape).then(pressed), contentAlignment = Alignment.Center) { PageProfileMark(now) }
        MenuPopup(open, { open = false }, head = !line) { choices(fleet, page, list, now, whole = !line) { names = true } }
    }
    if (names) NewPageProfile(host, { names = false }, page::use)
}

private fun MenuRows.choices(fleet: Fleet, page: BrowserPage, list: BrowserProfiles, now: BrowserProfile, whole: Boolean, new: () -> Unit) {
    val host = page.host
    val words: Words = { key, values -> t(key, *values) }
    group {
        for (one in list.ordered) item(PageProfileWords.name(one, words), tag = "browser-profile-" + one.id, chosen = one.id == now.id, mark = { PageProfileMark(one, 20.dp.grown()) }) { page.use(one.id) }
    }
    if (whole) group {
        // Said where it would change something, and where it was said.
        host.pageProject?.takeIf { now.id != BrowserProfiles.SECRET }?.let { root ->
            val on = list.projects[root] == now.id
            if (on || list.opening(root) != now.id) item(t(R.string.web_profile_project, PageProfileWords.name(now, words)), G.Folder, "browser-profile-project", chosen = on, enabled = host.interactive) {
                host.pageProfiles.change { project(root, now.id.takeUnless { on }) }
            }
        }
        item(t(R.string.web_profile_agents), G.Sparkles, "browser-profile-agents", note = host.mayUse(now, words)) { fleet.open(PageProfilePage(host, now.id)) }
    }
    group {
        item(t(R.string.web_profile_new), G.Plus, "browser-profile-new", enabled = host.interactive && list.room, onClick = new)
        if (whole) item(t(R.string.web_profiles_all), G.User, "browser-profiles") { fleet.open(PageProfilesPage(host)) }
    }
}

/** Asks how a new profile is called, and hands on the one that was [made]. */
@Composable
private fun NewPageProfile(host: Computer, dismiss: () -> Unit, made: (String) -> Unit = {}) =
    NameAlert(t(R.string.web_profile_new_title), "", t(R.string.name), { name -> host.pageProfiles.change({ made(it.made) }) { add(name) } }, dismiss, "page-profile-new",
        t(R.string.web_profile_new_about), t(R.string.create)) { if (PageProfileWords.takes(it)) null else "" }

@Composable
internal fun PageProfilesScreen(fleet: Fleet, page: PageProfilesPage) {
    val host = page.host
    val computer = visibleText(host.profile.name)
    val list = host.pageProfiles.list
    val words = appWords()
    var names by remember { mutableStateOf(false) }
    FollowsPageProfiles(fleet, host)
    Column(Modifier.fillMaxSize().testTag("page-profiles")) {
        PageHead(t(R.string.web_profiles), subtitle = computer, back = fleet::back)
        if (list == null) PlaceState(PlaceState.Empty, "", tag = "page-profiles-none", failed = "", empty = PlaceWords(t(R.string.web_profiles_none), t(R.string.web_profiles_older, computer), icon = G.User))
        else ProfileList {
            card("profiles", under = { CardNote(t(here(R.string.web_profiles_about, R.string.web_profiles_about_tablet), computer)) }) {
                for (one in list.ordered) row(one.id, 54.dp) { ProfileRow(one, PageProfileWords.name(one, words), host.mayUse(one, words)) { fleet.open(PageProfilePage(host, one.id)) } }
                if (host.interactive && list.room) row("new") { CardPress(t(R.string.web_profile_new), "page-profile-add") { names = true } }
            }
        }
    }
    if (names) NewPageProfile(host, { names = false })
}

@Composable
private fun ProfileList(rows: LazyListScope.() -> Unit) =
    LazyColumn(Modifier.fillMaxSize().toEnd().testTag("page-profile-list"), contentPadding = PaddingValues(bottom = 12.dp + LocalEnd.current), content = rows)

@Composable
private fun ProfileRow(profile: BrowserProfile, name: String, may: String, open: () -> Unit) =
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).clickable(role = Role.Button, onClick = open).testTag("page-profile-" + profile.id).padding(horizontal = Measure.inset, vertical = 9.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        PageProfileMark(profile, 28.dp)
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            NameText(name, style = Type.body)
            NameText(may, color = ink.muted, style = Type.second)
        }
        Glyph(G.ChevronRight, tint = ink.quiet, size = 16.dp.grown())
    }

private enum class Asks { Name, Clear, Delete }

@Composable
internal fun PageProfileScreen(fleet: Fleet, page: PageProfilePage) {
    val host = page.host
    val book = host.pageProfiles
    val computer = visibleText(host.profile.name)
    val list = book.list
    val profile = list?.get(page.id)
    val name = profile?.let { PageProfileWords.name(it, appWords()) }
    var asks by remember { mutableStateOf<Asks?>(null) }
    FollowsPageProfiles(fleet, host)
    Column(Modifier.fillMaxSize().testTag("page-profile")) {
        PageHead(name ?: t(R.string.web_profile), subtitle = computer, back = fleet::back)
        if (list == null || profile == null || name == null) {
            PlaceState(PlaceState.Empty, "", tag = "page-profile-gone", failed = "", empty = PlaceWords(t(R.string.web_profile_gone), icon = G.User))
            return@Column
        }
        val free = host.interactive
        val accounts = host.pageAgents
        val always = profile.id != BrowserProfiles.SECRET
        ProfileList {
            if (profile.own) card("look") {
                row("name") { PageRow(t(R.string.name), visibleText(profile.name), "page-profile-name", free) { asks = Asks.Name } }
                row("colour") { Colours(profile.colour, free) { book.change { colour(profile.id, it) } } }
            }
            card("agents", R.string.web_profile_agents, under = { CardNote(t(R.string.web_profile_agents_about)) }) {
                for (one in accounts) row(one.id) { AgentRow(one, profile.agents.has(one.id), free) { on -> book.agents(profile.id, profile.agents.with(one.id, on)) } }
                row("later") {
                    SwitchRow(t(if (accounts.isEmpty()) R.string.web_profile_every else R.string.web_profile_later), profile.agents.later, tag = "page-profile-later", enabled = free) { on ->
                        book.agents(profile.id, profile.agents.with(on, accounts.map { it.id }))
                    }
                }
            }
            card("here", R.string.web_profile_here, under = { CardNote(t(R.string.web_profile_here_about)) }) {
                val new = list.newPages == profile.id
                // Default is left by choosing another one.
                if (always) row("new") {
                    SwitchRow(t(R.string.web_profile_new_pages), new, tag = "page-profile-new-pages", enabled = free && !(new && !profile.own)) { on ->
                        book.change { newPages(if (on) profile.id else BrowserProfiles.STANDARD) }
                    }
                }
                val projects = projectsOf(host)
                if (always && projects.isNotEmpty()) row("projects") {
                    Several(t(R.string.more_projects), "page-profile-projects", projects.map { it.root to visibleText(it.project) }, { list.projects[it] == profile.id }, free) { root, on ->
                        book.change { project(root, profile.id.takeIf { on }) }
                    }
                }
                if (accounts.isNotEmpty()) row("opens") {
                    Several(t(R.string.tab_agents), "page-profile-opens", accounts.map { it.id to visibleText(it.title) }, { list.opens[it] == profile.id }, free) { key, on ->
                        book.change { opens(key, profile.id.takeIf { on }) }
                    }
                }
            }
            if (always) card("ends") {
                if (book.keeps(profile.id)) row("clear") { CardPress(t(here(R.string.web_profile_clear, R.string.web_profile_clear_tablet)), "page-profile-clear") { asks = Asks.Clear } }
                if (profile.own && free) row("delete") { CardPress(t(R.string.web_profile_delete), "page-profile-delete", ink.danger) { asks = Asks.Delete } }
            }
        }
        when (asks) {
            Asks.Name -> NameAlert(t(R.string.web_profile_rename), profile.name, profile.name, { book.change { rename(profile.id, it) } }, { asks = null }, "page-profile-rename",
                confirm = t(R.string.session_rename_now)) { if (PageProfileWords.takes(it)) null else "" }
            Asks.Clear -> AskBeside(t(R.string.web_profile_clear_ask, name), listOf(Answer(t(R.string.tailscale_sign_out), "page-profile-clear-now") { book.clear(profile.id) }), { asks = null },
                "page-profile-clears", listOf(t(here(R.string.web_profile_clear_about, R.string.web_profile_clear_about_tablet), computer)))
            Asks.Delete -> AskBeside(t(R.string.delete_title, name), listOf(Answer(t(R.string.task_delete_yes), "page-profile-delete-now") {
                book.change({ if (fleet.panel === page) fleet.back() }) { remove(profile.id) }
            }), { asks = null }, "page-profile-deletes", listOf(t(here(R.string.web_profile_delete_about, R.string.web_profile_delete_about_tablet), computer)))
            null -> Unit
        }
    }
}

/** The colours that one can be marked with, side by side. */
@Composable
private fun Colours(chosen: Int?, enabled: Boolean, choose: (Int) -> Unit) = Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp)) {
    for (colour in BrowserProfiles.COLOURS.indices) {
        val name = t(R.string.web_profile_colour, colour + 1)
        Box(Modifier.weight(1f).heightIn(min = 52.dp).selectable(chosen == colour, enabled, Role.RadioButton) { choose(colour) }.semantics { contentDescription = name }.testTag("page-profile-colour-$colour"),
            contentAlignment = Alignment.Center) {
            Box(Modifier.size(26.dp).background(hue(colour), CircleShape), contentAlignment = Alignment.Center) { if (chosen == colour) Glyph(G.Check, tint = Color.White, size = 16.dp) }
        }
    }
}

/** An account that may use it, or may not. */
@Composable
private fun AgentRow(account: AgentProfile, on: Boolean, enabled: Boolean, change: (Boolean) -> Unit) =
    WordsAndEnd(Type.body, Modifier.fillMaxWidth().toggleable(on, enabled, Role.Switch, onValueChange = change).testTag("page-profile-agent-" + account.id).padding(horizontal = Measure.inset, vertical = 8.dp),
        gap = 16.dp, end = { OnOff(on, enabled = enabled) }) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            AgentTile(account.program, 26.dp)
            NameText(visibleText(account.title), style = Type.body)
        }
    }

/** Several of a list, each chosen or not, by their names at the row's end. */
@Composable
private fun Several(name: String, tag: String, all: List<Pair<String, String>>, chosen: (String) -> Boolean, enabled: Boolean, choose: (String, Boolean) -> Unit) {
    val here = all.filter { chosen(it.first) }.map { it.second }
    ChoiceRow(name, if (here.isEmpty()) t(R.string.form_none) else appWords().listed(here), tag, enabled) {
        for ((id, title) in all) item(title, tag = "$tag-$id", chosen = chosen(id)) { choose(id, !chosen(id)) }
    }
}
