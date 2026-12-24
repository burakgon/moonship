package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** A group that a person put projects of a computer in, for every list there is of them. */
data class ProjectGroup(
    /** Its computer knows it by this, whatever it is called. */
    val id: String,
    val name: String,
    /** Its colour, one of [WorkspaceInfo.COLORS] by its place; none where it has none, or one that is unknown here. */
    val color: Int?,
    /** Its projects by their folders, in the order of the list. */
    val projects: List<String>,
) {
    internal companion object {
        /** Those that hold projects of a list, which has these [roots]: each project in one of them at most. What does not read is left out by itself. */
        fun list(told: JSONArray?, roots: Collection<String>): List<ProjectGroup> {
            val free = roots.toHashSet()
            val ids = HashSet<String>()
            return (0 until minOf(told?.length() ?: 0, 1024)).mapNotNull { of(told?.opt(it)) }.mapNotNull { group ->
                val projects = group.projects.filter(free::remove)
                if (projects.isEmpty() || !ids.add(group.id)) null else group.copy(projects = projects)
            }
        }

        private fun of(item: Any?): ProjectGroup? {
            val json = item as? JSONObject ?: return null
            val id = (json.opt("id") as? String)?.takeIf { it.safeLabel(256) && it.none(Char::isWhitespace) } ?: return null
            val name = (json.opt("name") as? String)?.takeIf { it.isNotEmpty() } ?: return null
            val projects = json.opt("projects") as? JSONArray ?: return null
            return ProjectGroup(id, name, (json.opt("color") as? String)?.let(WorkspaceInfo.COLORS::indexOf)?.takeIf { it >= 0 },
                (0 until projects.length()).mapNotNull { projects.opt(it) as? String })
        }
    }
}
