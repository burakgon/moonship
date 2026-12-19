package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

/** The five tabs under the list (0.31), each a word under its icon, in one order on every size of screen. */
internal enum class HomeTab(val words: Int, val glyph: G, val tag: String) {
    Agents(R.string.tab_agents, G.Bot, "tab-agents"),
    Inbox(R.string.tab_inbox, G.Inbox, "tab-inbox"),
    Tasks(R.string.tab_tasks, G.Clock3, "tab-tasks"),
    Issues(R.string.tab_issues, G.CircleDot, "tab-issues"),
    More(R.string.tab_more, G.Ellipsis, "tab-more"),
}

/** A page shown as a tab: no arrow back, since nothing lies under it. */
internal val LocalAsTab = compositionLocalOf { false }

/** The tab's page of Tasks or Issues, made when the tab is chosen and let go when another is. */
internal fun Fleet.choose(tab: HomeTab) {
    if (tab == this.tab) return
    (tabPage as? java.io.Closeable)?.close()
    tabPage = when (tab) {
        HomeTab.Tasks -> TasksPage(this)
        HomeTab.Issues -> IssuesPage(this)
        else -> null
    }
    this.tab = tab
}

/** What a tab shows in the place of the list. */
@Composable
internal fun TabPage(fleet: Fleet, compact: Boolean, list: @Composable () -> Unit) {
    when (fleet.tab) {
        HomeTab.Agents -> list()
        HomeTab.Inbox -> InboxPage(fleet)
        HomeTab.Tasks -> (fleet.tabPage as? TasksPage)?.let { page ->
            androidx.compose.runtime.CompositionLocalProvider(LocalAsTab provides true) { TasksScreen(fleet, page) }
        }
        HomeTab.Issues -> (fleet.tabPage as? IssuesPage)?.let { page ->
            androidx.compose.runtime.CompositionLocalProvider(LocalAsTab provides true) { IssuesScreen(fleet, page) }
        }
        HomeTab.More -> MorePage(fleet, compact)
    }
}

/** The bar of the five tabs; Inbox with how many notices are unread, in a red badge after its word. */
@Composable
internal fun TabBar(fleet: Fleet) {
    val able = fleet.saved.filter { it.board.able }
    // The badge is the list's own count (0.31): read whenever a computer's list moved.
    LaunchedEffect(able.map { it.board.marks?.notices }) { for (host in able) host.board.readNotices() }
    val unread = able.sumOf { it.board.unread }
    Column(Modifier.fillMaxWidth().background(ink.base)) {
        HorizontalDivider(color = ink.hairline)
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 2.dp).testTag("tab-bar"), verticalAlignment = Alignment.CenterVertically) {
            for (tab in HomeTab.entries) {
                val chosen = fleet.tab == tab
                val tone = if (chosen) ink.tint else ink.muted
                val words = t(tab.words)
                val count = if (tab == HomeTab.Inbox && unread > 0) unread else 0
                Column(Modifier.weight(1f).heightIn(min = 56.dp).clip(RoundedCornerShape(12.dp))
                    .clickable(role = Role.Tab) { fleet.choose(tab) }
                    .semantics(mergeDescendants = true) {
                        selected = chosen
                        if (count > 0) contentDescription = words + ", " + count
                    }.testTag(tab.tag).padding(vertical = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                    Glyph(tab.glyph, tint = tone, size = 21.dp)
                    Row(Modifier.padding(top = 3.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(words, color = tone, fontSize = 11.5.sp, lineHeight = 14.sp, maxLines = 1,
                            fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium)
                        if (count > 0) Box(Modifier.padding(start = 4.dp).heightIn(min = 15.dp).widthIn(min = 15.dp).clip(CircleShape)
                            .background(ink.danger).padding(horizontal = 4.dp), contentAlignment = Alignment.Center) {
                            Text(if (count > 99) "99+" else count.toString(), color = Color.White, fontSize = 10.sp, lineHeight = 12.sp,
                                fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
        }
    }
}

/** The computers the list shows: one chosen in the head, else all of them. */
internal fun Fleet.listed(): List<Computer> = listOnly?.let { id -> saved.filter { it.id == id }.ifEmpty { null } } ?: saved

/** The list's head: the computer's name with its dot (a press chooses another, or all of them), and Filter. */
@Composable
internal fun ListHead(fleet: Fleet) {
    var menu by remember { mutableStateOf(false) }
    val only = fleet.listOnly?.let { id -> fleet.saved.firstOrNull { it.id == id } } ?: fleet.saved.singleOrNull()
    val name = only?.profile?.name?.let(::visibleText) ?: t(R.string.list_all_computers)
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(start = 8.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) {
            Row(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.DropdownList) { menu = true }
                .semantics(mergeDescendants = true) { heading() }.testTag("list-computer").padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(name, color = ink.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false))
                only?.let { Box(Modifier.size(8.dp).background(it.indicator(), CircleShape)) }
                Glyph(G.ChevronDown, tint = ink.muted, size = 16.dp)
            }
            Menu(menu, { menu = false }) {
                if (fleet.saved.size > 1) Choice(if (fleet.listOnly == null) G.Check else G.Circle, R.string.list_all_computers, "list-computer-all") {
                    menu = false
                    fleet.listOnly = null
                }
                for (host in fleet.saved) androidx.compose.material3.DropdownMenuItem(
                    text = { Text(visibleText(host.profile.name), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    leadingIcon = { Box(Modifier.size(8.dp).background(host.indicator(), CircleShape)) },
                    trailingIcon = { if (only === host && (fleet.listOnly != null || fleet.saved.size == 1)) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
                    modifier = Modifier.testTag("list-computer-${host.id}"),
                    onClick = { menu = false; fleet.listOnly = host.id })
                HorizontalDivider(color = ink.hairline)
                Choice(G.Plus, R.string.add_computer_menu, "list-add-computer") { menu = false; fleet.open(Panel.Add) }
            }
        }
        ListFilter(fleet, words = true)
    }
}

/** Inbox: every computer's notifications as a page of its own, with Mark All Read. */
@Composable
private fun InboxPage(fleet: Fleet) {
    Column(Modifier.fillMaxSize().testTag("inbox-page")) {
        Top(t(R.string.tab_inbox))
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 4.dp)) {
            if (fleet.saved.none { it.board.able }) Text(t(R.string.inbox_older), Modifier.padding(8.dp), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)
            else InboxList(fleet) {}
        }
    }
}

/** More: the places that are not a tab, the computers with their state, each account's usage by its name, Settings. */
@Composable
private fun MorePage(fleet: Fleet, compact: Boolean) {
    val hosts = fleet.saved
    LaunchedEffect(hosts.filter { it.interactive }.map { it.connectionId }) {
        for (host in hosts) if (host.interactive && host.agentProfiles != null) host.readPlans()
        // Each computer's Moonship, asked of one of 0.29 or later (request 69), for "Moonship 0.30.1 · up to date".
        for (host in hosts) if (host.interactive && host.board.able) host.scope.launch {
            host.coreVersion = try {
                (host.request(com.bgnresearch.moonship.bridge.Request.coreVersion()) as? com.bgnresearch.moonship.bridge.Reply.Text)?.text?.trim()?.take(32)
            } catch (cancelled: kotlinx.coroutines.CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                null
            }
        }
    }
    Column(Modifier.fillMaxSize().testTag("more-page")) {
        Top(t(R.string.tab_more))
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())
            .padding(horizontal = if (compact) 10.dp else 16.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Section(t(R.string.more_places))
            Group {
                val needs = hosts.sumOf { host -> host.board.pulls.values.count { it.needsYou } }
                Detail(t(R.string.more_pulls), Modifier.testTag("more-pulls"), icon = G.GitPullRequest,
                    end = if (needs > 0) ({ Text(t(R.string.more_needs_you, needs), color = ink.warning, fontSize = 14.sp) }) else null) {
                    fleet.open(PullsPage(fleet))
                }
                Rule()
                val projects = hosts.sumOf { host -> host.projects.listing.workspaces.filter { it.id.isNotEmpty() }.distinctBy { it.root }.size }
                Detail(t(R.string.more_projects), Modifier.testTag("more-projects"), icon = G.Folder,
                    end = { Text(projects.toString(), color = ink.muted, fontSize = 14.sp) }) { fleet.open(ProjectsPage(fleet)) }
            }
            Section(t(R.string.computers))
            Group {
                hosts.forEachIndexed { at, host ->
                    if (at > 0) Rule()
                    ComputerLine(fleet, host)
                }
                if (hosts.isNotEmpty()) Rule()
                Detail(t(R.string.add_computer_menu), Modifier.testTag("more-add-computer"), icon = G.Plus, tone = ink.tint, hint = false) {
                    fleet.open(Panel.Add)
                }
            }
            val usage = hosts.filter { it.interactive }.flatMap { host -> UsageList.shown(host.agentProfiles.orEmpty(), host.plans).map { host to it } }
            if (usage.isNotEmpty()) {
                Section(t(R.string.usage))
                Group {
                    val say = appWords()
                    usage.forEachIndexed { at, (host, profile) ->
                        if (at > 0) Rule()
                        UsageLine(fleet, host, profile, say, named = hosts.count { it.interactive } > 1)
                    }
                }
            }
            Group { Detail(t(R.string.settings), Modifier.testTag("more-settings"), icon = G.Settings) { fleet.open(Panel.Settings) } }
            Spacer(Modifier.height(12.dp))
        }
    }
}

/** A computer in More: its name and dot, its state, and "…" with what can be done to it from here. */
@Composable
private fun ComputerLine(fleet: Fleet, host: Computer) {
    var menu by remember { mutableStateOf(false) }
    val allow = localNetwork()
    fun connect() {
        if (host.needsLogin) fleet.signIn(host) else allow { host.start() }
    }
    Box {
        // Its Moonship's version where it was told, "Update it there" where it is older than this phone's.
        val version = host.coreVersion?.takeIf { host.interactive && it.matches(Regex("""\d+\.\d+\.\d+.*""")) }
        val subtitle = when {
            version != null && olderThan(version, BuildConfig.VERSION_NAME) -> t(R.string.more_version_update, version)
            version != null -> t(R.string.more_version_current, version)
            host.interactive && !host.board.able -> t(R.string.more_version_before)
            else -> host.status()
        }
        Detail(visibleText(host.profile.name), Modifier.testTag("more-computer-${host.id}"), subtitle = subtitle, icon = G.Laptop,
            tone = ink.text, hint = false, end = {
                Box {
                    Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("more-computer-menu-${host.id}")) { menu = true }
                    Menu(menu, { menu = false }) {
                        MenuChoice(R.string.more_rename) { menu = false; fleet.open(Panel.Manage(host)) }
                        MenuChoice(R.string.more_address) { menu = false; fleet.open(Panel.Manage(host)) }
                        MenuChoice(if (host.online || host.connecting) R.string.disconnect else R.string.connect, "more-computer-connect-${host.id}") {
                            menu = false
                            if (host.online || host.connecting) host.disconnect() else connect()
                        }
                        MenuChoice(R.string.more_remove, danger = true) { menu = false; fleet.open(Panel.Manage(host)) }
                    }
                }
            }) {
            if (host.interactive) {
                fleet.listOnly = host.id
                fleet.choose(HomeTab.Agents)
            } else connect()
        }
    }
}

/** One account's plan in More: its ring, its name, and what it has left with when it starts anew; a press opens the
 * computer's Usage. */
@Composable
private fun UsageLine(fleet: Fleet, host: Computer, profile: com.bgnresearch.moonship.bridge.AgentProfile, say: Words, named: Boolean) {
    var open by remember { mutableStateOf(false) }
    val left = PlanWords.row(host.reading(profile), say)
    val clock = planClock(host.clockNow)
    val resets = host.reading(profile)?.shown?.let { LimitLine.of(it, clock.now, say, clock.zone, clock.locale).resets }.orEmpty()
    val name = profile.name.ifEmpty { profile.title }
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button) { open = true }
        .semantics(mergeDescendants = true) {}.testTag("more-usage-${profile.id}").padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        PlanRing(host.planLeft(profile, say), 18.dp)
        Column(Modifier.weight(1f)) {
            Text(visibleText(name), color = ink.text, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (named) Text(visibleText(host.profile.name), color = ink.quiet, fontSize = 13.sp, maxLines = 1)
        }
        val words = listOfNotNull(left?.first, resets.takeIf { it.isNotEmpty() }?.let { t(R.string.more_resets, it) }).joinToString(" · ")
        Text(words, color = ink.muted, fontSize = 14.sp, maxLines = 2)
    }
    if (open) UsageSheet(host) { open = false }
}

/** Whether version [a] comes before [b], by their first three numbers. */
internal fun olderThan(a: String, b: String): Boolean {
    fun parts(v: String) = v.split('.', '-', '+').take(3).map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
    val x = parts(a)
    val y = parts(b)
    for (i in 0 until 3) {
        val l = x.getOrElse(i) { 0 }
        val r = y.getOrElse(i) { 0 }
        if (l != r) return l < r
    }
    return false
}
