package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Conversation

// What an "@" names beside the files of its folder: the other conversations of the computer the words go to, open and closed, and under them its projects and its agents. Each goes into the words as
// what it is called and how it is reached, so that any agent can do something with it. What stands first, and how it goes on past a blank, is as in the window (`app/talk/others.rs`,
// `app/talk/named_on.rs`).
//
// Where a name goes on past a blank, and where it ends, is as in T3 Code's composer, under the MIT License: see LICENSE-T3CODE.

/** Another conversation, as a message can name it: of the project [project], and when it was [used] last, in ms by its computer's clock. */
internal data class OtherTalk(val reached: Reached, val project: String, val used: Long, val open: Boolean)

/** All of that for one field. */
internal data class OtherNames(
    /** The one used last first. */
    val talks: List<OtherTalk> = emptyList(),
    /** What each is called, and its folder. */
    val projects: List<Pair<String, String>> = emptyList(),
    val agents: List<Reached> = emptyList(),
    /** Its computer has yet to tell of its conversations. */
    val coming: Boolean = false,
) {
    /** Whether anything is called so that it goes on from the words that are [finished]. */
    fun goOn(finished: String): Boolean = finished.nameFold().let { words -> coming || (talks.asSequence().map { it.reached.name } + projects.map { it.first } + agents.map { it.name }).any { words in it.nameFold() } }

    companion object {
        /** The most conversations, and the most projects or agents, of a list; and how many files stand before them where nothing is typed yet. */
        const val TALKS = 5
        const val PROJECTS = 3
        const val FILES_FIRST = 7

        /** What the computer told of its conversations in [rows], those open as [called] by the list, but for that of the Terminal [own], which the words are written in. */
        fun talks(rows: List<Conversation>, called: Map<Int, String>, own: Int?, project: (String) -> String): List<OtherTalk> =
            rows.filter { own == null || it.terminal != own }.map { row ->
                val open = row.terminal?.let(called::get)
                OtherTalk(Reached(visibleText(open?.ifBlank { null } ?: row.title), agent = row.agent, session = row.id), project(row.folder), row.used, open != null)
            }
    }
}

/** What a message to this computer names beside files: all but the conversation of the Terminal [own], which it is written in, and the project at [root], whose files are there already. */
internal fun Computer.otherNames(own: Int?, root: String?): OtherNames {
    val listing = projects.listing
    val belongs = Belongs.of(listing, null)
    val rows = conversations.rows.orEmpty()
    val called = HashMap<Int, String>()
    for (row in rows) row.terminal?.let(sessions::get)?.takeIf { !it.closing }?.let { called[it.id] = it.tabTitle }
    val roots = hashSetOf("", root.orEmpty())
    return OtherNames(OtherNames.talks(rows, called, own, belongs::project), listing.workspaces.filter { !it.temp && !it.archived && !it.gone && roots.add(it.root) }.map { it.project to it.root },
        agentProfiles.orEmpty().filter { !it.hidden }.map { Reached(it.title, agent = it.id) }, coming = conversations.awaited)
}

/** As names are compared everywhere, and either apostrophe is the other: a phone writes one of them by itself. */
private fun String.nameFold() = fileFold().replace('’', '\'')

/** How near a [name] is to what was [typed]: the same, it begins so, it has that; none where it does not. */
private fun near(name: String, typed: String): Int? {
    val folded = name.nameFold()
    return when {
        folded.startsWith(typed) -> if (folded.length == typed.length) 0 else 1
        typed in folded -> 2
        else -> null
    }
}

/** What an "@" offers for what was [typed] after it: the [files] whose name has that, then the conversations and the projects, then files that only have its letters, and the agents where nothing
 * else begins so. Past a blank only what has all of it in its name: whatever has some of its letters would be found for every sentence. */
internal fun named(files: NamedFiles?, typed: String, lately: List<String>, others: OtherNames): List<Suggestion> {
    val words = typed.nameFold()
    val long = typed.any(Char::isWhitespace)
    var ranked = files?.ranked(typed, lately).orEmpty().let { all -> if (long) all.filter { it.first < NamedFiles.LETTERS } else all }
    val talks = others.talks.mapNotNull { one -> near(one.reached.name, words)?.let { it to one } }.sortedBy { it.first }.take(OtherNames.TALKS)
    val projects = if (typed.isEmpty()) emptyList() else others.projects.mapNotNull { one -> near(one.first, words)?.let { it to one } }.sortedBy { it.first }.take(OtherNames.PROJECTS)
    if (typed.isEmpty() && (talks.isNotEmpty() || others.coming)) ranked = ranked.take(OtherNames.FILES_FIRST)
    val begins = (ranked.map { it.first } + talks.map { it.first } + projects.map { it.first }).any { it <= 1 }
    val agents = if (typed.isEmpty() || begins) emptyList() else others.agents.filter { one -> listOf(one.name, one.agent.orEmpty()).any { name -> near(name, words).let { it != null && it <= 1 } } }.take(OtherNames.PROJECTS)
    ranked = ranked.take((NamedFiles.MOST - talks.size - projects.size - agents.size).coerceAtLeast(0))
    val (near, loose) = ranked.partition { it.first < NamedFiles.LETTERS }
    return near.map { Suggestion.file(it.second) } + talks.map { Suggestion.talk(it.second) } + projects.map { Suggestion.project(it.second.first, it.second.second) } +
        loose.map { Suggestion.file(it.second) } + agents.map(Suggestion::agent)
}

/** The name after the "@" at [at] of [text] where the caret is at [caret], which may go on past blanks: none where the words are prose. A blank stands right behind the "@", a line ends in them, another
 * "@" does, a place in a file, or the bracket they began in. */
internal fun nameWritten(text: String, at: Int, caret: Int): String? {
    val typed = text.substring(at + 1, caret)
    if (typed.isEmpty()) return typed
    if (typed.first().isWhitespace() || typed.any { it == '\n' || it == '\r' || it == '\t' || it == '@' }) return null
    if (at > 0 && text[at - 1] == '(' && typed.count { it == ')' } > typed.count { it == '(' }) return null
    return typed.takeUnless { typed.any(Char::isWhitespace) && LINES_OF.containsMatchIn(typed.trimEnd { !it.isLetterOrDigit() && it != '_' && it != '/' }) }
}

/** What of a name has its last blank behind it: of these words one must have all for the list to stay. */
internal fun finished(typed: String): String = typed.substring(0, typed.indexOfLast(Char::isWhitespace) + 1)

private val LINES_OF = Regex("[^:]:\\d+(?:-\\d+)?$")
