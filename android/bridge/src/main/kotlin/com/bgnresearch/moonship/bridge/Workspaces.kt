package com.bgnresearch.moonship.bridge

class WorkspaceTree internal constructor(
    val key: String, val path: String, val branch: String, val head: String,
    val primary: Boolean, val current: Boolean, val missing: Boolean, val locked: Boolean,
) {
    val title get() = branch.ifBlank { "HEAD · " + head.take(9) }
}

class WorkspaceBase internal constructor(
    val key: String, val name: String, val short: String, val remote: Boolean, val current: Boolean,
)

class WorkspaceProject internal constructor(
    internal val source: Project,
    val name: String, val destination: String, val workspaces: List<WorkspaceTree>,
    val bases: List<WorkspaceBase>, val agents: List<AgentProgram>,
) {
    fun conflict(slug: String): Boolean {
        val target = "ms/$slug"
        return workspaces.any { it.branch == target } || bases.any { !it.remote && it.name == target }
    }

    fun owner(folder: String): WorkspaceTree? = workspaces.asSequence().filter {
        !it.missing && (it.path == folder || (it.path == "/" && folder.startsWith('/')) || folder.startsWith(it.path + "/"))
    }.maxByOrNull { it.path.length }

    fun shortPath(path: String): String {
        val prefix = destination.substringBeforeLast("/Moonship Workspaces/", "")
        if (prefix.isEmpty() || !path.startsWith("$prefix/")) return path
        return "~" + path.drop(prefix.length)
    }

    companion object {
        /** Core keeps non-ASCII letters and numbers unchanged and uses ASCII
         * lowercase even on a Turkish keyboard. Its limit is 64 UTF-8 bytes. */
        fun slug(input: String): String = buildString {
            var length = 0
            var separator = false
            var index = 0
            while (index < input.length) {
                val code = input.codePointAt(index)
                index += Character.charCount(code)
                val symbol = when (Character.getType(code)) {
                    Character.DECIMAL_DIGIT_NUMBER.toInt(), Character.OTHER_NUMBER.toInt(), Character.LETTER_NUMBER.toInt() -> true
                    else -> Character.isAlphabetic(code)
                }
                if (!symbol) {
                    separator = length != 0
                    continue
                }
                val width = when {
                    code < 0x80 -> 1
                    code < 0x800 -> 2
                    code < 0x10000 -> 3
                    else -> 4
                }
                length += width + if (separator) 1 else 0
                if (length > 64) break
                if (separator) append('-')
                appendCodePoint(if (code in 65..90) code + 32 else code)
                separator = false
            }
        }
    }
}

data class WorkspaceLocation(val here: Boolean = false, val steps: List<String> = emptyList()) {
    val parent get() = if (steps.isEmpty()) null else copy(steps = steps.dropLast(1))
    fun inside(name: String) = copy(steps = steps + name)
}

class WorkspaceFolders internal constructor(
    internal val source: Project, internal val stamp: String, val location: WorkspaceLocation, val path: String,
    val project: Boolean, val limited: Boolean, val rows: List<Folder>,
) {
    data class Folder(val name: String, val project: Boolean)
}

sealed interface WorkspaceResult {
    data class Opened(val id: Int) : WorkspaceResult
    data class Created(val workspace: WorkspaceTree) : WorkspaceResult
}

private fun Reader.tree(): WorkspaceTree {
    val key = reviewKey()
    val path = absolute(4096)
    val branch = string(4096)
    val head = string(64)
    val flags = int()
    verify(flags in 0..15 && '\u0000' !in branch && ((head.length == 40 || head.length == 64) && head.hexId() || head.isEmpty()))
    return WorkspaceTree(key, path, branch, head, flags and 1 != 0, flags and 2 != 0, flags and 4 != 0, flags and 8 != 0)
}

suspend fun Project.workspaces(): WorkspaceProject {
    val project = this
    return call(46, command = { int(0) }) { type ->
        verify(type == 1)
        val name = string(4096)
        val destination = absolute(8192)
        val keys = mutableSetOf<String>()
        val trees = List(count(512, 52)) { tree().also { verify(keys.add(it.key)) } }
        verify(trees.count { it.current } == 1)
        val bases = List(count(201, 57)) { index ->
            val key = reviewKey()
            val label = string(4096)
            val detail = string(96)
            val short = string(9)
            verify(keys.add(key) && short.length == 9 && short.hexId())
            WorkspaceBase(key, label, short, detail == "Remote branch", index == 0)
        }
        val agents = List(count(AgentProgram.entries.size, 4)) {
            AgentProgram.named(string(256)) ?: throw LinkException(Failure.Invalid)
        }
        verify(agents.distinct().size == agents.size)
        WorkspaceProject(project, name, destination, trees, bases, agents)
    }
}

private fun String.validFolder() = validSegment() && !startsWith('.') && toByteArray().size <= 255

private fun Writer.browse(location: WorkspaceLocation, key: String? = null) {
    verify(location.steps.size <= 64 && location.steps.all(String::validFolder) &&
        location.steps.sumOf { it.toByteArray().size + 1 } <= 4096)
    int(3)
    int((if (location.here) 1 else 0) or (if (key == null) 0 else 2))
    int(location.steps.size)
    location.steps.forEach(::string)
    if (key != null) blob(key.fromBase64())
}

suspend fun Project.folders(at: WorkspaceLocation = WorkspaceLocation()): WorkspaceFolders {
    verify(workspaceId == null)
    val source = this
    val location = at.copy(steps = at.steps.toList())
    return call(46, command = { browse(location) }) { type ->
        verify(type == 4)
        val stamp = reviewKey()
        val path = absolute(4096)
        val flags = int()
        verify(flags in 0..3)
        val seen = mutableSetOf<String>()
        val rows = List(count(2048, 8)) {
            val name = string(255)
            verify(name.validFolder() && seen.add(name))
            WorkspaceFolders.Folder(name, flag())
        }
        WorkspaceFolders(source, stamp, location, path, flags and 1 != 0, flags and 2 != 0, rows)
    }
}

private suspend fun Project.launchWorkspace(slug: String? = null, body: Writer.() -> Unit): WorkspaceResult =
    call(46, changing = true, command = body) { type ->
        when {
            type == 2 -> WorkspaceResult.Opened(id())
            type == 3 && slug != null -> {
                val workspace = tree()
                verify(workspace.branch == "ms/$slug", Failure.Conflict)
                WorkspaceResult.Created(workspace)
            }
            else -> throw ProjectException(ProjectIssue.Check)
        }
    }

suspend fun Project.open(folders: WorkspaceFolders): WorkspaceResult {
    verify(folders.source === this, Failure.Conflict)
    return launchWorkspace { browse(folders.location, folders.stamp) }
}

suspend fun Project.open(
    project: WorkspaceProject, workspace: WorkspaceTree, agent: AgentProgram? = null,
): WorkspaceResult {
    verify(task == null)
    verify(project.source === this && workspace in project.workspaces && !workspace.missing, Failure.Conflict)
    verify(agent == null || agent in project.agents)
    return launchWorkspace {
        int(1)
        blob(workspace.key.fromBase64())
        string(agent?.command.orEmpty())
    }
}

suspend fun Project.create(
    project: WorkspaceProject, base: WorkspaceBase, slug: String, agent: AgentProgram? = null,
): WorkspaceResult {
    verify(project.source === this && base in project.bases, Failure.Conflict)
    verify(agent == null || agent in project.agents)
    if (slug.isEmpty() || slug != WorkspaceProject.slug(slug)) throw ProjectException(ProjectIssue.Invalid)
    if (project.conflict(slug)) throw ProjectException(ProjectIssue.Conflict)
    return launchWorkspace(slug) {
        int(2)
        blob(base.key.fromBase64())
        string(slug)
        string(agent?.command.orEmpty())
    }
}
