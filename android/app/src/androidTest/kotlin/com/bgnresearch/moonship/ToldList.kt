package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.lifecycle.ViewModelProvider
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Coming
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.Wrote
import com.bgnresearch.moonship.bridge.WroteTimes
import java.util.Collections
import org.json.JSONArray
import org.json.JSONObject

internal fun minutes(count: Int) = count * 60L
internal fun hours(count: Int) = count * 3_600L
internal fun days(count: Int) = count * 86_400L

/** The list of computers that are not there: the test tells what each of them has. They are made and told on the main thread. */
internal class ToldList(private val activity: ComponentActivity) {
    val fleet = ViewModelProvider(activity)[Fleet::class.java]

    /** One more computer, the first of them the one this phone is connected with. [shells]: it is reached over SSH alone. */
    fun computer(name: String, shells: Boolean = false, tells: ToldComputer.() -> Unit = {}): ToldComputer {
        val first = fleet.saved.firstOrNull()?.takeUnless { shells }
        val profile = Profile(name, if (first == null) Endpoint("192.0.2.1", "guest") else Profile.NOWHERE, automatic = false, mode = if (shells) Mode.Shell else Mode.Moonship,
            through = if (first == null) emptyList() else listOf(Via(first.id, name)))
        return ToldComputer(Computer(activity.application as MoonshipApp, profile) { null }).apply(tells).also {
            it.tells()
            it.answers(true)
            fleet.saved.add(it.host)
        }
    }

    /** New work in the first project [on] a computer, asked of the agent of the profile [agent] in these [words]; [why] it was not made, where it was not. */
    fun starts(on: ToldComputer, words: String, agent: String = "claude", why: String? = null) {
        val listing = on.host.projects.listing
        val source = listing.workspaces.first()
        val draft = fleet.app.starts.begin().apply { choose(source, on.host.id); insert(words) }
        fleet.starts += Starting(draft, StartOrder(source, draft.ask, agent, true, StartPlace.Main, true, listing.profiles?.firstOrNull { it.id == agent })).apply { failure = why }
    }

    /** All of them go, with what stands open to them. */
    fun over() {
        for (start in fleet.starts) fleet.app.starts.end(start.draft)
        fleet.starts.clear()
        for (host in fleet.saved) host.bridge?.close()
        fleet.saved.clear()
        fleet.search = ""
        ListFoot.note = null
    }
}

/** A tab of a computer that is told, with how long ago a person last [wrote] there or [looked] at it and [since] when it goes as it does, all in seconds; one that was [begun] then by an
 * agent or a scheduled task they never wrote in, and its project has nothing of that time. An agent of [maker] holds the conversation [title], in the account of [profile] where that is
 * not the agent's own; without one it is a shell, or a program by that name. */
internal class ToldTab(val id: Int, val title: String, val status: String = "idle", val says: String = "", val wrote: Long? = null, val looked: Long? = wrote, val since: Long? = null,
    val maker: AgentProgram? = AgentProgram.Claude, val kind: String = "", val name: String = "", val unseen: Boolean = status == "done", val under: Int? = null, val profile: String? = null,
    val pinned: Boolean = false, val begun: Boolean = false, val put: ListMark? = null)

/** A piece of work in a folder of its own with its [tabs], or one that shares the project's where it is not [apart]. */
internal class ToldWork(val name: String, vararg val tabs: ToldTab, val branch: String = "work", val apart: Boolean = true, val named: Boolean = false, val wrote: Long? = null,
    val pull: JSONObject? = null, val put: ListMark? = null)

/** What one of them has, and what it is asked. Nothing it is told reaches the list before [tells]. */
internal class ToldComputer(val host: Computer) {
    private class Folder(val info: WorkspaceInfo, val tabs: List<ToldTab>, val wrote: Long?, val pull: JSONObject? = null, val put: ListMark? = null)
    private val projects = ArrayList<Folder>()
    private val temps = ArrayList<Folder>()
    private val coming = ArrayList<Coming>()
    private val comes = ArrayList<ToldTab>()
    /** The accounts its agents can run in; new work starts with the first. */
    var profiles: List<AgentProfile>? = null
    /** What it was asked in the words of its commands, once it is on a [wire]. */
    val heard: MutableList<String> = Collections.synchronizedList(ArrayList())
    /** What it refuses with which words, by the first of those it was asked in. */
    val refuses: MutableMap<String, String> = Collections.synchronizedMap(HashMap())
    /** The profiles of its browser; without them it is a Moonship of before those. */
    @Volatile var browser: ToldProfiles? = null
    /** How much of the projects on their way is there. */
    @Volatile var percent = 43

    /** A project with the [tabs] in its own folder and the [works] in it; [wrote] where nothing in it says when that was. */
    fun project(name: String, vararg tabs: ToldTab, works: List<ToldWork> = emptyList(), wrote: Long? = null, branch: String = "main", mark: String = "", color: Int? = null,
        pinned: Boolean = false, archived: Boolean = false, pull: JSONObject? = null) {
        val root = "/code/$name"
        fun info(id: String, called: String, folder: String, on: String, of: Array<out ToldTab>, named: Boolean) = WorkspaceInfo(id, name, root, called, folder, on, of.map { it.id },
            git = true, deletable = folder != root, color = color, mark = mark, pinned = pinned, archived = archived, named = named)
        projects += Folder(info("w-$name", name, root, branch, tabs, false), tabs.toList(), wrote, pull)
        for (work in works) projects += Folder(info("w-$name-${work.name}", work.name, if (work.apart) "/ws/$name/${work.name}" else root, if (work.apart) work.branch else branch, work.tabs, work.named),
            work.tabs.toList(), work.wrote, work.pull, work.put)
    }

    /** Work without a project in [folder]. */
    fun temp(folder: String, vararg tabs: ToldTab, missing: Boolean = false, wrote: Long? = null) {
        val name = folder.substringAfterLast('/')
        temps += Folder(WorkspaceInfo("t-$name", name, folder, name, folder, "", tabs.map { it.id }, temp = true, saved = tabs.any { it.maker != null } || missing, missing = missing), tabs.toList(), wrote)
    }

    /** A project on its way, with the [chat] that waits for it. */
    fun comes(title: String, state: Coming.State = Coming.State.Cloning, chat: ToldTab? = null, why: String = "", stopped: Boolean = false, since: Long = 0) {
        coming += Coming("c-$title", "k-$title", "/code/$title", title, "github.com/ada/$title", chat?.id, state, why, words = chat != null, since = now() - since, stopped = stopped)
        if (chat != null) comes += chat
    }

    /** It is there, or does not answer. */
    fun answers(on: Boolean) {
        host.now("background", false)
        host.now("phase", if (on) Phase.Online else Phase.Stopped)
    }

    /** From now on there is a wire to it, on which it answers what it is asked in words. */
    fun wire() {
        val bridge = ToldWire { request, words ->
            val said = words.joinToString(" ")
            // Asked in no words it tells the accounts of its agents.
            if (words.isEmpty()) JSONObject().put("profiles", JSONArray(profiles.orEmpty().map { JSONObject().put("id", it.id).put("agent", it.agent).put("title", it.title).put("name", it.name) })).toString()
            else if (words.first() == "coming") """{"version":1,"state":"cloning","percent":$percent}""" else {
                heard += said
                refuses[words.first()]?.let { throw ToldWire.No(it) }
                if (request == ToldWire.PROJECTS) """{"version":1}""" else if (words.first() == "browser") (browser ?: throw ToldWire.No("Unknown profile command.")).answer(words.drop(1)) else """{"done":true}"""
            }
        }.bridge()
        bridge.start()
        host.now("link", Connected(host.profile.name, bridge = bridge))
    }

    /** Tells all of it, as it is by now. */
    fun tells() {
        val now = now()
        fun ago(seconds: Long?) = if (seconds == null) 0 else now - seconds
        fun ToldTab.time() = Wrote(ago(wrote), ago(looked))
        fun List<Wrote>.last() = Wrote(maxOfOrNull { it.wrote } ?: 0, maxOfOrNull { it.looked } ?: 0)
        fun Folder.time(begun: Boolean = true) = if (wrote != null) Wrote(ago(wrote), ago(wrote)) else tabs.filter { begun || !it.begun }.map { it.time() }.last()
        val tabs = (projects + temps).flatMap { it.tabs } + comes
        host.sessions.keys.retainAll(tabs.map { it.id })
        for (tab in tabs) {
            val maker = tab.maker
            host.facts[tab.id] = Facts(tab.id, tab.title, program = maker?.command ?: tab.title.substringBefore(' '), status = if (maker == null) "" else tab.status, kind = tab.kind,
                app = maker?.command.orEmpty(), message = tab.says, name = tab.name, conversation = maker != null, folder = "/code")
            host.sessions.getOrPut(tab.id) { Session(host, tab.id) }
        }
        for (folder in projects) if (folder.pull != null) host.board.pulls[folder.info.id] = folder.pull
        val all = projects + temps
        host.now("sidebar", Sidebar(tabs.filter { it.under == null }.map { Pane.Terminal(it.id) }, pins = tabs.filter { it.pinned }.map { it.id }.toSet(), unseen = tabs.filter { it.unseen }.map { it.id }.toSet(),
            parents = tabs.mapNotNull { tab -> tab.under?.let { tab.id to it } }.toMap(), since = tabs.mapNotNull { tab -> tab.since?.let { tab.id to now - it } }.toMap(),
            profiles = tabs.mapNotNull { tab -> tab.profile?.let { tab.id to it } }.toMap(), list = ListMarks(all.flatMap { folder -> folder.tabs.map { it.id to folder.info.id } }.toMap(),
                all.mapNotNull { folder -> folder.put?.let { ListRow(workspace = folder.info.id) to it } }.toMap() + tabs.mapNotNull { tab -> tab.put?.let { ListRow(terminal = tab.id) to it } },
                wrote = WroteTimes(all.associate { it.info.id to it.time() }, tabs.associate { it.id to it.time() },
                    projects.groupBy { it.info.root }.mapValues { (_, those) -> those.map { it.time(begun = false) }.last() } + ("" to temps.map { it.time() }.last())))))
        if (host.profile.isBridge) host.projects.take(ProjectListing(projects.map { it.info }, sharedWorkspaces = true, workspaceTasks = true, profiles = profiles, shelves = true, temps = temps.map { it.info }, coming = coming, tellsTemps = true))
    }

    private fun now() = System.currentTimeMillis() / 1000

    companion object {
        /** A pull request as its watcher saw it. */
        fun pull(number: Int, state: String = "open", checks: String = "passing"): JSONObject = JSONObject().put("number", number).put("state", state).put("checks", checks).put("title", "Keep the list still")
            .put("url", "https://github.com/ada/orbit/pull/$number")
    }
}
