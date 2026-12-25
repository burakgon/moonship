package com.bgnresearch.moonship

import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What an approval shows of what is asked: a change by its file and with all of its lines, a command as it is given. */
class ChatCardsTest {
    private fun card(vararg more: Pair<String, Any>) = JSONObject("""{"id":"a1","kind":"ask","of":"allow","title":"Make this edit?"}""")
        .apply { for ((name, value) in more) put(name, value) }

    /** Its lines, each behind a sign of what it is. */
    private fun Asked.drawn() = lines.map { line ->
        when (line.tone) { Tone.Added -> "+"; Tone.Removed -> "-"; Tone.Same -> " "; else -> "@" } + line.text
    }

    @Test fun anEditNamesItsFileAndShowsEveryLineOfTheChange() {
        val asked = Asked.of(card("what" to "src/render.rs", "diff" to "--- a/src/render.rs\n+++ b/src/render.rs\n@@ -1,3 +1,3 @@\n fn draw() {\n-    all();\n+    dirty();\n }\n"))
        assertEquals("src/render.rs", asked.file)
        assertNull("its title says it already", asked.what)
        assertEquals(listOf("@@@ -1,3 +1,3 @@", " fn draw() {", "-    all();", "+    dirty();", " }"), asked.drawn())
        assertEquals(1 to 1, asked.added to asked.removed)
        assertTrue(asked.change && asked.any)
        // An agent that says in words what it does to that file; and one outside of the folder.
        assertNull(Asked.of(card("what" to "Edit src/render.rs", "diff" to "--- a/src/render.rs\n+++ b/src/render.rs\n@@ -1 +1 @@\n-a\n+b")).what)
        assertEquals("~/.zshrc", Asked.of(card("diff" to "--- ~/.zshrc\n+++ ~/.zshrc\n@@ -1 +1 @@\n-a\n+b")).file)
    }

    @Test fun aNewFileIsNamedAsWell() {
        val asked = Asked.of(card("diff" to "--- /dev/null\n+++ b/CHANGELOG.md\n@@ -0,0 +1,2 @@\n+# 0.18.0\n+"))
        assertEquals("CHANGELOG.md", asked.file)
        assertEquals(listOf("@@@ -0,0 +1,2 @@", "+# 0.18.0", "+"), asked.drawn())
        assertEquals(2 to 0, asked.added to asked.removed)
    }

    @Test fun whatIsTakenAwayAndEachOfSeveralFilesIsNamedOverItsLines() {
        val gone = Asked.of(card("what" to "old.txt", "diff" to "--- a/old.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-so\n"))
        assertNull("the title must not say that it is edited", gone.file)
        assertEquals("old.txt", gone.gone)
        assertNull("its title says it already", gone.what)
        assertEquals(listOf("@old.txt", "@@@ -1 +0,0 @@", "-so"), gone.drawn())
        val two = Asked.of(card("diff" to "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-a\n+b\n--- a/b.txt\n+++ b/b.txt\n@@ -1 +1,2 @@\n a\n+c\n"))
        assertNull(two.file)
        assertEquals(listOf("@a.txt", "@@@ -1 +1 @@", "-a", "+b", "@b.txt", "@@@ -1 +1,2 @@", " a", "+c"), two.drawn())
        assertEquals(2 to 1, two.added to two.removed)
    }

    /** A change that takes away the files it is about, whole, asks just that. One that does more, or of which not all is here yet, does not. */
    @Test fun aChangeThatOnlyTakesFilesAwayAsksToDeleteThem() {
        fun gone(name: String) = "--- a/$name\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-one\n"
        fun asked(diff: String, what: String = "n.md, m.md") = Asked.of(card("what" to what, "diff" to diff))
        assertEquals("n.md", asked(gone("n.md"), "n.md").gone)
        assertEquals("n.md, m.md", asked(gone("n.md") + gone("m.md")).gone)
        assertEquals("n‹U+202E›.md", asked(gone("n\u202E.md"), "n\u202E.md").gone)
        for (diff in listOf(gone("n.md") + "--- a/m.md\n+++ b/m.md\n@@ -1 +1 @@\n-a\n+b\n", gone("n.md"), "@@ -1 +0,0 @@\n-one\n")) {
            assertNull(diff, asked(diff).gone)
            assertEquals("What it is about stands there then.", "n.md, m.md", asked(diff).what)
        }
        assertNull(asked("--- a/n.md\n+++ b/n.md\n@@ -1 +1 @@\n-a\n+b\n", "n.md").gone)
        assertNull(Asked.of(card("what" to "n.md", "code" to "rm n.md")).gone)
    }

    /** What is taken out as "-- so" and put in as "++ so" looks like the head of a file, and a line may begin as a place does. */
    @Test fun noLineOfAFileIsTakenForTheHeadOfOne() {
        val asked = Asked.of(card("diff" to "--- a/x.sql\n+++ b/x.sql\n@@ -1,3 +1,3 @@\n--- so it was\n+++ so it is\n @@ -1 +1 @@\n same\n\\ No newline at end of file\n"))
        assertEquals("x.sql", asked.file)
        assertEquals(listOf("@@@ -1,3 +1,3 @@", "--- so it was", "+++ so it is", " @@ -1 +1 @@", " same", "@\\ No newline at end of file"), asked.drawn())
        assertEquals(1 to 1, asked.added to asked.removed)
    }

    @Test fun aCommandIsShownAsItIsGiven() {
        val asked = Asked.of(card("code" to "set -e\necho \u202Ecod.exe\t\n", "why" to "To see", "what" to "in /srv"))
        assertEquals(listOf(" set -e␊", " echo ‹U+202E›cod.exe␉␊"), asked.drawn())
        assertEquals(listOf("in /srv", "To see", null), listOf(asked.what, asked.why, asked.partial))
        assertFalse(asked.change || asked.plan)
        // Nor can such a mark hide in a change or in the name of its file.
        val change = Asked.of(card("diff" to "--- a/x\u202E.sh\n+++ b/x\u202E.sh\n@@ -1 +1 @@\n-a\n+\u202Eb"))
        assertEquals("x‹U+202E›.sh", change.file)
        assertEquals("+‹U+202E›b", change.drawn().last())
    }

    @Test fun aPlanAndAFolderAreKnownForWhatTheyAre() {
        val choices = """{"id":"a1","of":"allow","title":"Start on this plan?","choices":[{"id":"go","name":"Yes, Go Ahead","main":true},{"id":"no","name":"Keep Planning","no":true}]}"""
        val plan = Asked.of(JSONObject(choices))
        assertTrue(plan.plan)
        assertFalse("it stands in the conversation", plan.any)
        val trust = Asked.of(card("trust" to true, "what" to "/Users/ada/Developer/orbit/", "why" to "It can run commands here."))
        assertEquals("orbit", trust.folder)
        assertEquals("the whole of it is to be read too", "/Users/ada/Developer/orbit/", trust.what)
        assertNull(Asked.of(card("what" to "/Users/ada")).folder)
    }

    /** Of a project with several repositories one card asks about them all: each folder stands there whole, by itself. */
    @Test fun theQuestionOfTrustNamesEachOfSeveralFolders() {
        val folders = listOf("/Users/ada/Developer/acme/web", "/Users/ada/Developer/acme/server")
        val several = card("trust" to true, "folders" to JSONArray(folders), "what" to folders.joinToString(), "why" to "It can run commands here.")
        val asked = Asked.of(several)
        assertEquals(folders, asked.folders)
        assertEquals("they are not said twice, nor is one of them alone in the title", null to null, asked.what to asked.folder)
        assertTrue(asked.any)
        assertEquals(folders, trustedIn(several))
        // One folder is what the card is about, as ever; no other card names any.
        for (one in listOf(card("trust" to true, "what" to folders[0]), card("trust" to true, "what" to folders[0], "folders" to JSONArray(folders.take(1))))) {
            assertEquals(Triple("web", folders[0], emptyList<String>()), Asked.of(one).let { Triple(it.folder, it.what, it.folders) })
            assertEquals(folders.take(1), trustedIn(one))
        }
        assertEquals(emptyList<String>(), trustedIn(several.put("trust", false)))
        // What the answer leaves is a sentence in each language, not words set one after the other.
        val more = folders + "/Users/ada/Developer/acme/docs/"
        for ((said, words) in listOf(
            trusted(folders, denied = false) to ("Trusted web and server" to "web ve server klasörlerine güvenildi"),
            trusted(folders.take(1), denied = false) to ("Trusted web" to "web klasörüne güvenildi"),
            trusted(more, denied = true) to ("Not trusted: web, server and docs" to "Güvenilmedi: web, server ve docs"),
        )) assertEquals(words, AppWords.says(said))
    }

    /** A tool's input may be one line of megabytes. */
    /** What an agent offers to allow from now on is said whole in Turkish, and what it is for stays as the agent has it. */
    @Test fun anAnswerThatHoldsFromNowOnIsSaidWholeInTurkish() {
        val words = EngineWords(File("src/main/res/raw/engine_words.tsv").readText())
        for ((english, turkish) in listOf(
            "Allow Edits for This Chat" to "Bu Sohbette Düzenlemelere İzin Ver",
            "Allow changes in ../notes in this chat" to "Bu sohbette ../notes içinde değişikliğe izin ver",
            "Always allow cargo bench and changes in ../notes in this chat" to "Bu sohbette cargo bench için ve ../notes içinde değişikliğe hep izin ver",
            "Always allow fetching from docs.rs in this chat" to "Bu sohbette docs.rs adresinden getirmeye hep izin ver",
            "Always allow reading etc/hosts in this chat" to "Bu sohbette etc/hosts okumaya hep izin ver",
            "Always allow git log and git diff in this chat" to "Bu sohbette git log and git diff için hep izin ver",
        )) assertEquals(turkish, words.say(english))
    }

    @Test fun aVeryLongLineComesInPiecesAndCountsAsOne() {
        val line = "x".repeat(1_999) + "🚀" + "y".repeat(3_000)
        val asked = Asked.of(card("diff" to "--- a/x\n+++ b/x\n@@ -0,0 +1 @@\n+$line"))
        val pieces = asked.lines.drop(1)
        assertEquals(line, pieces.joinToString("") { it.text })
        assertTrue(pieces.size == 3 && pieces.all { it.tone == Tone.Added && it.text.length <= 2_000 })
        assertFalse("no sign is cut in two", pieces.any { it.text.last().isHighSurrogate() })
        assertEquals(listOf(false, true, true), pieces.map { it.more })
        assertEquals(1, asked.added)
    }
}
