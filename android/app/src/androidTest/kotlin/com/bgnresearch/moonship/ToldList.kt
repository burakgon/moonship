package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.lifecycle.ViewModelProvider
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectGroup
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CompletableDeferred

/** The list of a computer that is not there: the test tells what it has, and what is asked of the order of its projects and its groups it does at once and tells, as the computer
 * does, or refuses, or leaves until it [answers]. Only the tabs of its agents cannot be moved: that takes a connection. It is made and told on the main thread. */
internal class ToldList(activity: ComponentActivity) {
    /** A project's own folder has its name, and any other work one of its own. */
    class Work(val project: String, val name: String, val terminals: List<Int>)

    val host = Computer(activity.application as MoonshipApp, Profile("Studio", Endpoint("192.0.2.1", "guest"), automatic = false)) { null }
    val fleet = ViewModelProvider(activity)[Fleet::class.java]
    private val works = ArrayList<Work>()
    /** What stands by itself from the top down: a project, or a group by its name with its projects. */
    private class Block(val group: String?, val projects: MutableList<String>)
    private val top = ArrayList<Block>()
    /** What was asked of it, in the words of its own command. */
    val heard = mutableListOf<String>()
    /** It refuses all that is asked, with these words. */
    var refuses: String? = null
    /** It does nothing before this is done. */
    var answers = CompletableDeferred(Unit)

    init {
        host.now("phase", Phase.Online)
        host.now("background", false)
        fleet.saved.add(host)
        WorkspaceLibrary::class.java.getDeclaredField("turns").apply { isAccessible = true }.set(host.projects,
            ListTurns({ host.takeIf { it.interactive } }, { host.projects.listing }, { null }) { words ->
                heard += words.joinToString(" ").replace("/code/", "")
                answers.await()
                refuses?.let { throw LinkException(Failure.Remote, it) }
                does(words.map { it.removePrefix("/code/") })
                tells()
            })
    }

    /** One more project with agents in its own folder, and its other works by their names; [group], the last one that stands there. */
    fun project(name: String, vararg terminals: Int, group: String? = null, more: Map<String, List<Int>> = emptyMap()) {
        works += Work(name, name, terminals.toList())
        for ((work, own) in more) works += Work(name, work, own)
        val last = top.lastOrNull()
        if (group != null && last?.group == group) last.projects += name else top += Block(group, mutableListOf(name))
    }
    fun gone(project: String) {
        works.removeAll { it.project == project }
        take(project)
    }

    private fun take(project: String) {
        for (block in top) block.projects.remove(project)
        top.removeAll { it.projects.isEmpty() }
    }
    private fun block(word: String) = top.indexOfFirst { it.group == word || it.group == null && word in it.projects }

    private fun does(words: List<String>) {
        val (what, thing, side, other) = words + List(4) { "" }
        when {
            what == "order" && works.any { it.name == thing && it.project != thing } -> {
                val own = works.first { it.name == thing }
                works.remove(own)
                works.add(works.indexOfFirst { it.name == other } + if (side == "after") 1 else 0, own)
            }
            what == "order" -> {
                val own = top.firstOrNull { it.group == thing }?.also(top::remove) ?: Block(null, mutableListOf(thing)).also { take(thing) }
                val inside = top.firstOrNull { it.group != null && other in it.projects }
                if (inside != null) inside.projects.add(inside.projects.indexOf(other) + if (side == "after") 1 else 0, thing)
                else top.add(block(other) + if (side == "after") 1 else 0, own)
            }
            thing == "put" -> {
                take(side)
                top.first { it.group == other }.projects += side
            }
            thing == "new" -> {
                val (first, second) = words.drop(3)
                val at = block(first)
                take(second)
                top[block(first).takeIf { it >= 0 } ?: at] = Block(side, mutableListOf(first, second))
            }
            else -> error(words)
        }
    }

    /** Tells all of it, as it is by now. */
    fun tells() {
        val rows = top.flatMap { it.projects }.flatMap { project -> works.filter { it.project == project } }
        val open = works.flatMap { it.terminals }
        host.sessions.keys.retainAll(open)
        for (id in open) {
            host.facts[id] = Facts(id, title = "Agent $id", program = "claude", app = "claude-code", status = "idle", message = "Did what was asked")
            host.sessions.getOrPut(id) { Session(host, id) }
        }
        host.now("sidebar", Sidebar(open.sorted().map { Pane.Terminal(it) }, list = ListMarks()))
        host.projects.take(ProjectListing(rows.map { WorkspaceInfo(it.name, it.project, "/code/${it.project}", it.name, if (it.name == it.project) "/code/${it.project}" else "/ws/${it.name}", "main", it.terminals) },
            sharedWorkspaces = true, arranges = true, groups = top.filter { it.group != null }.map { block -> ProjectGroup(block.group!!, block.group, null, block.projects.map { "/code/$it" }) }))
    }
}
