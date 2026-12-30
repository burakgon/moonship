package com.bgnresearch.moonship

import com.bgnresearch.moonship.ChatRan.Line
import com.bgnresearch.moonship.ChatRan.Sign
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.Printed
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What ran in a turn, as its computer tells it (`ran`): the words of the button under the answer and the rows of What Ran in both languages, where they stand in the
 * conversation, and what a press on them opens. */
class ChatRanTest {
    private lateinit var tell: (ByteArray) -> Unit

    private fun line(): ChatLine {
        val line = ChatLine(1, "test", "Ada")
        line.connect { _, receive, _ ->
            object : ChatPipe {
                override fun write(bytes: ByteArray) = true
                override fun close() = Unit
            }.also { tell = receive }
        }
        tell("""{"hello":1,"version":"0.39.0","chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}""".plus("\n").toByteArray())
        return line
    }

    private fun items(vararg set: String): List<ChatItem> = line().also { tell("""{"n":1,"set":[${set.joinToString(",")}],"state":{"phase":"quiet"}}${"\n"}""".toByteArray()) }.items

    /** What a turn tells, by the members of its `ran`; [more] is of the turn itself. */
    private fun turn(members: String?, more: String = "") =
        """{"id":"t","kind":"turn","at":1,"began":0,"ms":72000,"end":"done"${if (members == null) "" else ""","ran":{$members}"""}$more}"""

    private fun ran(members: String?, turkish: Boolean = false, more: String = ""): ChatRan? = items(turn(members, more)).single().let {
        if (turkish) ChatRan.of(it, NewTabTest.turkish, TURKISH) else ChatRan.of(it, NewTabTest.english, Locale.ENGLISH)
    }

    // The button

    private class Said(val members: String, val sign: Sign, val english: String, val turkish: String, val short: Pair<String, String> = english to turkish, val alone: Boolean = false)

    /** Every row of the table. What is wrong with it, or not known, has a line of its own. */
    private val table = listOf(
        Said(""""line":"failed","about":"tests","n":1,"of":43""", Sign.Failed, "1 of 43 tests failed", "43 testten 1’i başarısız", alone = true),
        Said(""""line":"failed","about":"tests"""", Sign.Failed, "Tests failed", "Testler başarısız", alone = true),
        Said(""""line":"failed","about":"build"""", Sign.Failed, "Build failed", "Derleme başarısız", alone = true),
        Said(""""line":"failed","about":"types"""", Sign.Failed, "Type check failed", "Tip denetimi başarısız", alone = true),
        Said(""""line":"failed","about":"lint"""", Sign.Failed, "Lint failed", "Lint başarısız", alone = true),
        Said(""""line":"failed","about":"format"""", Sign.Failed, "Format check failed", "Biçim denetimi başarısız", alone = true),
        Said(""""line":"stale","was":"failed","about":"tests"""", Sign.Before, "Tests failed before the last change", "Testler son değişiklikten önce başarısızdı", alone = true),
        Said(""""line":"stale","was":"failed","about":"build"""", Sign.Before, "Build failed before the last change", "Derleme son değişiklikten önce başarısızdı", alone = true),
        Said(""""line":"stale","was":"failed","about":"types"""", Sign.Before, "Type check failed before the last change", "Tip denetimi son değişiklikten önce başarısızdı", alone = true),
        Said(""""line":"stale","was":"failed","about":"lint"""", Sign.Before, "Lint failed before the last change", "Lint son değişiklikten önce başarısızdı", alone = true),
        Said(""""line":"stale","was":"failed","about":"format"""", Sign.Before, "Format check failed before the last change", "Biçim denetimi son değişiklikten önce başarısızdı", alone = true),
        Said(""""line":"running","about":"tests"""", Sign.Running, "Tests still running", "Testler sürüyor", "Tests running" to "Testler sürüyor"),
        Said(""""line":"stale","was":"passed","about":"tests"""", Sign.Before, "Tests passed before the last change", "Testler son değişiklikten önce geçti", alone = true),
        Said(""""line":"stale","was":"passed","about":"build"""", Sign.Before, "Build passed before the last change", "Derleme son değişiklikten önce geçti", alone = true),
        Said(""""line":"stale","was":"passed","about":"checks"""", Sign.Before, "Checks passed before the last change", "Denetimler son değişiklikten önce geçti", alone = true),
        Said(""""line":"then","about":"tests","then":"cargo fmt"""", Sign.Before, "Tests passed, then cargo fmt ran", "Testler geçti, sonra cargo fmt çalıştı", alone = true),
        Said(""""line":"then","about":"checks","then":"git restore"""", Sign.Before, "Checks passed, then git restore ran", "Denetimler geçti, sonra git restore çalıştı", alone = true),
        Said(""""line":"none","about":"tests"""", Sign.Before, "0 tests ran", "0 test çalıştı", "0 tests" to "0 test"),
        Said(""""line":"unfinished","about":"tests"""", Sign.Unfinished, "Tests did not finish", "Testler bitmedi", alone = true),
        Said(""""line":"unknown","about":"tests"""", Sign.Unknown, "Tests ran, result not known", "Testler çalıştı, sonuç bilinmiyor", alone = true),
        Said(""""line":"passed","about":"tests","n":42""", Sign.Passed, "42 tests passed", "42 test geçti", "42 tests" to "42 test"),
        Said(""""line":"passed","about":"tests","n":2418""", Sign.Passed, "2,418 tests passed", "2.418 test geçti", "2,418 tests" to "2.418 test"),
        Said(""""line":"passed","about":"tests","n":1""", Sign.Passed, "1 test passed", "1 test geçti", "1 test" to "1 test"),
        Said(""""line":"passed","about":"tests"""", Sign.Passed, "Tests passed", "Testler geçti", "Tests" to "Testler"),
        Said(""""line":"untested"""", Sign.Unfinished, "No tests ran", "Test çalışmadı", "No tests" to "Test yok"),
        Said(""""line":"passed","about":"build"""", Sign.Passed, "Build passed", "Derleme geçti", "Build" to "Derleme"),
        Said(""""line":"passed","about":"types"""", Sign.Passed, "Type check passed", "Tip denetimi geçti", "Types" to "Tipler"),
        Said(""""line":"passed","about":"lint"""", Sign.Passed, "Lint passed", "Lint geçti", "Lint" to "Lint"),
        Said(""""line":"passed","about":"format"""", Sign.Passed, "Format check passed", "Biçim denetimi geçti", "Format" to "Biçim"),
        Said(""""line":"passed","about":"checks"""", Sign.Passed, "Checks passed", "Denetimler geçti", "Checks" to "Denetimler"),
        Said(""""line":"commands","n":6""", Sign.Commands, "Ran 6 commands", "6 komut çalıştı", "6 commands" to "6 komut"),
        Said(""""line":"commands","n":1""", Sign.Commands, "Ran 1 command", "1 komut çalıştı", "1 command" to "1 komut"),
        Said(""""line":"pictures","pictures":3""", Sign.Pictures, "3 pictures", "3 resim"),
        Said(""""line":"pictures","pictures":1""", Sign.Pictures, "1 picture", "1 resim"),
        Said(""""line":"pictures","clips":[{"step":"s","path":"/w/a.mp4"}]""", Sign.Pictures, "1 recording", "1 kayıt"),
        Said(""""line":"pictures","clips":[{"step":"s","path":"/w/a.mp4"},{"step":"s","path":"/w/b.mp4"}]""", Sign.Pictures, "2 recordings", "2 kayıt"),
        Said(""""line":"pictures","pictures":3,"clips":[{"step":"s","path":"/w/a.mp4"}]""", Sign.Pictures, "3 pictures, 1 recording", "3 resim, 1 kayıt", "3 pictures" to "3 resim"),
        Said(""""line":"answers","allowed":2""", Sign.Allowed, "2 allowed", "2 izin"),
        Said(""""line":"answers","refused":1""", Sign.Allowed, "1 not allowed", "1 ret"),
        Said(""""line":"answers","allowed":2,"refused":1""", Sign.Allowed, "2 allowed, 1 not", "2 izin, 1 ret"),
    )

    @Test fun theButtonSaysEachWayATurnCanComeOut() {
        for (row in table) {
            assertEquals(row.members, Line(row.sign, row.english, row.short.first, row.alone), ran(row.members)?.line)
            assertEquals(row.members, Line(row.sign, row.turkish, row.short.second, row.alone), ran(row.members, turkish = true)?.line)
        }
    }

    /** Of a newer computer this app may hear a word it does not know. It says less then: never that something passed. */
    @Test fun aWordThatIsNotKnownIsNeverSaidAsOneThatIs() {
        for (members in listOf(
            """"line":"sorted","about":"tests","n":42""", """"line":"passed","about":"proofs","n":42""", """"line":"passed"""", """"line":"failed","about":"proofs"""",
            """"line":"stale","about":"tests"""", """"line":"stale","was":"skipped","about":"tests"""", """"line":"stale","was":"passed"""", """"line":"then","about":"tests"""",
            """"line":"then","then":"cargo fmt"""", """"line":"running"""", """"line":"unfinished"""", """"line":"unknown"""", """"line":"commands"""", """"line":"commands","n":-1""",
            """"line":"pictures"""", """"line":"answers"""",
        )) {
            assertEquals(members, Line(Sign.Commands, "What Ran"), ran(members)?.line)
            assertEquals(members, Line(Sign.Commands, "Neler Çalıştı"), ran(members, turkish = true)?.line)
        }
        // How a run ended: the same.
        for (members in listOf(""""how":"sorted","passed":42,"ms":9000""", """"passed":42""", """"how":7""")) {
            val told = run(members)
            assertEquals(members, Sign.Unknown to "result not known", told.sign to told.ended)
        }
    }

    /** An older computer, an older turn, or one with nothing to tell. */
    @Test fun aTurnThatTellsNothingSaysNothing() {
        for (members in listOf(null, "", """"line":""""", """"runs":[{"step":"s","kind":"tests","what":"x","how":"passed"}]""")) assertNull(members, ran(members))
        assertNull(items("""{"id":"t","kind":"turn","at":1,"end":"done","ran":null}""").single().let { ChatRan.of(it, NewTabTest.english, Locale.ENGLISH) })
        // The access of a turn is there from its beginning, and says nothing of what ran.
        assertNull(ran(null, more = ""","access":"full""""))
    }

    /** It may come some time after the turn ended, again as what went on in the background ends, and not any more: the last one told counts. */
    @Test fun whatIsToldAgainTakesThePlaceOfWhatWasTold() {
        val line = line()
        fun told(members: String?): String? {
            tell("""{"n":1,"set":[${turn(members)}]}${"\n"}""".toByteArray())
            return ChatRan.of(line.items.single(), NewTabTest.english, Locale.ENGLISH)?.line?.words
        }
        assertEquals(listOf(null, "Tests still running", "42 tests passed", "Tests failed", null),
            listOf(null, """"line":"running","about":"tests"""", """"line":"passed","about":"tests","n":42""", """"line":"failed","about":"tests"""", null).map(::told))
    }

    // A run

    private fun run(members: String, turkish: Boolean = false): ChatRan.Run =
        ran(""""line":"passed","about":"tests","runs":[{"step":"s","kind":"tests","what":"make check",$members}]""", turkish)!!.runs.single()

    /** [words], whose last ones are a time: that stands on one line. */
    private fun timed(words: String) =
        if (" · " in words) words.substringBeforeLast(" · ") + " · " + words.substringAfterLast(" · ").replace(' ', '\u00A0') else words

    @Test fun aRunSaysHowItEndedAndForHowLongItRan() {
        class Row(val members: String, val sign: Sign, val english: String, val turkish: String)
        for (row in listOf(
            Row(""""how":"passed","passed":42""", Sign.Passed, "42 passed", "42 geçti"),
            Row(""""how":"passed","passed":42,"skipped":3""", Sign.Passed, "42 passed, 3 skipped", "42 geçti, 3 atlandı"),
            Row(""""how":"passed","passed":42,"skipped":0""", Sign.Passed, "42 passed", "42 geçti"),
            Row(""""how":"passed","passed":12418""", Sign.Passed, "12,418 passed", "12.418 geçti"),
            Row(""""how":"passed","exit":0""", Sign.Passed, "passed", "geçti"),
            Row(""""how":"passed","passed":42,"stale":true""", Sign.Before, "42 passed", "42 geçti"),
            Row(""""how":"passed","then":"cargo fmt"""", Sign.Before, "passed", "geçti"),
            Row(""""how":"failed","failed":1,"passed":41,"exit":101""", Sign.Failed, "1 failed, 41 passed", "1 başarısız, 41 geçti"),
            Row(""""how":"failed","failed":1""", Sign.Failed, "1 failed", "1 başarısız"),
            Row(""""how":"failed","failed":0,"exit":101""", Sign.Failed, "exit 101", "çıkış 101"),
            Row(""""how":"failed","exit":3221225477""", Sign.Failed, "exit 3221225477", "çıkış 3221225477"),
            Row(""""how":"failed","exit":-1""", Sign.Failed, "exit -1", "çıkış -1"),
            Row(""""how":"failed"""", Sign.Failed, "failed", "başarısız"),
            Row(""""how":"failed","failed":2,"stale":true""", Sign.Before, "2 failed", "2 başarısız"),
            Row(""""how":"none"""", Sign.Before, "0 tests ran", "0 test çalıştı"),
            Row(""""how":"running"""", Sign.Running, "running", "sürüyor"),
            Row(""""how":"unfinished"""", Sign.Unfinished, "did not finish", "bitmedi"),
            Row(""""how":"refused"""", Sign.Unfinished, "not allowed", "izin verilmedi"),
            Row(""""how":"unknown"""", Sign.Unknown, "result not known", "sonuç bilinmiyor"),
            // How long, from a second on, and only of one that came to its end.
            Row(""""how":"passed","passed":96,"ms":8200""", Sign.Passed, "96 passed · 8 s", "96 geçti · 8 sn"),
            Row(""""how":"passed","ms":72000""", Sign.Passed, "passed · 1 m 12 s", "geçti · 1 dk 12 sn"),
            Row(""""how":"passed","ms":120000""", Sign.Passed, "passed · 2 m", "geçti · 2 dk"),
            Row(""""how":"passed","ms":7500000""", Sign.Passed, "passed · 2 h 5 m", "geçti · 2 sa 5 dk"),
            Row(""""how":"failed","exit":2,"ms":3000""", Sign.Failed, "exit 2 · 3 s", "çıkış 2 · 3 sn"),
            Row(""""how":"none","ms":1000""", Sign.Before, "0 tests ran · 1 s", "0 test çalıştı · 1 sn"),
            Row(""""how":"passed","passed":96,"ms":999""", Sign.Passed, "96 passed", "96 geçti"),
            Row(""""how":"unfinished","ms":90000""", Sign.Unfinished, "did not finish", "bitmedi"),
            Row(""""how":"unknown","ms":90000""", Sign.Unknown, "result not known", "sonuç bilinmiyor"),
            Row(""""how":"refused","ms":90000""", Sign.Unfinished, "not allowed", "izin verilmedi"),
        )) {
            assertEquals(row.members, row.sign to timed(row.english), run(row.members).let { it.sign to it.ended })
            assertEquals(row.members, row.sign to timed(row.turkish), run(row.members, turkish = true).let { it.sign to it.ended })
        }
    }

    /** One that goes on is told for how long it has by its computer's clock, from a beginning that can be. */
    @Test fun aRunThatGoesOnSaysForHowLongItHas() {
        val members = """"line":"running","about":"tests","runs":[{"step":"s","kind":"tests","what":"make check","how":"running","began":1797000000000}]"""
        for ((turkish, words) in listOf(false to listOf("running", "running · 48 s", "running · 3 m 4 s"), true to listOf("sürüyor", "sürüyor · 48 sn", "sürüyor · 3 dk 4 sn"))) {
            val told = ran(members, turkish)!!.runs.single()
            val say = if (turkish) NewTabTest.turkish else NewTabTest.english
            assertEquals(words.map(::timed), listOf(0, 48_000, 184_000).map { told.ended(1_797_000_000_000 + it, say) })
            // A clock that is behind that, or a beginning of another day.
            assertEquals(words[0], told.ended(1_796_999_990_000, say))
            assertEquals(words[0], told.ended(1_797_000_000_000 + 24 * 3_600_000L, say))
        }
        // One that ended says how, however late it is.
        val ended = ran(""""line":"passed","about":"tests","runs":[{"step":"s","kind":"tests","what":"make check","how":"passed","began":1797000000000}]""")!!
        assertEquals("passed", ended.runs.single().ended(1_797_000_048_000, NewTabTest.english))
    }

    @Test fun aRunSaysWhatMoreThereIsToKnowOfIt() {
        for ((members, english, turkish) in listOf(
            Triple(""""how":"passed"""", "", ""),
            Triple(""""how":"unknown","why":"piped","hid":"tail"""", "Its output went through tail, which hides how it ended.", "Çıktısı tail’den geçti, nasıl bittiği görünmüyor."),
            Triple(""""how":"unknown","why":"piped"""", "Its output went through another command, which hides how it ended.", "Çıktısı başka bir komuttan geçti, nasıl bittiği görünmüyor."),
            Triple(""""how":"unknown","why":"joined"""", "It ran in one line with other commands, which hides how it ended.", "Başka komutlarla tek satırda çalıştı, nasıl bittiği görünmüyor."),
            Triple(""""how":"unknown","why":"untold"""", "The agent tells no exit status.", "Ajan çıkış kodunu söylemiyor."),
            Triple(""""how":"unknown","why":"sorted"""", "", ""),
            Triple(""""how":"unknown"""", "", ""),
            Triple(""""how":"passed","stale":true""", "Files changed after this.", "Bundan sonra dosyalar değişti."),
            Triple(""""how":"passed","then":"cargo fmt"""", "cargo fmt ran after this. Whether it changed files is not known here.",
                "Bundan sonra cargo fmt çalıştı. Dosya değiştirip değiştirmediği burada bilinmiyor."),
            Triple(""""how":"passed","times":3""", "Passed on the 3rd run.", "3. çalıştırmada geçti."),
            Triple(""""how":"passed","times":1""", "", ""),
            Triple(""""how":"failed","times":3""", "", ""),
            Triple(""""how":"passed","in":"a1"""", "By a sub-agent.", "Bir alt ajan çalıştırdı."),
            // In this order, one after the other.
            Triple(""""how":"passed","why":"untold","stale":true,"then":"make gen","times":2,"in":"a1"""",
                "The agent tells no exit status. Files changed after this. make gen ran after this. Whether it changed files is not known here. Passed on the 2nd run. By a sub-agent.",
                "Ajan çıkış kodunu söylemiyor. Bundan sonra dosyalar değişti. Bundan sonra make gen çalıştı. Dosya değiştirip değiştirmediği burada bilinmiyor. 2. çalıştırmada geçti. " +
                    "Bir alt ajan çalıştırdı."),
        )) {
            assertEquals(members, english, run(members).more)
            assertEquals(members, turkish, run(members, turkish = true).more)
        }
    }

    /** Where the work has several repositories each run says which it was in, and its command goes without the way there. */
    @Test fun aRunInOneOfSeveralRepositoriesSaysWhich() {
        val members = """"line":"passed","about":"tests","n":59,"runs":[
            {"step":"s1","kind":"tests","what":"cargo test","at":{"id":"01","name":"web","what":"cargo test"},"how":"passed","passed":42},
            {"step":"s2","kind":"tests","what":"cd \"/home/dev/Acme Work/server\" && cargo test","at":{"id":"02","name":"server","what":"cargo test"},"how":"passed","passed":17,"ms":8200},
            {"step":"s3","kind":"build","what":"cd /home/dev && npm run build","how":"passed"},
            {"step":"s4","kind":"lint","what":"cd ../docs && make lint","at":{"id":"03","name":"documentation-and-handbook","what":"make lint"},"how":"passed"}]""".lines().joinToString("") { it.trim() }
        for ((turkish, words) in listOf(
            false to listOf("cargo test in web | 42 passed", "cargo test in server | 17 passed · 8 s", "cd /home/dev && npm run build | passed", "make lint in documenta…handbook | passed"),
            true to listOf("cargo test · web | 42 geçti", "cargo test · server | 17 geçti · 8 sn", "cd /home/dev && npm run build | geçti", "make lint · documenta…handbook | geçti"),
        )) {
            val ran = ran(members, turkish)!!
            assertEquals(words, ran.runs.map { told(ChatRan.Row.Ran(it)) })
            assertEquals("the button says what it did", if (turkish) "59 test geçti" else "59 tests passed", ran.line.words)
            assertEquals(if (turkish) listOf("web", "server", null, "documenta…handbook") else listOf("in web", "in server", null, "in documenta…handbook"), ran.runs.map { it.place?.words })
            // To copy one it is there as it was typed.
            assertEquals("cd \"/home/dev/Acme Work/server\" && cargo test", ran.runs[1].typed)
            assertEquals("two of the same command are two", 4, ran.runs.map { it.id }.distinct().size)
        }
        // One that is not told whole, and one of a project with one repository: as it was typed.
        for (at in listOf("", ""","at":{"id":"3"}""", ""","at":{"id":"3","name":"","what":"make lint"}""", ""","at":{"id":"3","name":"docs"}""", ""","at":"docs"""")) {
            val told = ran(""""line":"passed","about":"lint","runs":[{"step":"s","kind":"lint","what":"cd ../docs && make lint","how":"passed"$at}]""")!!.runs.single()
            assertEquals(at, listOf("cd ../docs && make lint", null), listOf(told.what, told.place))
        }
    }

    /** The endings are those the number or the name is read with. */
    @Test fun turkishEndsANumberAndANameAsTheyAreRead() {
        val english = ran(""""line":"untested"""")!!
        val turkish = ran(""""line":"untested"""", turkish = true)!!
        for ((number, words) in mapOf(0 to "0’ı", 1 to "1’i", 2 to "2’si", 3 to "3’ü", 4 to "4’ü", 5 to "5’i", 6 to "6’sı", 7 to "7’si", 8 to "8’i", 9 to "9’u", 10 to "10’u", 20 to "20’si",
            30 to "30’u", 40 to "40’ı", 50 to "50’si", 60 to "60’ı", 70 to "70’i", 80 to "80’i", 90 to "90’ı", 100 to "100’ü", 112 to "112’si", 340 to "340’ı", 1_000 to "1.000’i",
            12_000 to "12.000’i", 3_000_000 to "3.000.000’u")) {
            assertEquals(words, turkish.outOf(number))
            assertEquals(String.format(Locale.ENGLISH, "%,d", number), english.outOf(number))
        }
        for ((name, words) in mapOf("tail" to "tail’den", "head" to "head’den", "grep" to "grep’ten", "tee" to "tee’den", "awk" to "awk’tan", "less" to "less’ten", "cat" to "cat’ten",
            "sort" to "sort’tan", "jq" to "jq’den")) {
            assertEquals(words, turkish.through(name))
            assertEquals(name, english.through(name))
        }
        for ((number, words) in mapOf(1 to "1st", 2 to "2nd", 3 to "3rd", 4 to "4th", 10 to "10th", 11 to "11th", 12 to "12th", 13 to "13th", 21 to "21st", 22 to "22nd", 101 to "101st",
            111 to "111th")) {
            assertEquals(words, english.nth(number))
            assertEquals("$number.", turkish.nth(number))
        }
    }

    // The rows

    /** A row in words: its sign where it is not the run's own, then all it says. */
    private fun told(row: ChatRan.Row): String = when (row) {
        is ChatRan.Row.Untested -> "untested | ${row.words}"
        is ChatRan.Row.Ran -> listOf(listOfNotNull(row.run.what, row.run.place?.after).joinToString(" "), row.run.ended.replace('\u00A0', ' '), row.run.more).filter { it.isNotEmpty() }.joinToString(" | ")
        is ChatRan.Row.Rest -> listOfNotNull(row.words, row.failed).joinToString(" | ")
        is ChatRan.Row.Pictures -> "pictures " + row.all.joinToString { it.id }
        is ChatRan.Row.Clip -> "${row.words} | ${row.path}"
        is ChatRan.Row.Answer -> listOfNotNull("${row.sign}", row.words, row.why, row.who).joinToString(" | ")
        is ChatRan.Row.Note -> row.words
    }

    private fun rows(turkish: Boolean, vararg set: String): List<ChatRan.Row> {
        val all = items(*set)
        val ran = ChatRan.of(all.first { it.id == "t" }, if (turkish) NewTabTest.turkish else NewTabTest.english, if (turkish) TURKISH else Locale.ENGLISH)!!
        // The engine's words are said by the table of the phone's language; the sizes by Android.
        return ran.rows(all, "Ada’s phone", if (turkish) "telefonda" else "on the phone", { if (turkish) "<$it>" else it }, { "${it / 100_000 / 10.0} MB" })
    }

    private val all = turn(""""line":"stale","was":"passed","about":"tests",
        "runs":[{"step":"s1","kind":"tests","what":"npm test","how":"passed","passed":96,"ms":8200,"stale":true},
                {"step":"s2","kind":"lint","what":"cargo clippy --all-targets","how":"passed","ms":31000},
                {"step":"s2","kind":"build","what":"cargo build","how":"failed","exit":101},
                {"step":"s2","kind":"build","what":"cargo build","how":"passed"}],
        "more":2,"others":4,"othersFailed":1,"pictures":2,
        "clips":[{"step":"s5","path":"/w/shop/retry.mp4","bytes":4200000},{"step":"s5","path":"/w/shop/wait.mp4"},{"step":"s5"}],
        "answers":[{"ask":"a1","said":"yes","what":"git push","by":"Ada’s phone"},{"ask":"a2","said":"no","what":"rm -rf build","by":"MacBook"},
                   {"ask":"a3","said":"always","what":"Always Allow npm test in This Chat"},{"ask":"a4","said":"later","what":"make","by":""}],
        "allowed":2,"refused":1,"unseen":true""".lines().joinToString(" ") { it.trim() }, ""","access":"auto"""")

    private val shown = """{"type":"image/png","bytes":1000,"w":1280,"h":800}"""
    private val pictures = arrayOf(
        """{"id":"s4","kind":"step","at":2,"turn":"t","verb":"run","pictures":[$shown,$shown],"state":"done"}""",
        """{"id":"s0","kind":"step","at":3,"turn":"before","verb":"run","pictures":[$shown],"state":"done"}""",
        """{"id":"u0","kind":"user","at":4,"turn":"t","text":"See","files":[$shown]}""",
    )

    @Test fun whatRanHasItsRowsInTheirOrder() {
        assertEquals(listOf(
            "npm test | 96 passed · 8 s | Files changed after this.", "cargo clippy --all-targets | passed · 31 s", "cargo build | exit 101", "cargo build | passed",
            "2 more", "4 other commands | 1 failed", "pictures 0 s4, 1 s4", "retry.mp4 · 4.2 MB | /w/shop/retry.mp4", "wait.mp4 | /w/shop/wait.mp4",
            "Allowed | Allowed git push | you, on the phone", "Refused | Not allowed: rm -rf build | MacBook", "Allowed | Always Allow npm test in This Chat", "Unknown | Answered make",
            "Ran with Auto.", "What its sub-agents ran is not told here.",
        ), rows(false, all, *pictures).map(::told))
        assertEquals(listOf(
            "npm test | 96 geçti · 8 sn | Bundan sonra dosyalar değişti.", "cargo clippy --all-targets | geçti · 31 sn", "cargo build | çıkış 101", "cargo build | geçti",
            "2 tane daha", "4 komut daha | 1’i başarısız", "pictures 0 s4, 1 s4", "retry.mp4 · 4.2 MB | /w/shop/retry.mp4", "wait.mp4 | /w/shop/wait.mp4",
            "Allowed | git push için izin verildi | siz, telefonda", "Refused | İzin verilmedi: rm -rf build | MacBook", "Allowed | <Always Allow npm test in This Chat>",
            "Unknown | Yanıtlandı make", "Otomatik ile çalıştı.", "Alt ajanlarının ne çalıştırdığı burada söylenmiyor.",
        ), rows(true, all, *pictures).map(::told))
        // Several runs of one step are several rows.
        val keys = rows(false, all, *pictures).map { it.key }
        assertEquals(keys, keys.distinct())
    }

    @Test fun whatIsNotThereHasNoRow() {
        fun rows(members: String, more: String = "", turkish: Boolean = false) = rows(turkish, turn(members, more)).map(::told)
        assertEquals(listOf("untested | No tests ran.", "1 command"), rows(""""line":"untested","others":1"""))
        assertEquals(listOf("untested | Test çalışmadı.", "1 komut"), rows(""""line":"untested","others":1""", turkish = true))
        assertEquals(listOf("6 commands"), rows(""""line":"commands","n":6,"others":6,"othersFailed":0,"more":0"""))
        assertEquals(listOf("make lint | passed", "1 other command"),
            rows(""""line":"passed","about":"lint","runs":[{"step":"s","kind":"lint","what":"make lint","how":"passed"}],"others":1"""))
        assertEquals(listOf("make lint | passed"),
            rows(""""line":"passed","about":"lint","runs":[{"step":"s","kind":"lint","what":"make lint","how":"passed"}],"more":0,"others":0,"pictures":0,"clips":[],"answers":[]"""))
        // The steps hold no picture that can be shown.
        assertEquals(emptyList<String>(), rows(""""line":"pictures","pictures":1"""))
        // The access that asks is not told, nor one that is not known.
        for ((access, words) in mapOf("full" to listOf("1 command", "Ran with Full Access."), "ask" to listOf("1 command"), "edits" to listOf("1 command"), "own" to listOf("1 command")))
            assertEquals(access, words, rows(""""line":"commands","n":1,"others":1""", ""","access":"$access""""))
        assertEquals(listOf("1 komut", "Tam Erişim ile çalıştı."), rows(""""line":"commands","n":1,"others":1""", ""","access":"full"""", turkish = true))
    }

    /** A no is said as the card in the conversation says it: not in the button's words, which ask for it, but in those of its own it may have. */
    @Test fun aNoIsSaidAsInTheConversationAndOneOfItsOwnInItsWords() {
        fun said(choice: String?, turkish: Boolean = false): String {
            val card = """{"id":"a","kind":"ask","at":2,"of":"allow","turn":"t","state":"answered","code":"git push","choices":[{"id":"yes","name":"Allow"},
                {"id":"no","name":"Don’t Allow","no":true},{"id":"stop","name":"Don’t Allow and Stop","no":true},{"id":"never","name":"Never allow git push","no":true,"standing":true},
                {"id":"else","name":"Something else","no":true}],"answer":{"by":"MacBook"${choice?.let { ""","choice":"$it"""" }.orEmpty()}}}""".replace("\n", "")
            val told = turn(""""line":"answers","refused":1,"answers":[{"ask":"a","said":"no","what":"git push","by":"MacBook"}]""")
            return rows(turkish, told, card).map(::told).single()
        }
        for (choice in listOf("no", "stop", null, "gone")) assertEquals("Refused | Not allowed: git push | MacBook", said(choice))
        assertEquals("Refused | İzin verilmedi: git push | MacBook", said("no", turkish = true))
        assertEquals("Refused | Never allow git push | MacBook", said("never"))
        assertEquals("Refused | <Never allow git push> | MacBook", said("never", turkish = true))
        assertEquals("Refused | Something else: git push | MacBook", said("else"))
    }

    /** Under what was allowed stands why the agent had asked, where its card is here. */
    @Test fun anAnswerSaysWhyItWasAskedFor() {
        val card = """{"id":"a","kind":"ask","at":2,"of":"allow","turn":"t","state":"answered","code":"node","why":"For a sub-agent: Planner\nThe sandbox blocked it."}"""
        val told = turn(""""line":"answers","allowed":2,"answers":[{"ask":"a","said":"yes","what":"node","by":"MacBook"},{"ask":"b","said":"yes","what":"make"}]""")
        assertEquals(listOf("Allowed | Allowed node | The sandbox blocked it. | MacBook", "Allowed | Allowed make"), rows(false, told, card).map(::told))
        assertEquals("Allowed | node için izin verildi | <The sandbox blocked it.> | MacBook", rows(true, told, card).map(::told).first())
    }

    /** Nothing in a command, or in a name, can pass for something else. */
    @Test fun whatIsHiddenInACommandIsShown() {
        val told = turn(""""line":"then","about":"tests","then":"make\u202e fmt","runs":[{"step":"s","kind":"tests","what":"make\ntest \u202ekcehc","how":"passed","then":"make\u202e fmt"}],
            "clips":[{"step":"s","path":"/w/a\u202e4pm.sh"}]""".replace("\n", ""))
        assertEquals(listOf("make test ‹U+202E›kcehc | passed | make‹U+202E› fmt ran after this. Whether it changed files is not known here.", "a‹U+202E›4pm.sh | /w/a‹U+202E›4pm.sh"),
            rows(false, told).map(::told))
        assertEquals("Tests passed, then make‹U+202E› fmt ran", items(told).single().let { ChatRan.of(it, NewTabTest.english, Locale.ENGLISH) }?.line?.words)
    }

    // Where it stands

    private fun step(id: String, at: Int, rest: String = "") =
        """{"id":"$id","kind":"step","at":$at,"turn":"t"$rest${if ("\"verb\"" in rest) "" else ""","verb":"run""""},"title":"Ran","what":"make $id"${if ("\"state\"" in rest) "" else ""","state":"done""""}}"""
    private fun text(id: String, at: Int, words: String) = """{"id":"$id","kind":"text","at":$at,"turn":"t","text":"$words"}"""

    private fun shown(set: List<String>, opened: Set<String> = emptySet(), shows: Shows = Shows.EVERYTHING, working: Boolean = false): List<String> =
        chatRows(items(*set.toTypedArray()), opened.associateWith { true }, working, shows).map { it.key }

    @Test fun itStandsUnderItsTurnWithOrWithoutLastWords() {
        val told = turn(""""line":"commands","n":2,"others":2""")
        val words = text("w", 9, "Done.")
        val steps = listOf(step("a", 2), step("b", 3, ""","verb":"read""""), step("c", 4))
        assertEquals(listOf("ft", "tw", "ct"), shown(listOf(told) + steps + words))
        // A turn that changed no file and ended without a word has it, too, folded or open; one that tells nothing has no foot.
        assertEquals(listOf("ft", "ct"), shown(listOf(told) + steps))
        assertEquals(listOf("ft", "sa", "sb", "sc", "ct"), shown(listOf(told) + steps, setOf("t")))
        assertEquals(listOf("ft"), shown(listOf(turn(null)) + steps))
        assertEquals(listOf("ft", "sa", "sb", "sc"), shown(listOf(turn(null)) + steps, setOf("t")))
        assertEquals(listOf("ct"), shown(listOf(told) + steps, shows = Shows.MESSAGES))
        // Under what goes on in the background it is the turn's still.
        val goes = step("r", 10, ""","state":"doing"""")
        assertEquals(listOf("ft", "tw", "sr", "ct"), shown(listOf(turn(""""line":"running","about":"tests""""), words, goes)))
        assertEquals(listOf("ft", "tw", "sr"), shown(listOf(turn(null), words, goes)))
        // Not while the turn runs.
        assertEquals(listOf("tw"), shown(listOf("""{"id":"t","kind":"turn","at":1,"began":0,"ran":{"line":"untested"}}""", words), working = true))
    }

    /** The turn, with each folded line that holds a command and what one stands inside of; the rest stays as it was. */
    @Test fun thoseWithoutARowAreOpenedInTheTurn() {
        val read = ""","verb":"read""""
        val set = listOf("""{"id":"b0","kind":"turn","at":0,"end":"done","ms":9000}""", """{"id":"b1","kind":"step","at":0.5,"turn":"b0","verb":"run","title":"Ran","what":"ls","state":"done"}""",
            turn(""""line":"commands","n":3,"others":3"""), step("a", 2), step("b", 3, read), text("m", 4, "Now the rest"), step("c", 5, read), step("d", 6, read), text("n", 7, "And these"),
            step("h", 8, ""","verb":"agent""""), step("i", 8, read), step("e", 9, ""","in":"h""""), step("g", 9, ""","in":"h","verb":"read""""), text("w", 10, "Done."))
        fun opened(shows: Shows, before: Set<String> = emptySet()) = commandsOf("t", items(*set.toTypedArray()), before.associateWith { true }, shows)
        assertEquals(setOf("t", "h"), opened(Shows.EVERYTHING))
        assertEquals(setOf("t", "h", "runa", "runh"), opened(Shows.HIDE))
        assertEquals(setOf("t", "h", "strip:a", "strip:h"), opened(Shows.MESSAGES))
        fun shown(shows: Shows) = shown(set, opened(shows), shows).filter { it.startsWith("s") || it.startsWith("r") || it == "ft" }
        assertEquals(listOf("ft", "sa", "sb", "sc", "sd", "sh", "se", "sg", "si"), shown(Shows.EVERYTHING))
        // The run that holds none stays folded.
        assertEquals(listOf("ft", "ra", "sa", "sb", "rc", "rh", "sh", "se", "sg", "si"), shown(Shows.HIDE))
        assertEquals(listOf("ft", "sa", "sh", "se", "sg"), shown(Shows.MESSAGES))
        // One that is open already is not closed by it.
        assertEquals(setOf("t", "h", "runh"), opened(Shows.HIDE, setOf("runa")))
    }

    // The output

    private fun texts(out: String, missing: Long = 0, block: Int = 10) = inParts(out, missing, block).map { it.text }

    @Test fun anOutputIsCutIntoPartsWhereItsLinesBegin() {
        assertEquals(emptyList<String>(), texts(""))
        assertEquals(emptyList<String>(), texts("\n\r\n\n"))
        // Without the empty lines at its end; those within it stay.
        assertEquals(listOf("one"), texts("one\n\n"))
        assertEquals(listOf("a\n\n\nb"), texts("a\n\n\nb"))
        assertEquals(listOf("one\ntwo\nthree", "four\nfive", "six"), texts("one\ntwo\nthree\nfour\nfive\nsix"))
        // Lines of Windows are lines, too.
        assertEquals(listOf("one\r\ntwo", "three\r\nfour"), texts("one\r\ntwo\r\nthree\r\nfour\r\n"))
        // A line that runs over a part's end is whole, and one longer than several of them comes in pieces.
        assertEquals(listOf("one\n0123456789ab", "end"), texts("one\n0123456789ab\nend"))
        assertEquals(listOf("one\n012345", "6789012345", "67890123456789", "end"), texts("one\n012345678901234567890123456789\nend"))
        // A letter is never cut, however many bytes it has.
        assertEquals("😀".repeat(12), texts("😀".repeat(12)).joinToString(""))
        assertTrue(texts("😀".repeat(12)).size > 2)
        for (part in texts("ağaç 😀\n".repeat(9), block = 20)) assertTrue(part, part.lines().all { it == "ağaç 😀" })
    }

    /** What is here keeps its place as more of it comes after it, and as the beginning comes that was missing. */
    @Test fun whatIsHereOfAnOutputStaysWhereItIsAsMoreOfItComes() {
        val whole = (1..400).joinToString("\n") { "line $it of it" }
        val all = inParts(whole, 0, 100)
        assertEquals(whole, all.joinToString("\n") { it.text })
        assertEquals(all.map { it.at }, all.map { it.at }.distinct())
        val missing = 2_345
        val end = inParts(whole.substring(missing), missing.toLong(), 100)
        // But for the first, which is cut somewhere in its middle.
        assertTrue(end.size > 2)
        assertEquals(all.takeLast(end.size - 1), end.drop(1))
        val begun = inParts(whole.substring(0, 4_000), 0, 100)
        assertEquals(all.take(begun.size - 1), begun.dropLast(1))
        // The same by the bytes the computer counts, where letters have several.
        val letters = (1..400).joinToString("\n") { "satır $it, değişti" }
        val from = letters.indexOf("satır 90,")
        val rest = inParts(letters.substring(from), letters.substring(0, from).toByteArray().size.toLong(), 100)
        assertEquals(inParts(letters, 0, 100).takeLast(rest.size - 1), rest.drop(1))
    }

    /** The end of an output is read before its beginning comes, in the colours that hold there, and stays the same then. */
    @Test fun colouredLinesStayWhereTheyAreAsWhatWasMissingComes() {
        val lines = (1..400).map { "\u001b[1;32mok\u001b[0m   package/$it\u001b[2m 0.${it}s\u001b[0m" }
        val whole = "\u001b[33m" + lines.joinToString("\n") + "\n\u001b[31mFAILED\n" + (1..60).joinToString("\n") { "why it is so, part $it" }
        val cut = whole.indexOf("package/200")
        val held = whole.substring(cut)
        val before = ranParts(held, cut.toLong(), block = 100)
        val all = ranParts(whole, 0, held, cut.toLong(), block = 100)
        assertTrue(before.size > 20)
        // But for the first, which is cut somewhere in its middle.
        assertEquals(before.drop(1), all.takeLast(before.size - 1))
        assertEquals("a part begins in the colour that the one before ended in", Printed.Tint.Named(1), before.last().pen.ink)
        assertEquals(Printed.words(whole), all.joinToString("\n") { Printed.words(it.text) })
        assertEquals(all.map { it.at }, all.map { it.at }.distinct().sorted())
        // A line that was written over is the one it was at last, in whichever part it stands.
        assertEquals(listOf("100%", "done"), ranParts((1..99).joinToString("") { "$it%\r" } + "100%\ndone\n", 0, block = 4).map { it.text })
    }

    private companion object {
        val TURKISH: Locale = Locale.forLanguageTag("tr")
    }
}
