package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** A change is read whole where its step stands: each line with the number it has in its file, and with what changed within it. */
class ChatChangedTest {
    /** Each line as it is seen, its number and its sign before it. */
    private fun ChatChanged.shown() = files.flatMap { it.places }.flatMap { it.lines }.map { line ->
        listOfNotNull(line.number?.toString(), when (line.tone) { Tone.Added -> "+"; Tone.Removed -> "−"; else -> " " }, line.text).joinToString(" ")
    }
    private fun of(diff: String) = ChatChanged.read(diff, ChatChanged.MOST)
    private fun added(lines: Int) = "--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1,$lines @@\n" + (1..lines).joinToString("") { "+line $it\n" }

    @Test fun eachLineHasTheNumberItHasInItsFile() {
        val change = of("--- a/src/draw.rs\n+++ b/src/draw.rs\n@@ -8,4 +8,5 @@\n fn draw() {\n-    old();\n+    new();\n+    more();\n a\n b\n@@ -98,2 +99,1 @@ fn end() {\n-gone\n end\n")
        assertEquals(listOf("8   fn draw() {", "9 −     old();", "9 +     new();", "10 +     more();", "11   a", "12   b", "98 − gone", "99   end"), change.shown())
        assertEquals(listOf("src/draw.rs"), change.files.map { it.path })
        assertEquals("a press on its name leads to what changed first", 9, change.files.single().first)
        assertEquals("two places of it stand apart", 2, change.files.single().places.size)
        assertEquals(8 to 0, change.count to change.more)
        assertEquals(2, change.digits)
    }

    /** The cases are those of the window's `difference`. */
    @Test fun onlyWhatChangedWithinALineIsMarkedAndNoSignIsCutInTwo() {
        for ((old, new, gone, came) in listOf(
            listOf("    let step = self.panes[2].measure();", "    for pane in &mut self.panes {", "", ""),
            listOf("    draw(a, b);", "    paint(a, b);", "draw", "paint"),
            listOf("let x = pink", "let x = blue", "pink", "blue"),
            listOf("İl: Ada", "İl: Ankara", "d", "nkar"),
            listOf("e\u0301 good", "e good", "e\u0301", "e"),
            listOf("ab", "abc", "", "c"),
            listOf("ababa", "aba", "ba", ""),
        )) {
            val (one, other) = difference(old, new)
            assertEquals(listOf(gone, came), listOf(one?.let(old::substring).orEmpty(), other?.let(new::substring).orEmpty()))
        }
    }

    @Test fun eachLineThatCameIsHeldAgainstTheOneInItsPlaceBefore() {
        fun marks(diff: String) = of(diff).files.flatMap { it.places }.flatMap { it.lines }.mapNotNull { line -> line.part?.let { (if (line.tone == Tone.Added) "+" else "−") + line.text.substring(it) } }
        assertEquals(listOf("−pink", "+blue"), marks("@@ -1,2 +1,2 @@\n a\n-let ink = theme.pink;\n+let ink = theme.blue;\n"))
        assertEquals("a tab is four blanks wide, and the words after it stay marked", listOf("−pink", "+blue"), marks("@@ -1,2 +1,2 @@\n a\n-\tink(pink)\n+\tink(blue)\n"))
        assertEquals("lines with little in common are other lines", emptyList<String>(), marks("@@ -1 +1 @@\n-fn a() {}\n+struct Orbit;\n"))
        assertEquals(listOf("−1", "−2", "+3", "+4"), marks("@@ -1,2 +1,3 @@\n-one = 1\n-two = 2\n+one = 3\n+two = 4\n+three = 5\n"))
        assertEquals("that a file has no break at its end parts nothing", 2, marks("@@ -1 +1 @@\n-ink = 1\n\\ No newline at end of file\n+ink = 2\n\\ No newline at end of file\n").size)
    }

    /** Numbers of this phone would look like the file's. */
    @Test fun aPlaceThatIsNamedInWordsHasNoNumbers() {
        val change = of("--- a/x\n+++ b/x\n@@ ## 🚀 Kurulum\n-eski\n+yeni\n@@ çiz() Özet\n satır")
        assertEquals(listOf("− eski", "+ yeni", "  satır"), change.shown())
        assertEquals(listOf("## 🚀 Kurulum", "çiz() Özet"), change.files.single().places.map { it.name })
        assertEquals(0, change.digits)
        assertNull(change.files.single().first)
        assertEquals("nor one that has no place at all", listOf("− old", "+ new"), of("--- a/x\n+++ b/x\n-old\n+new\n").shown())
    }

    @Test fun eachOfSeveralFilesHasItsNameAndWhatBecameOfIt() {
        val change = of("--- a/a.rs\n+++ b/a.rs\n@@ -1,1 +1,1 @@\n-a\n+b\n--- a/old.rs\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-gone\n--- a/one.rs\n+++ b/lib/one.rs\n@@ -3 +3 @@\n-c\n+d\n--- a/b.rs\n+++ b/c.rs\n")
        assertEquals(listOf("a.rs null false", "old.rs null true", "lib/one.rs one.rs false", "c.rs b.rs false"), change.files.map { "${it.path} ${it.was} ${it.gone}" })
        assertEquals("the numbers begin anew with each", listOf("1 − a", "1 + b", "1 − gone", "3 − c", "3 + d"), change.shown())
        assertTrue("one that only moved has no lines", change.files.last().places.isEmpty())
    }

    /** What Git says of a file is none of its lines; what looks like that in the file is. */
    @Test fun onlyLinesOfTheFileAreShown() {
        val git = "diff --git a/b.txt b/b.txt\nnew file mode 100644\nindex 000..e69\n--- /dev/null\n+++ b/b.txt\n@@ -0,0 +1,2 @@\n+index 1\n+new file mode 100644\n"
        assertEquals(listOf("1 + index 1", "2 + new file mode 100644"), of(git).shown())
        assertEquals(listOf("1 − -- DROP TABLE x;", "1 + ++i;", "2   b", "1 − ---"),
            of("--- a/q.sql\n+++ b/q.sql\n@@ -1,2 +1,2 @@\n--- DROP TABLE x;\n+++i;\n b\n--- a/a.yml\n+++ b/a.yml\n@@ -1 +0,0 @@\n----\n").shown())
    }

    /** Another place begins where its line says so, whatever the one before said of itself. */
    @Test fun aPlaceThatHasFewerLinesThanItSaysEndsWithTheNext() {
        assertEquals(listOf("1   a", "2 + b", "90 − c"), of("@@ -1,5 +1,6 @@\n a\n+b\n@@ -90,1 +91,0 @@\n-c\n").shown())
    }

    @Test fun whatIsNotSeenIsShownByItsNameAndCopiedAsItWas() {
        val diff = "@@ -1,2 +1,3 @@\n \tif ready {\n+\t\tgo(\"\u202enow\");\n+a\r\n"
        assertEquals(listOf("1       if ready {", "2 +         go(\"‹U+202E›now\");", "3 + a"), of(diff).shown())
        assertEquals(" \tif ready {\n+\t\tgo(\"\u202enow\");\n+a", ChatChanged.copied(diff))
    }

    @Test fun ofAVeryLongChangeTheFirstLinesStandThereAndItSaysHowManyCome() {
        val change = of(added(1_240))
        assertEquals(listOf(400, 1_240, 840), listOf(change.shown().size, change.count, change.more))
        assertEquals("400 + line 400", change.shown().last())
        // No text is endless, and none of the lines is lost between two.
        val texts = change.files.single().places.single().texts
        assertEquals(List(10) { 40 }, texts.map { it.size })
        assertEquals(change.files.single().places.single().lines, texts.flatten())
    }

    @Test fun theColorsOfALineGoOnFromTheOneBeforeOnItsOwnSide() {
        val change = of("--- a/a.kt\n+++ b/a.kt\n@@ -1,4 +1,4 @@\n-val a = 1\n+/* begins\n and goes on\n-*/ gone\n+ends */ val b = 2\n val c = 3\n")
        val tones = change.files.single().places.single().lines.associate { it.text to it.tones.map { token -> it.text.substring(token.start, token.end) to token.tone } }
        assertEquals(listOf("val" to CodeTone.Word, "1" to CodeTone.Number), tones["val a = 1"])
        assertEquals(listOf("and goes on" to CodeTone.Comment), tones["and goes on"])
        assertEquals(listOf("ends */" to CodeTone.Comment, "val" to CodeTone.Word, "2" to CodeTone.Number), tones["ends */ val b = 2"])
        assertEquals(listOf("val" to CodeTone.Word, "3" to CodeTone.Number), tones["val c = 3"])
        assertTrue("one in no known language has none", of("--- a/a\n+++ b/a\n@@ -1 +1 @@\n-val a\n+val b\n").files.single().places.single().lines.all { it.tones.isEmpty() })
    }

    @Test fun whatIsDrawnAgainIsNotReadAgain() {
        val diff = added(12)
        assertSame(ChatChanged.of(diff), ChatChanged.of(diff))
    }
}
