package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PieceNamesTest {
    private val files = NamedFiles.of(listOf("src/feed.rs", "src/app/feed.rs", "src/app/talk/view.rs", "docs/my notes.md", "README.md", "../server/main.rs", "Makefile"))
    private val names = PieceNames(files, "/w/orbit", mapOf("/review" to false, "/tidy" to true, "/orbit:plan" to true), listOf("[photo.jpg]", "[parser.rs, lines 12 to 30]"))

    /** Each thing in [text] by its own words, with what it is called. */
    private fun named(text: String, names: PieceNames = this.names) = names.pieces(text).map { text.substring(it.from, it.to) to it.name }

    @Test fun `a file, a folder and a place in a file are one thing each`() {
        assertEquals(listOf("@src/feed.rs" to "feed.rs", "@src/app/talk/" to "talk/", "@src/app" to "app"), named("Move @src/feed.rs to @src/app/talk/ or @src/app").map { it.first to it.second })
        assertEquals(listOf(PieceSort.File, PieceSort.Folder, PieceSort.Folder), names.pieces("Move @src/feed.rs to @src/app/talk/ or @src/app").map { it.sort })
        val (one, two, three) = names.pieces("@README.md:12 @README.md#L4-L9, and @README.md:3-7.")
        assertEquals(listOf("README.md:12", "README.md#L4-L9", "README.md:3-7"), listOf(one, two, three).map { it.name })
        assertEquals(listOf(12, 4, 3), listOf(one, two, three).map { it.line })
        assertEquals("README.md", one.leads)
        // By its whole path, by one from here, and beside the folder.
        assertEquals(listOf("@/w/orbit/README.md" to "README.md", "@./Makefile" to "Makefile", "@../server/main.rs" to "main.rs"), named("@/w/orbit/README.md @./Makefile @../server/main.rs"))
        assertEquals(listOf("@\"docs/my notes.md\"" to "my notes.md"), named("Look at @\"docs/my notes.md\", please"))
        assertEquals("@\"docs/my notes.md\"", namedAt("docs/my notes.md"))
    }

    @Test fun `what is not there, or is no name, stays words`() {
        for (text in listOf("@src/gone.rs", "ada@README.md", "@", "@\"", "@\"\"", "@README.mdx", "@README.md:", "@src/feed.rs:x", "@README.md:12 is".replace("README", "gone"), "x/review", "/reviews", "/review/of", "See /review", "[photo.png]", "@media")) {
            val found = named(text)
            assertEquals(text, if (text == "@README.md:") listOf("@README.md" to "README.md") else emptyList<Pair<String, String>>(), found)
        }
        assertEquals("nobody told of the files yet", emptyList<Any>(), named("@README.md", PieceNames.None))
    }

    @Test fun `what ends a sentence is no part of a name, and a bracket may stand before it`() {
        assertEquals(listOf("@README.md" to "README.md"), named("(see @README.md)."))
        assertEquals(listOf("@README.md" to "README.md"), named("“@README.md”"))
        assertEquals(listOf("@README.md" to "README.md"), named("@README.md?!"))
    }

    @Test fun `a command stands at the beginning, and one the agent was given by a file anywhere`() {
        assertEquals(listOf("/review" to "/review", "/tidy" to "/tidy", "/orbit:plan" to "/orbit:plan"), named(" /review then /tidy, or /orbit:plan."))
        assertEquals(listOf("/tidy" to "/tidy"), named("Do /review and /tidy"))
        assertEquals(emptyList<Any>(), named("in /tidy/up"))
    }

    @Test fun `names in code stay letters`() {
        assertEquals(emptyList<Any>(), named("`@README.md`"))
        assertEquals(listOf("@Makefile" to "Makefile"), named("``@README.md ` x`` @Makefile"))
        assertEquals(listOf("@Makefile" to "Makefile"), named("One ` tick, @Makefile"))
        assertEquals(listOf("@Makefile" to "Makefile"), named("```\n@README.md\n```\n@Makefile"))
        assertEquals(emptyList<Any>(), named("```sh\n@README.md\n/tidy"))
    }

    @Test fun `files of one name are told apart by the folders they are in`() {
        assertEquals(listOf("src/feed.rs", "app/feed.rs:7", "Makefile"), named("@src/feed.rs @src/app/feed.rs:7 @Makefile").map { it.second })
        assertEquals("the same one twice is not told apart", listOf("feed.rs", "feed.rs:7"), named("@src/feed.rs @src/feed.rs:7").map { it.second })
    }

    @Test fun `a conversation, an agent and a computer are called by their names`() {
        val talk = Reached("Mend the “parser”", null, "claude", "3f2a9c1e-77")
        assertEquals("“Mend the \"parser\"” (moonship chat read claude:3f2a9c1e-77)", talk.words)
        val far = Reached("Feed", "my studio", "codex", "s1")
        assertEquals("“Feed” (moonship --on 'my studio' chat read codex:s1)", far.words)
        assertEquals("“Work” (moonship ask claude@work)", Reached("Work", agent = "claude@work").words)
        assertEquals("“workbench” (moonship --on workbench)", Reached("workbench", on = "workbench").words)
        val text = "See ${far.words} and ask ${Reached("Work", agent = "claude@work").words} on ${Reached("workbench", on = "workbench").words}."
        val all = names.pieces(text)
        assertEquals(listOf(PieceSort.Talk, PieceSort.Agent, PieceSort.Computer), all.map { it.sort })
        assertEquals(listOf("Feed", "Work", "workbench"), all.map { it.name })
        assertEquals(far, all.first().reached)
        assertEquals(3, Reached.all(text).size)
        // Another command is no name, and one that hides much in its name stands there with all of it.
        for (other in listOf("“Feed” (moonship close 4)", "“Feed” (moonship )", "“Feed” (rm -r x)", "“${"long ".repeat(20)}” (moonship chat read claude:a)", "“Feed\n” (moonship chat read claude:a)")) assertEquals(other, emptyList<Any>(), named(other))
        val long = Reached("w".repeat(200), agent = "claude", session = "a")
        assertEquals(long.words, named(long.words).single().first)
        assertNull(Reached.at("Feed", 0))
    }

    @Test fun `a mark stands for what goes beside the words`() {
        assertEquals(listOf("[photo.jpg]" to "photo.jpg", "[parser.rs, lines 12 to 30]" to "parser.rs, lines 12 to 30"), named("Like [photo.jpg] in [parser.rs, lines 12 to 30]"))
    }

    @Test fun `a very long text is not looked through`() = assertEquals(emptyList<Any>(), named("@README.md " + "x".repeat(200_000)))
}
