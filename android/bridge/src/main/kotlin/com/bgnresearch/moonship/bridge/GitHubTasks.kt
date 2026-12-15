package com.bgnresearch.moonship.bridge

import org.json.JSONObject

class GitHubTasks internal constructor(val repository: String, val items: List<GitHubTask>)

class GitHubTask internal constructor(
    val repository: String,
    val number: Int,
    val kind: Kind,
    val title: String,
    val author: String,
    val state: State,
) {
    enum class Kind { Issue, Pull }
    enum class State { Open, Closed, Draft, Merged }

    val reference get() = "$repository#$number"
    val url get() = "https://github.com/$repository/" + if (kind == Kind.Issue) "issues/$number" else "pull/$number"
}

private val owner = Regex("[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?")
private val repository = Regex("[A-Za-z0-9._-]{1,100}")

private fun String.isRepository(): Boolean {
    val name = substringAfter('/')
    return '/' in this && substringBefore('/').matches(owner) && name.matches(repository) &&
        name != "." && name != ".."
}

internal fun String.isGitHubReference(): Boolean {
    val number = substringAfter('#', "").toIntOrNull() ?: return false
    return number > 0 && endsWith("#$number") && substringBefore('#').isRepository()
}

/** The computer supplies labels and item identity. Generate a canonical URL
 * locally and require exact agreement before showing any browser action. */
internal fun JSONObject.tasks(): GitHubTasks {
    val repo = text("repo")
    verify(repo.isRepository())
    val rows = getJSONArray("items")
    verify(rows.length() <= 200, Failure.Overflow)
    val numbers = mutableSetOf<Int>()
    return GitHubTasks(repo, List(rows.length()) { index ->
        with(rows.getJSONObject(index)) {
            val id = number("number").also { verify(it in 1L..Int.MAX_VALUE.toLong()) }.toInt()
            verify(numbers.add(id))
            val kind = when (text("kind")) {
                "issue" -> GitHubTask.Kind.Issue
                "pr" -> GitHubTask.Kind.Pull
                else -> throw LinkException(Failure.Invalid)
            }
            val state = when (text("state")) {
                "open" -> GitHubTask.State.Open
                "closed" -> GitHubTask.State.Closed
                "draft" -> GitHubTask.State.Draft
                "merged" -> GitHubTask.State.Merged
                else -> throw LinkException(Failure.Invalid)
            }
            verify(kind == GitHubTask.Kind.Pull || state == GitHubTask.State.Open || state == GitHubTask.State.Closed)
            val title = text("title")
            val author = text("author")
            verify(title.safeLabel(4096) && (author.isEmpty() || author.safeLabel(256)))
            GitHubTask(repo, id, kind, title, author, state).also { verify(it.url == text("url")) }
        }
    })
}
