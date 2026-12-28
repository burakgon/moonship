package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Conversation
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What an "@" offers beside files, how a name goes on past a blank, and which commands a "/" within a message offers. */
class OtherNamesTest {
    private fun talk(name: String, open: Boolean = false) = OtherTalk(Reached(name, agent = "claude", session = "3f2a-" + name.filter(Char::isLetter)), "orbit", 0, open)
    private val others = OtherNames(
        talks = listOf(talk("Mend the parser", open = true), talk("Foreign keys"), talk("Survey of parsers"), talk("Don't merge yet"), talk("Şema için notlar"), talk("Row heights"), talk("Release notes")),
        projects = listOf("orbit" to "/work/orbit", "notes" to "/work/my notes"),
        agents = listOf(Reached("Claude Code · Work", agent = "claude@work"), Reached("Codex", agent = "codex")))
    private val files = NamedFiles.of((0 until 9).map { "src/part$it.kt" } + listOf("src/parser.kt", "src/nothing_else.kt", "docs/My File.md", "docs/foreignKeys.md"))

    private fun rows(typed: String, of: OtherNames = others) = named(files, typed, emptyList(), of).map { it.name }

    @Test fun whatIsWrittenAfterTheSignIsANameUntilItIsProse() {
        fun name(text: String, caret: Int = text.length) = nameWritten(text, text.indexOf('@'), caret)
        assertEquals("", name("See @"))
        assertEquals("Foreign ", name("See @Foreign "))
        assertEquals("Foreign Sub", name("See @Foreign Sub"))
        assertEquals("Fore", name("See @Foreign Sub", 9))
        for (prose in listOf("meet @ 5pm", "@Foreign\n", "@alice and bob@example.com", "@My File.ts:12", "@My File.ts:12-30.", "(@My File)", "@a\tb")) assertNull(prose, name(prose))
        assertEquals("a bracket of its own", "My File (old)", name("(@My File (old)"))
        assertEquals("Foreign can ", finished("Foreign can you"))
        assertEquals("", finished("Foreign"))
    }

    @Test fun aNameGoesOnPastItsBlanksAsLongAsAnythingIsCalledSo() {
        fun looked(text: String) = sought(text, text.length) { others.goOn(it) || files.goOn(it) }
        assertEquals(Sought(true, 4, 12, "Foreign"), looked("See @Foreign"))
        assertEquals("the blank behind it", Sought(true, 4, 13, "Foreign "), looked("See @Foreign "))
        assertEquals(Sought(true, 4, 15, "mend the p"), looked("See @mend the p"))
        assertEquals("a file with a blank", Sought(true, 0, 10, "my file.m"), looked("@my file.m"))
        assertEquals("in quotes", Sought(true, 0, 9, "my file"), looked("@\"my file"))
        assertNull("nothing goes on so: these are words", looked("See @Foreign can you"))
        assertNull(looked("Ask @codex to look"))
        assertEquals("either apostrophe", "don’t me", looked("@don’t me")?.word)
        assertEquals("letters of another language", "sema ic", looked("@sema ic")?.word)
        // Until the computer has told of its conversations the words may be the name of one.
        assertEquals("some words here", sought("@some words here", 16) { OtherNames(coming = true).goOn(it) }?.word)
    }

    @Test fun filesComeFirstThenConversationsAndProjectsThenWhatOnlyHasTheLetters() {
        assertEquals(listOf("parser.kt", "Mend the parser", "Survey of parsers"), rows("parser"))
        assertEquals("what begins so stands before what has it", listOf("foreignKeys.md", "Release notes", "Foreign keys"), rows("re"))
        assertEquals("a project under them, and what has the letters alone last", listOf("Release notes", "notes", "nothing_else.kt"), rows("note"))
        assertEquals("agents, where nothing else begins so", listOf("Codex"), rows("cod"))
        assertEquals("by its own name or that of its account", listOf("Claude Code · Work"), rows("claude"))
        assertEquals(listOf("Code of the parser"), rows("cod", others.copy(talks = listOf(talk("Code of the parser")))))
        assertTrue(rows("nowhere at all").isEmpty())
        assertEquals("five of the conversations, three of the projects", listOf(5, 3), OtherNames(List(9) { talk("Orbit ${'a' + it}") }, List(9) { "orbit$it" to "/work/$it" }).let { many ->
            named(null, "orbit", emptyList(), many).groupBy { it.kind }.values.map { it.size } })
    }

    @Test fun withNothingTypedTheFilesLeaveRoomForTheConversations() {
        val all = named(files, "", emptyList(), others)
        assertEquals(12, all.size)
        assertEquals(7, all.takeWhile { it.kind == Suggestion.Kind.File || it.kind == Suggestion.Kind.Folder }.size)
        assertEquals(listOf("Mend the parser", "Foreign keys", "Survey of parsers", "Don't merge yet", "Şema için notlar"), all.drop(7).map { it.name })
        assertEquals("where there are none the files have it all", 12, rows("", OtherNames()).size)
        assertEquals("and while the conversations are on their way no file is there that goes again", 7, rows("", OtherNames(coming = true)).size)
    }

    @Test fun pastABlankOnlyWhatHasAllOfItIsOffered() {
        assertEquals(listOf("Mend the parser"), rows("mend the"))
        assertEquals(listOf("My File.md"), rows("my fi"))
        assertEquals(listOf("Don't merge yet"), rows("don’t me"))
        assertEquals("by its letters alone a name is found in one word", listOf("nothing_else.kt") to emptyList<String>(), rows("nthels") to rows("nth ls"))
    }

    @Test fun whatIsChosenStandsInTheWordsAsAnyAgentCanReachIt() {
        fun put(typed: String, name: String) = named(files, typed, emptyList(), others).first { it.name == name }.puts
        assertEquals("@src/parser.kt", put("parser", "parser.kt"))
        assertEquals("@\"docs/My File.md\"", put("my file", "My File.md"))
        assertEquals("“Mend the parser” (moonship chat read claude:3f2a-Mendtheparser)", put("mend", "Mend the parser"))
        assertEquals("@/work/orbit", put("orbit", "orbit"))
        assertEquals("@\"/work/my notes\"", put("notes", "notes"))
        assertEquals("“Codex” (moonship ask codex)", put("codex", "Codex"))
        val at = sought("See @mend the", 13) { others.goOn(it) }!!
        val whole = "See “Mend the parser” (moonship chat read claude:3f2a-Mendtheparser) "
        assertEquals(whole to whole.length, inPlace("See @mend the", at, put("mend the", "Mend the parser")))
    }

    @Test fun conversationsAreCalledAsTheListCallsThemAndTheOwnIsLeftOut() {
        val rows = listOf(Conversation("claude", "a", "first words", "/work/orbit", 30, terminal = 4), Conversation("codex", "b", "Closed one", "/work/notes", 20),
            Conversation("claude", "c", "The own", "/work/orbit", 10, terminal = 7), Conversation("claude", "d", "Goes away", "/work/orbit", 5, terminal = 9))
        val talks = OtherNames.talks(rows, mapOf(4 to "Mend the parser", 7 to "The own"), own = 7) { it.substringAfterLast('/') }
        assertEquals(listOf("Mend the parser" to true, "Closed one" to false, "Goes away" to false), talks.map { it.reached.name to it.open })
        assertEquals(listOf("orbit", "notes", "orbit"), talks.map { it.project })
        assertEquals("“Closed one” (moonship chat read codex:b)", talks[1].reached.words)
        assertEquals("new work has none of its own", 4, OtherNames.talks(rows, emptyMap(), own = null) { it }.size)
    }

    @Test fun withinAMessageOnlyWhatTheAgentWasGivenByFilesAndWhatLeavesTheMessageAsItIsIsOffered() {
        fun command(name: String, from: String?, about: String = "", short: String = "") = JSONObject().put("name", name).put("about", about).putOpt("from", from).put("short", short)
        val commands = listOf(command("/tidy", "project", "Tidies the whole tree before a commit, in every folder", "Tidies up"), command("review-notes", "you"), command("/orbit:bench", "plugin orbit"),
            command("/compact", "agent"), command("/init", null))
        val model = JSONObject().put("id", "model").put("name", "Model").put("value", "opus").put("choices", JSONArray(listOf(JSONObject().put("id", "opus").put("name", "Opus"))))
        val state = toldLine(state = JSONObject().put("phase", "quiet").put("can", JSONArray(listOf("clear", "compact"))).put("options", JSONArray(listOf(model)))).state
        fun offered(typed: String) = Slash.within(commands, "claude", state, typed) { "words" }
        assertEquals(listOf("/tidy", "/review-notes", "/orbit:bench", "/model"), offered("/").map { it.first })
        assertEquals(listOf("/tidy"), offered("/ti").map { it.first })
        assertEquals("in few words, where it has such", listOf("Tidies up"), offered("/ti").map { it.second })
        assertEquals("a part of its name", listOf("/review-notes"), offered("/no").map { it.first })
        assertEquals(listOf("/orbit:bench"), offered("/ben").map { it.first })
        assertTrue("its middle is none", offered("/idy").isEmpty())
        assertEquals("done at once", listOf(Slash.Run.Model), offered("/mo").map { it.third?.run })
        assertTrue("a computer of before says nothing of where they are from", Slash.within(listOf(command("/tidy", null)), "claude", null, "/") { "" }.isEmpty())
    }
}
