package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import java.util.Locale
import java.util.TimeZone
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What there is to know of something that was said besides its words, and how code and tables in it are read: as the window has them. */
class ChatSaidTest {
    private fun quote(from: String, text: String, code: String? = null) = JSONObject().put("from", from).put("text", text).putOpt("code", code)

    @Test fun whatAMessageQuotesIsTakenApartAsItWasPutTogether() {
        val all = listOf(quote("Claude Code", "## One **line** of it.\n\nTwo."), quote("src/a.rs:12", "let a = 1;\n```\nlet b = 2;", "rust"))
        val said = checkNotNull(quotesOf(withQuotes(all, "Why?\n\n> and this is mine")))
        assertEquals("Why?\n\n> and this is mine", said.own)
        assertEquals(listOf("Claude Code" to "## One **line** of it.\n\nTwo.", "src/a.rs:12" to "let a = 1;\n```\nlet b = 2;"), said.all.map { it.from to it.text })
        assertEquals(listOf(null, "rust"), said.all.map { it.code })
        assertEquals(listOf("One line of it.", "let a = 1;"), said.all.map { it.first })
        // One that says nothing beside its quote, one that quotes in a way of its own, and one that quotes nothing stay what they are.
        for (words in listOf(withQuotes(all.take(1), ""), "> so\nyes", "Why?", ">", "")) assertNull(words, quotesOf(words))
    }

    /** What a person has to say to a quote stands under that one, before the next. */
    @Test fun aRemarkGoesUnderItsQuote() {
        val all = listOf(quote("Claude Code", "One line of it.").put("remark", "Not this one. "), quote("src/a.rs:12", "let a = 1;", "rust"))
        assertEquals("> **Claude Code**\n>\n> One line of it.\n\nNot this one.\n\n> **src/a.rs:12**\n> ```rust\n> let a = 1;\n> ```\n\nWhy?", withQuotes(all, "Why?"))
        // Alone with its remark it is a message that quotes.
        assertEquals("Not this one.", quotesOf(withQuotes(all.take(1), ""))!!.own)
    }

    @Test fun aQuoteLeadsToItsLinesOrToTheLastThatHasItsWords() {
        fun of(from: String, text: String, code: String? = null) = SaidQuote(from, text, code)
        assertEquals(listOf("src/render.rs" to 12, "notes.md" to 7), listOf(of("src/render.rs:12-30", "a", "rust"), of("notes.md:7", "a", "")).map(::whereWritten))
        for (none in listOf(of("Terminal 3", "a", ""), of("src/a.rs:4", "a", "diff"), of("orbit.example:80", "a"))) assertNull(none.from, whereWritten(none))
        val items = items("""{"id":"a","kind":"text","text":"The **parser** skips\na `tab` here.\n\n- And a space"}""", """{"id":"b","kind":"text","text":"Something else"}""",
            """{"id":"c","kind":"thought","text":"The parser skips a tab here."}""")
        fun found(text: String) = whereSaid(of("Claude Code", text), items)?.id
        assertEquals(listOf("a", null, null), listOf(found("The parser skips a tab here.\nAnd a space"), found("Nothing of it"), found("a")))
    }

    /** Each part of a step that can be copied has its name, and what is not there has none. */
    @Test fun aStepSaysWhatOfItCanBeCopied() {
        fun of(rest: String) = items("""{"id":"s","kind":"step","state":"done",$rest}""").single().copies.map { it.second }
        assertEquals(listOf("make test", "ok\n2 passed", "$ make test\nok\n2 passed"), of(""""verb":"run","what":"make test","out":"ok\n2 passed\n""""))
        assertEquals(listOf("make test"), of(""""verb":"run","what":"make test""""))
        assertEquals(listOf("--- a\n+++ b", "src/a.rs"), of(""""verb":"edit","what":"src/a.rs","diff":"--- a\n+++ b""""))
        assertEquals(listOf("src/a.rs"), of(""""verb":"read","what":"src/a.rs","out":"let a = 1;""""))
    }

    @Test fun aTasksMessageIsKnownByItsTask() {
        fun of(rest: String) = items("""{"id":"u","kind":"user","text":"Run them.","state":"sent"$rest}""").single().scheduled
        assertEquals("t1" to "Nightly tests", of(""","task":{"id":"t1","name":"Nightly tests"}"""))
        assertNull(of(""))
    }

    @Test fun aLongPlanFoldsAndAShortOneDoesNot() {
        assertEquals(listOf(false, true, true), listOf("a\n".repeat(19), "a\n".repeat(20), "a".repeat(901)).map(::longPlan))
    }

    @Test fun aReplyQuotesTheFirstFourLines() {
        assertEquals("a\nb\nc\nd\n…", replyTo("a\n\nb\nc\n\nd\ne"))
        assertEquals("a\nb", replyTo("a\n\nb\n"))
    }

    @Test fun whatWasSaidHasTheTimeThatItsTurnTells() {
        fun item(id: String, kind: String, rest: String = "") = """{"id":"$id","kind":"$kind","text":"$id"$rest}"""
        val began = 1_798_369_500_000
        val items = items(item("u1", "user"), item("t1", "turn", ""","began":$began,"ms":72000,"end":"done""""), item("m", "user", ""","turn":"t1""""), item("x1", "text", ""","turn":"t1""""),
            item("u2", "user"), item("u3", "user"), item("t2", "turn", ""","began":$began"""), item("x2", "text", ""","turn":"t2""""), item("u4", "user"))
        assertEquals(listOf(began, null, null, began + 72_000, began, began, null, null, null), items.map { saidAt(items, it) })
    }

    private fun items(vararg items: String): List<ChatItem> {
        val line = ChatLine(1, "test", "Ada")
        var receive: (ByteArray) -> Unit = {}
        line.connect { _, got, _ ->
            receive = got
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }
        }
        receive((JSONObject().put("n", 1).put("set", JSONArray(items.mapIndexed { at, item -> JSONObject(item).put("at", at) })).toString() + "\n").toByteArray())
        return line.items.toList()
    }

    @Test fun aMomentIsSaidAsShortAsItCanBe() {
        // 27 December 2026, 11:05 in Greenwich.
        val now = 1_798_369_500_000
        fun said(hours: Int, locale: String = "en", yesterday: String = "Yesterday %1\$s") =
            momentSaid(now - hours * 3_600_000L, now, TimeZone.getTimeZone("Europe/Istanbul"), Locale.forLanguageTag(locale), yesterday)
        assertEquals(listOf("14:05", "00:05", "Yesterday 23:05", "25 Dec 14:05", "22 Nov 2025"), listOf(said(0), said(14), said(15), said(48), said(24 * 400)))
        assertEquals(listOf("Dün 23:05", "25 Ara 14:05", "22 Kas 2025"), listOf(15, 48, 24 * 400).map { said(it, "tr", "Dün %1\$s") })
    }

    @Test fun aFenceNamesItsFile() {
        for ((info, name) in listOf("rust" to "", "rust:src/a.rs" to "src/a.rs", "src/a.rs" to "src/a.rs", "a.rs" to "a.rs", "rust title=\"src/a b.rs\"" to "src/a b.rs", "sh filename=run.sh x" to "run.sh",
            "ts {1,3}" to "", "c++" to "", "text:12" to "", "js notitle=a.js" to "", "" to "")) assertEquals(info, name, ChatMarkdown.named(info))
        fun read(fence: String) = (ChatMarkdown.read("```$fence\nx\n```").single() as MdBlock.Code).kind
        assertEquals(listOf("rust", "rs", "rs", "toml", ""), listOf("rust title=\"a.txt\"", "rust:src/a.rs", "src/a.rs", "Cargo.toml", "").map { read(it) })
    }

    /** The words of code by their tone: W a word of the language, T a name, C a comment, S a string, N a number. */
    private fun tones(kind: String, code: String) = ProjectSyntax.tokens("x.$kind", code).joinToString(" ") { it.tone.name.take(1) + ":" + code.substring(it.start, it.end).replace("\n", "↵") }

    @Test fun theCommonestLanguagesHaveTheirTones() {
        assertEquals("W:fn T:'a T:'a S:'x' S:'\\'' N:0xff N:1.5 C:// c", tones("rs", "fn cut<'a>(s: &'a str) { 'x' '\\'' 0xff 1.5 } // c"))
        assertEquals("W:val T:Text N:13 S:\"\"\"a↵b\"\"\"", tones("kt", "val a = Text(13.sp) + \"\"\"a\nb\"\"\""))
        assertEquals("W:const S:`a↵\${b}` C:/* c */", tones("ts", "const a = `a\n\${b}` /* c */"))
        assertEquals("W:def S:\"\"\"d↵\"\"\" W:return W:None C:# c", tones("py", "def a():\n  \"\"\"d\n\"\"\"\n  return None # c"))
        assertEquals("W:#include N:12", tones("c", "#include <a.h>\nint a = 12;"))
        assertEquals("W:if S:\"\$a\" W:then W:echo S:'b' W:fi", tones("sh", "if [ \"\$a\" ]; then echo 'b'; fi"))
        assertEquals("T:\"a\" S:\"b\" T:\"c\" W:true N:2", tones("json", "{\"a\": \"b\", \"c\": [true, 2]}"))
        assertEquals("T:on W:true T:run-as S:\"x\" C:# c", tones("yaml", "on: true\nrun-as: \"x\" and for All # c"))
        assertEquals("W:SELECT W:from W:where N:1 S:'x' C:-- c", tones("sql", "SELECT a from Panes where 1 'x' -- c"))
        assertEquals("C:<!-- c --> W:a T:href S:\"x\" W:a W:br", tones("html", "<!-- c --><a href=\"x\">if 1 < 2</a><br/>"))
        assertEquals("N:10px S:\"//b\" C:/* c */", tones("css", "a { top: 10px; b: url(\"//b\") } /* c */"))
        for (kind in listOf("rs", "html", "sql", "yaml", "ts")) assertEquals("$kind, cut off anywhere", Unit, listOf("'", "\"\"\"", "<a b='", "<!--", "/*", "`", "'\\", "<").forEach { tones(kind, it) })
    }

    /** What is marked of code with tabs is seen with spaces and copied as it was written. */
    @Test fun tabsAreCopiedAsTabs() {
        val code = "a\n\tb\n\t\tc"
        assertEquals("a\n    b\n        c", tabbed(code))
        val piece = ChatPiece(listOf(0), tabbed(code), tabs = code)
        assertEquals(listOf(code, "\tb", "b\n\t\tc", "c"), listOf(0 to 99, 2 to 7, 6 to 99, 16 to 17).map { (from, to) -> piece.part(from, to) })
    }

    @Test fun aTableIsCopiedAsTheWindowCopiesIt() {
        val table = ChatMarkdown.read("| Pane | State | n |\n|:--|:-:|--:|\n| a, b | `x \\| y` | \"4\" |\n| c | | |").single() as MdBlock.Table
        val copies = TableCopies(table)
        assertEquals("| Pane | State | n |\n| :--- | :---: | ---: |\n| a, b | x \\| y | \"4\" |\n| c |  |  |\n", copies.markdown)
        assertEquals("Pane,State,n\r\n\"a, b\",x | y,\"\"\"4\"\"\"\r\nc,,\r\n", copies.csv)
        assertEquals("Pane\tState\tn\na, b\tx | y\t\"4\"\nc\t\t\n", copies.tabs)
    }
}
