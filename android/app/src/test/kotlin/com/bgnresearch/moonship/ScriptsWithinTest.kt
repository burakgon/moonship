package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The scripts in a command. */
class ScriptsWithinTest {
    /** Each as what its lines are and what the files of its language end in. */
    private fun within(command: String) = ScriptsWithin.of(command).map { command.substring(it.from, it.to) + " ." + it.ending }

    @Test fun whatAProgramReadsBetweenTwoWordsIsInItsLanguage() {
        assertEquals(listOf("print(1) .py"), within("python3 - <<'PY'\nprint(1)\nPY\nls"))
        assertEquals(listOf("let a = 1\nlet b = 2 .ts"), within("cat > a.ts <<EOF\nlet a = 1\nlet b = 2\nEOF"))
        assertEquals(listOf("select 1; .sql"), within("cat <<SQL | psql orbit\nselect 1;\nSQL"))
        // Its end is still on the way, and one of no language.
        assertEquals(listOf("print(\"🚀\") .py"), within("python3 <<EOF\nprint(\"🚀\")"))
        assertEquals(emptyList<String>(), within("cat <<EOF\nwords\nEOF"))
    }

    @Test fun whatStandsInQuotesBehindAnOptionIsOne() {
        assertEquals(listOf("console.log(1) .js"), within("node -e 'console.log(1)' && ls"))
        assertEquals(listOf("puts 1 .rb", "print(2) .py"), within("cd web && ruby -e \"puts 1\"; python3 -c 'print(2)'"))
        for (none in listOf("echo 'node -x' \"a\"", "grep -e 'a' b.txt", "ls -la")) assertEquals(none, emptyList<String>(), within(none))
    }

    @Test fun itsColoursAreThoseOfItsLanguageAndNoneGoesOverItsEnd() {
        val command = "python3 - <<'PY'\ndef a():\n    return 'x'\nPY\nls -la"
        val (script) = ScriptsWithin.of(command)
        val tokens = ScriptsWithin.tokens(command)
        assertTrue(tokens.any { command.substring(it.start, it.end) == "def" && it.start >= script.from })
        assertTrue(tokens.all { it.end <= script.from || it.start >= script.from && it.end <= script.to || it.start >= script.to })
    }
}
