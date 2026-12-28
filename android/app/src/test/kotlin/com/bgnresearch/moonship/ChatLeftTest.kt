package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatLeftTest {
    @Test fun thePlaceOfAKeyIsReadAsItsName() {
        assertEquals("Publish with `NPM_TOKEN`, now", KeyPlace.named("Publish with ⟦NPM_TOKEN⟧, now", marked = true))
        assertEquals("`a` with NPM_TOKEN", KeyPlace.named("`a` with ⟦NPM_TOKEN⟧", marked = true))
        assertEquals("Publish with NPM_TOKEN", namesAlone("Publish with ⟦NPM_TOKEN⟧").replace("`", ""))
        assertEquals("⟦no key⟧", KeyPlace.named("⟦no key⟧"))
        assertEquals(listOf("A", "B_2"), KeyPlace.names("⟦A⟧ ⟦B_2⟧ ⟦A⟧ ⟦2⟧"))
    }

    @Test fun aKeyIsOneThingInTheField() {
        val names = PieceNames(null, "", emptyMap(), emptyList(), mapOf("NPM_TOKEN" to "35Mn"))
        val pieces = names.pieces("Publish with(⟦NPM_TOKEN⟧) and:⟦OTHER⟧")
        assertEquals(listOf("NPM_TOKEN •••• 35Mn", "OTHER"), pieces.map { it.name })
        assertTrue(pieces.all { it.sort == PieceSort.Key })
        assertEquals(13, pieces[0].from)
        assertEquals(24, pieces[0].to)
    }

    @Test fun anotherKeyOfTheSameKindHasANameOfItsOwn() {
        val key = KeyForms.Found("NPM_TOKEN", "one")
        assertEquals("NPM_TOKEN", keyName(key, emptyList()) { null })
        assertEquals("the same one again", "NPM_TOKEN", keyName(key, listOf("NPM_TOKEN")) { "one" })
        assertEquals("NPM_TOKEN_2", keyName(key, listOf("NPM_TOKEN")) { "two" })
        assertNull("no more than eight", keyName(key, (1..8).map { "K$it" }) { null })
    }

    @Test fun aCommandNamesThePageItWorkedWith() {
        assertEquals(StepPage(4, "http://localhost:3000"), pageOf("moonship browser open http://localhost:3000", "4\nOrbit\n"))
        assertEquals(StepPage(6, null), pageOf("cd /orbit && moonship browser click 6 '#save'", ""))
        assertNull(pageOf("moonship browser list", "4"))
        assertNull(pageOf("moonship browser close 4", ""))
        assertNull(pageOf("grep browser 6", ""))
    }

    private fun scripts(command: String) = ScriptsWithin.of(command).map { command.substring(it.from, it.to) to it.ending }

    @Test fun aScriptInACommandIsFound() {
        assertEquals(listOf("import json\nprint(1)" to "py"), scripts("cd /orbit && python3 - <<'PY'\nimport json\nprint(1)\nPY\nls"))
        assertEquals(listOf("let a = 1" to "ts"), scripts("cat > src/app.ts <<EOF\nlet a = 1\nEOF"))
        assertEquals(listOf("select 1" to "sql"), scripts("run <<SQL\nselect 1\nSQL"))
        assertEquals(listOf("console.log(\"a\")" to "js"), scripts("node -e 'console.log(\"a\")' | wc"))
        assertEquals(listOf("print(\\\"a\\\")" to "py", "ls" to "sh"), scripts("python3 -c \"print(\\\"a\\\")\"; bash -lc 'ls'"))
        assertEquals(emptyList<Any>(), scripts("grep -e 'let' a.ts"))
        assertEquals(emptyList<Any>(), scripts("cat <<EOF\nhello\nEOF"))
        assertEquals(emptyList<Any>(), scripts("python3 -c 'print(1)"))
    }

    @Test fun aScriptHasTheColoursOfItsLanguage() {
        val command = "node -e 'const a = 1 // one'"
        val tones = ScriptsWithin.tokens(command)
        val word = command.indexOf("const")
        assertTrue(CodeToken(word, word + 5, CodeTone.Word) in tones)
        assertTrue(tones.any { it.tone == CodeTone.Comment && it.start == command.indexOf("//") })
        val sorted = tones.sortedBy { it.start }
        assertTrue(sorted.zipWithNext().all { (one, other) -> one.end <= other.start })
    }
}
