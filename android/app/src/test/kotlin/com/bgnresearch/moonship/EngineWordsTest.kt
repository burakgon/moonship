package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatPipe
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The engine's fixed words in Turkish, through the whole table the app carries (`res/raw/engine_words.tsv`, from
 * road-0180's `engine-words.tsv`). */
class EngineWordsTest {
    private val table = File("src/main/res/raw/engine_words.tsv").readText()
    private val words = EngineWords(table)
    private val rows = table.lines().filter { it.isNotBlank() && !it.startsWith('#') && '\t' in it }
        .map { it.substringBefore('\t') to it.substringAfter('\t').trimEnd('\r') }.filter { it.second.isNotEmpty() }

    @Test fun everyLineOfTheTableIsSaidInTurkish() {
        assertTrue("the table has its lines", rows.size > 10)
        // The iPhone's table writes its places another way: a row taken over from there as it stands is never said.
        assertEquals(emptyList<String>(), rows.map { it.first }.filter { "%@" in it || "\$@" in it })
        val numbered = Regex("%(\\d)\\\$s")
        for ((english, turkish) in rows) {
            if (english in MAKERS) {
                // A maker is said where a maker stands, never as a sentence of its own.
                val fill = { text: String -> numbered.replace(text.replace("%s", "24")) { if (it.groupValues[1] == "1") "Codex" else "24" } }
                assertEquals(english, fill(turkish), words.maker(fill(english)))
                assertEquals(english, fill(english), words.say(fill(english)))
                continue
            }
            val places = english.split("%s").size - 1
            val named = numbered.findAll(english).count()
            when {
                named > 0 -> {
                    // Two places or more, named in the English's order; the Turkish says each once, in its own order.
                    assertEquals(english, 0, places)
                    assertTrue(english, named >= 2)
                    assertEquals(english, (1..named).toList(), numbered.findAll(english).map { it.groupValues[1].toInt() }.toList())
                    assertEquals(english, (1..named).toList(), numbered.findAll(turkish).map { it.groupValues[1].toInt() }.toList().sorted())
                    for (filled in listOf(listOf("Codex", "exit 2", "x", "w", "/work/orbit"), listOf("src/render.rs", "origin/main", "y", "v", "/t"), listOf("İçerik.md", "3 commits", "z", "u", "/s"))) {
                        val fill = { text: String -> numbered.replace(text) { filled[it.groupValues[1].toInt() - 1] } }
                        assertEquals(english, fill(turkish), words.say(fill(english)))
                    }
                }
                places == 0 -> assertEquals(english, turkish, words.say(english))
                places == 1 -> {
                    // A place filled in with words of its own, even ones that look like the table's.
                    for (filled in listOf("cargo bench idle_frames", "src/render.rs", "İçerik.md")) {
                        assertEquals(english, turkish.replace("%s", filled), words.say(english.replace("%s", filled)))
                    }
                }
                else -> throw AssertionError("$english: two places are named %1\$s and %2\$s")
            }
        }
    }

    /** The form of rows of two places (road-0290's TURKISH-REVIEW.md): the Turkish may turn the places round, and a row
     * that does not hold each place once is not read. */
    /** The computer's source beside the two phones' tables, read by the check itself: a sentence a phone would say in
     * English is named here with the place it is said at, and a row only one phone has. */
    @Test fun everySentenceOfTheComputerHasItsTurkish() {
        val check = ProcessBuilder("python3", "-I", "../../tools/phone-words.py").redirectErrorStream(true).start()
        val said = check.inputStream.bufferedReader().use { it.readText() }
        assertEquals(said, 0, check.waitFor())
    }

    @Test fun aRowOfTwoPlacesTakesEachInItsOrder() {
        assertEquals("Git dosya ağacında olması gereken 12 dosyanın yalnızca 9 tanesi vardı, bu yüzden tutulmadı.",
            words.say("Git's tree of the files held 9 of the 12 it should, so it was not kept."))
        assertEquals("origin/main kaynağından 3 commit çekildi.", words.say("Pulled 3 commits from origin/main."))
        assertEquals("origin/main kaynağından 1 commit çekildi ve birleştirildi.", words.say("Pulled 1 commit from origin/main and merged them."))
        // The first place takes the least it can, the last the rest: a colon in what an agent said stays its own.
        assertEquals("Codex başlamadı: exit 2: not found", words.say("Codex did not start: exit 2: not found"))
        // A whole sentence goes before one with places.
        assertEquals("Bu bilgisayardaki Moonship zamanlanmış görevleri çalıştırmıyor: saati başlamadı. Çalıştırmak için Moonship’i yeniden başlatın.",
            words.sentences("This computer's Moonship does not run scheduled tasks: its clock has not started. Restart Moonship to run them."))
        val odd = EngineWords("Took %1\$s as %2\$s has it.\t%1\$s alındı.\nMoved %2\$s to %1\$s.\t%1\$s %2\$s.\nSaid %s and %1\$s.\t%s %1\$s.\n" +
            "Kept %1\$s from %2\$s.\t%2\$s içinden %1\$s tutuldu.\n")
        for (text in listOf("Took a.rs as main has it.", "Moved b to a.", "Said x and y.")) assertEquals(text, odd.say(text))
        assertEquals("main içinden a.rs tutuldu.", odd.say("Kept a.rs from main."))
    }

    /** Who made a task, in the computer's three forms (`tasks::caller`), said in Turkish wherever a phone shows one, and nowhere else. */
    @Test fun aMakerIsSaidWhereAMakerStands() {
        assertEquals("Terminal 24 içindeki bir program", words.maker("A program in Terminal 24"))
        assertEquals("Terminal 24 içindeki bir program", words.maker("a program in Terminal 24"))
        assertEquals("Terminal 3 içindeki Claude Code", words.maker("Claude Code in Terminal 3"))
        assertEquals("Bir Terminal’deki bir program", words.maker("A program in a Terminal"))
        // A Core before 0.29 named the Terminal alone.
        assertEquals("Terminal 7 içindeki bir program", words.maker("Terminal 7", older = true))
        for (other in listOf("Terminal 7", "Claude Code", "Codex in Terminal three", "It is on its way. Codex in Terminal 3", "")) {
            assertEquals(other, null, words.maker(other))
        }
        // On a task's page.
        val tr = File("src/main/res/values-tr/tasks_029.xml").readText()
        fun string(name: String) = Regex("<string name=\"$name\">([^<]*)</string>").find(tr)!!.groupValues[1].replace("\\'", "'")
        assertEquals("Oluşturan: Terminal 24 içindeki bir program. Çalışabilmesi için açın.",
            String.format(string("task_made_waiting"), words.maker("A program in Terminal 24")))
        // The bell's entry the computer titles, its maker said too.
        assertEquals("Oluşturan: Terminal 24 içindeki bir program", words.say("Made by a program in Terminal 24"))
        assertEquals("Oluşturan: Terminal 3 içindeki Codex", words.say("Made by Codex in Terminal 3"))
        assertEquals("Oluşturan: Bir Terminal’deki bir program", words.say("Made by a program in a Terminal"))
        // A sentence that names an agent in a Terminal is not taken for a maker.
        for (sentence in listOf("Codex in Terminal 3 is resting. It goes on by itself.", "Stopped by Claude Code in Terminal 3.",
            "Codex in Terminal 3")) {
            assertEquals(sentence, sentence, words.say(sentence))
        }
        assertEquals("Terminal 3 içinde kuruluyor.", words.say("It is being installed in Terminal 3."))
    }

    /** The round after the lab with the real Codex and Pi (road-0290's last pass): what a phone may show of it. */
    @Test fun whatTheRealLabsRoundSaysIsSaidInTurkish() {
        // A step Codex refused, or whose review failed or stopped, keeps its title as told: never "Ran" or "Edited".
        assertEquals("Çalıştırılmadı", words.step("Not run", "run", "refused"))
        assertEquals("Yapılmadı", words.step("Not made", "edit", "refused"))
        assertEquals("Codex’in denetçisi reddetti", words.step("Refused by Codex’s reviewer", "run", "refused"))
        assertEquals("Yapılmadı, Codex’in denetimi başarısız oldu", words.step("Not made, Codex’s review failed", "edit", "failed"))
        assertEquals("Çalıştırılmadı, denetimi durduruldu", words.step("Not run, its review was stopped", "run", "stopped"))
        assertEquals("Declined by the sandbox", words.step("Declined by the sandbox", "run", "refused"))
        assertEquals("Çalıştırdı", words.step("Ran", "run", "failed"))
        assertEquals("Çalıştırıyor, Pi’den gizli", words.step("Running, kept from Pi", "run", "doing"))
        // A message not sent says why, each sentence said.
        assertEquals("Codex on dakika içinde yeniden öne gelmedi. Sözleri Codex istem satırında gönderilmeden duruyor.",
            words.sentences("Codex was not in front again within ten minutes. Its words stand unsent in Codex's prompt."))
        // The list's line of an agent stopped with Ctrl-Z, and a note of Codex's.
        assertEquals("Ctrl-Z ile durduruldu · fg yazın", words.say(com.bgnresearch.moonship.bridge.Facts.STOPPED_JOB))
        assertEquals("Codex, gönderdiğiniz mesajdan sonra yanıtına yeniden başladı.",
            words.sentences("Codex began its answer again after the message you sent."))
        // A provider's refusal in a Pi chat is the provider's own: its name and what follows stay as they came.
        val provider = "OpenAI: You exceeded your current quota, please check your plan and billing details."
        assertEquals(provider, words.sentences(provider))
        // The two access lines of Codex reworded: the old ones are no rows.
        assertEquals("Çalışma alanında ve geçici klasörlerde düzenler ve komut çalıştırır; Codex bunların dışına çıkmak ya da ağı kullanmak istediğinde size sorar",
            words.say("Edits and runs commands in the workspace and the temporary folders; asks you when Codex wants to go beyond them or use the network"))
        assertEquals("Reads and runs what changes nothing; asks before anything else", words.say("Reads and runs what changes nothing; asks before anything else"))
    }

    /** Who sent a message the person did not write (0.29, `chat::sender`, `chat::sent_by`), said once in the note over it and
     * before its words while it waits: the sender by the rows that name one already, a computer's own name as it is. */
    @Test fun whoSentAMessageIsSaidByTheRowsOfItsSender() {
        assertEquals("Bunu Pull request’ler gönderdi.", words.sentences("Pull requests sent this."))
        assertEquals("Bunu bir Terminal’deki bir program gönderdi.", words.sentences("A program in a Terminal sent this."))
        assertEquals("Bunu Terminal 24 içindeki bir program gönderdi.", words.sentences("A program in Terminal 24 sent this."))
        assertEquals("Bunu Terminal 2 gönderdi.", words.sentences("Terminal 2 sent this."))
        assertEquals("Bunu Moonship gönderdi.", words.sentences("Moonship sent this."))
        assertEquals("Bunu MacBook gönderdi.", words.sentences("MacBook sent this."))
        assertEquals("Bunu Moonship, plan sıfırlanınca gönderdi.", words.sentences("Moonship sent this at the plan's reset."))
        assertEquals("Bunu “Nightly” zamanlanmış görevi gönderdi.", words.sentences("Scheduled task “Nightly” sent this."))
        // Before the words of one that waits.
        assertEquals("Pull request’ler", words.sender("Pull requests"))
        assertEquals("“Nightly” zamanlanmış görevi", words.sender("Scheduled task “Nightly”"))
        assertEquals("Bir Terminal’deki bir program", words.sender("A program in a Terminal"))
        assertEquals("Moonship (sıfırlanınca)", words.sender("Moonship at the reset"))
        assertEquals("MacBook", words.sender("MacBook"))
    }

    @Test fun aStepIsTitledByItsVerbAndStateWhereItsTitleIsNotInTheTable() {
        assertEquals("Düzenledi", words.step("Edited", "edit", "done"))
        assertEquals("Çalıştırıyor", words.step("Running", "run", "doing"))
        // An agent's own title the table does not know: its verb and state say it.
        assertEquals("Düzenliyor", words.step("Patching", "edit", "doing"))
        assertEquals("Okudu", words.step("", "read", "done"))
        // An unknown verb keeps its title.
        assertEquals("Thinking hard", words.step("Thinking hard", "ponder", "done"))
        // The trust question's words, as the coordinator gave them.
        assertEquals("Bu klasöre güveniyor musunuz?", words.say("Do you trust this folder?"))
        assertEquals("Güven ve Sürdür", words.say("Trust and Go On"))
        assertEquals("Güvenme", words.say("Don’t Trust"))
        // What the list says of a chat that asks, and a conversation in its Terminal.
        assertEquals("cargo bench idle_frames çalıştırılsın mı?", words.say("Run cargo bench idle_frames?"))
        assertEquals("Bu komut çalıştırılsın mı?", words.say("Run this command?"))
        assertEquals("Terminal’i Göster", words.say("Show Terminal"))
        // A place filled in: a command that is being run.
        assertEquals("Çalıştırıyor: cargo bench idle_frames", words.say("Running cargo bench idle_frames"))
        assertEquals("Web’de arıyor: ghostty font", words.say("Searching the web ghostty font"))
    }

    /** Why a computer does not give this phone another one (`network`, `bridge::through`), with their names in it. */
    /** What the agent does now, as its chat tells it in one line: all but what the agent says itself. */
    @Test fun whatTheAgentDoesNowIsSaidInTurkish() {
        fun step(more: String = "", kind: String = "step"): ChatItem {
            var tell: (ByteArray) -> Unit = {}
            val line = ChatLine(1, "test", "Ada")
            line.connect { _, receive, _ ->
                tell = receive
                object : ChatPipe {
                    override fun write(bytes: ByteArray) = true
                    override fun close() = Unit
                }
            }
            val item = """{"id":"s","kind":"$kind","verb":"read","title":"Reading","what":"src/a.rs","state":"doing"$more}"""
            tell("""{"hello":1,"chat":"9f","epoch":"k","agent":"claude","name":"Claude Code","folder":"/orbit"}${"\n"}{"n":1,"set":[$item]}${"\n"}""".toByteArray())
            return line.items.single()
        }
        for ((told, turkish) in listOf("Waiting for Claude" to "Claude bekleniyor", "Waiting for 1 agent" to "1 ajan bekleniyor", "Waiting for 3 agents" to "3 ajan bekleniyor",
            "Thinking" to "Düşünüyor", "Stopping…" to "Durduruluyor…", "Starting Claude Code" to "Claude Code başlatılıyor",
            "Claude is overloaded, retrying (3 of 10)" to "Claude çok yoğun, yeniden deneniyor (3/10)")) assertEquals(turkish, words.now(told, null))
        assertEquals("Düşünüyor", words.now("Thinking", step(kind = "thought")))
        assertEquals("Codex henüz durmadı. Bir daha Durdur’a basmak onu ve arka planda çalıştırdıklarını sonlandırır.",
            words.now("Codex has not stopped yet. Stop again ends it, and what it runs in the background.", null))
        assertEquals("Okuyor: src/a.rs", words.now("Reading src/a.rs", step()))
        assertEquals("Okuyor: src/a.rs ve 2 tane daha", words.now("Reading src/a.rs and 2 more", step()))
        assertEquals("Waiting for the build", words.now("Waiting for the build", step(""","about":"Waiting for the build"""")))
        assertEquals("Waiting for the build ve 2 tane daha", words.now("Waiting for the build and 2 more", step(""","about":"Waiting for the build"""")))
    }

    @Test fun whyAnotherComputerIsNotReachedIsSaidInTurkish() {
        for ((english, turkish) in listOf(
            "MacBook Pro no longer knows this phone." to "MacBook Pro bu telefonu artık tanımıyor.",
            "MacBook Pro has no computer called studio any more." to "MacBook Pro bilgisayarında artık studio adında bir bilgisayar yok.",
            "MacBook Pro does not let this phone reach studio." to "MacBook Pro, bu telefonun studio bilgisayarına ulaşmasına izin vermiyor.",
            "studio does not let MacBook Pro in any more." to "studio, MacBook Pro bilgisayarını artık kabul etmiyor.",
            "studio is disconnected on MacBook Pro." to "MacBook Pro bilgisayarında studio bağlantısı kesilmiş.",
            // Of the two rows that fit the first of these the one for a phone is said.
            "What MacBook Pro knows of this phone could not be read. Remove the phone there, and connect it again." to
                "MacBook Pro bilgisayarının bu telefon hakkında bildikleri okunamadı. Telefonu oradan kaldırıp yeniden bağlayın.",
            "What MacBook Pro knows of studio could not be read." to "MacBook Pro bilgisayarının studio hakkında bildikleri okunamadı.",
        )) assertEquals(turkish, words.sentences(english))
    }

    @Test fun whyACardAsksIsSaidLineByLine() {
        assertEquals("Bir alt ajan için: Turing\nTo measure it\nArdından ağı kullanabilir.",
            words.lines("For a sub-agent: Turing\nTo measure it\nIt may then use the network."))
        assertEquals("Ardından şuraya yazabilir: /opt.", words.lines("It may then write in /opt."))
        assertEquals("e.com adresine erişilsin mi?", words.say("Allow access to e.com?"))
        assertEquals("cargo bench ile başlayan komutlara her zaman izin ver", words.say("Always allow commands that begin with cargo bench"))
    }

    /** What a row and a notification say of one that waits (`chat::show::wants`): why and what in one line, each as the table says it. */
    @Test fun whyAndWhatInOneLineAreEachSaid() {
        for ((english, turkish) in listOf(
            "To fetch the index · Run cargo add rand?" to "To fetch the index · cargo add rand çalıştırılsın mı?",
            "It may then use the network. · Allow more access?" to "Ardından ağı kullanabilir. · Daha geniş erişime izin verilsin mi?",
            "Path is outside the project · Read /etc/hosts?" to "Path is outside the project · /etc/hosts okunsun mu?",
            "Files the issue · Use linear · create_issue?" to "Files the issue · linear · create_issue kullanılsın mı?",
            "Red · Blue · Run make?" to "Red · Blue · make çalıştırılsın mı?",
            // The question first, where it says itself what it is about.
            "Allow access to e.com? · It may then use the network." to "e.com adresine erişilsin mi? · Ardından ağı kullanabilir.",
            // Without a question of the table's it stays as it came.
            "Which color? · Red · Blue" to "Which color? · Red · Blue",
        )) {
            assertEquals(turkish, words.say(english))
            assertEquals(turkish, words.sentences(english))
        }
    }

    /** A note of taking back (`chat/talk/back.rs`) is made of sentences the table holds one by one. */
    @Test fun aNoteOfSeveralSentencesIsSaidSentenceBySentence() {
        assertEquals("“Fix the parser.” öncesine dönüldü. Dosyalar da geri alındı. O kontrol noktasında bu klasörün içinde olan bir depo, " +
            "vendor/lib/, artık yerinde değil: o zamandan beri oluşan dosyalar, bazıları onun olabileceği için tutuldu.",
            words.sentences("Went back to before “Fix the parser.”. The files were taken back too. A repository inside this folder at that " +
                "checkpoint, vendor/lib/, is no longer there: files made since were kept, as some may be its own."))
        // Files that stayed, one and more, whether since changed or never kept.
        assertEquals("“Fix it” öncesine dönüldü. Dosyalar da geri alındı; olduğu gibi kalan 1 dosya dışında: src/new.txt.",
            words.sentences("Went back to before “Fix it”. The files were taken back too, but for 1 file that stayed as it is: src/new.txt."))
        assertEquals("“Fix it” öncesine dönüldü. Dosyalar da geri alındı; olduğu gibi kalan 2 dosya dışında: a.rs, b.rs. 3 dosya tutulmadı " +
            "(10 MB’tan büyük, okunamıyor ya da normal bir dosya değil) ve olduğu gibi kalıyor: a.mov, b.mov, c.mov. Bunun içindeki 2 depo " +
            "tutulmadı ve olduğu gibi kalıyor: lib/x/, lib/y/.",
            words.sentences("Went back to before “Fix it”. The files were taken back too, but for 2 files that stayed as they are: a.rs, b.rs. " +
                "3 files were not kept (over 10 MB, unreadable or not a regular file) and stay as they are: a.mov, b.mov, c.mov. " +
                "2 repositories inside this one were not kept and stay as they are: lib/x/, lib/y/."))
        // One the table does not know stays as it came beside those it does.
        assertEquals("Mesajınızın öncesine dönüldü. Two of them had never been kept at all.",
            words.sentences("Went back to before your message. Two of them had never been kept at all."))
        // Lines under one another are each said as their sentences.
        assertEquals("Claude Code başlamadı (exit 1).\nBir daha denemek için yeniden gönderin.",
            words.sentences("Claude Code did not start (exit 1).\nSend Again to try once more."))
        assertEquals("Claude Code beklenmedik biçimde sona erdi (exit 1).\nŞimdiye kadar yaptıkları duruyor: bir sonraki mesajınız onu yeniden başlatır.",
            words.sentences("Claude Code ended unexpectedly (exit 1).\nWhat it did so far is kept: your next message starts it again."))
        assertEquals("one\n\ntwo", words.sentences("one\n\ntwo"))
        // A key of more than one sentence is taken whole, and one sentence as the table says it.
        assertEquals(words.say("Codex was not started. Its folder is not trusted."), words.sentences("Codex was not started. Its folder is not trusted."))
        // The folders of several repositories, named one after another in Turkish too.
        assertEquals("Bu klasörlere güveniyor musunuz?", words.say("Do you trust these folders?"))
        assertEquals("Claude Code başlatılmadı. web, server ve docs klasörlerine güvenilmiyor.",
            words.sentences("Claude Code was not started. The folders web, server and docs are not trusted."))
        assertEquals("Codex başlatılmadı. server klasörüne güvenilmiyor.", words.sentences("Codex was not started. The folder server is not trusted."))
        for ((english, turkish) in listOf(
            "Claude Code can read, change and run files in these folders, and settings kept in them can run commands without asking." to
                "Claude Code bu klasörlerdeki dosyaları okuyabilir, değiştirebilir ve çalıştırabilir; içlerindeki ayarlar sormadan komut çalıştırabilir.",
            "Claude Code has not started here: its folder is not trusted yet." to "Claude Code burada başlamadı: klasörüne henüz güvenilmiyor.",
            "Codex has not started here: the folder server is not trusted yet." to "Codex burada başlamadı: server klasörüne henüz güvenilmiyor.",
            "Codex has not started here: the folders web, server and docs are not trusted yet." to "Codex burada başlamadı: web, server ve docs klasörlerine henüz güvenilmiyor.",
        )) assertEquals(turkish, words.sentences(english))
        assertEquals("Claude Code 5 saatlik sınırına ulaştı", words.sentences("Claude Code reached its 5-hour limit"))
        assertEquals("Measure the frames. Then stop.", words.sentences("Measure the frames. Then stop."))
    }

    /** What follows a sentence can be more than one that the table has as one: it is said whole there too, and not left in English. */
    @Test fun severalSentencesThatAreOneAreSaidWholeAfterAnother() {
        assertEquals("Ajana söylenmedi. Terminal 17 içinde Moonship’in söz verebileceği bir sohbet yok. Söz vermek için ajanını sohbet olarak açın: " +
            "Claude Code, Codex, Antigravity ve Pi bunları kendi programlarında da alabilir.",
            words.sentences("The agent was not told. Terminal 17 holds no chat Moonship can give words to. Open its agent as a chat to give it words: " +
                "Claude Code, Codex, Antigravity and Pi can be given them in their own program too."))
        val few = EngineWords(listOf("The files were taken back too." to "Dosyalar da geri alındı.", "Terminal %s holds no chat. Open its agent as a chat." to
            "Terminal %s içinde sohbet yok. Ajanını sohbet olarak açın.", "It waits. Try again." to "Bekliyor. Yeniden deneyin.", "It waits." to "Bekliyor!")
            .joinToString("\n") { (english, turkish) -> "$english\t$turkish" })
        assertEquals("Dosyalar da geri alındı. Terminal 3 içinde sohbet yok. Ajanını sohbet olarak açın.",
            few.sentences("The files were taken back too. Terminal 3 holds no chat. Open its agent as a chat."))
        // With a place or without one, however far on it begins, and after what the table does not know.
        assertEquals("Dosyalar da geri alındı. So it is.  Bekliyor. Yeniden deneyin.", few.sentences("The files were taken back too. So it is.  It waits. Try again."))
        // What comes after it is not taken in: each is said on its own then.
        assertEquals("Dosyalar da geri alındı. Bekliyor! Try again. Now.", few.sentences("The files were taken back too. It waits. Try again. Now."))
    }

    /** Why a file of Moonship's own does not read is said with the rest of its sentence, to its last word. */
    @Test fun whyAFileOfMoonshipsDoesNotReadIsSaidInTurkish() {
        for ((english, turkish) in listOf(
            "Moonship could not read your MCP servers in ~/.config/moonship/mcp-servers: others may read it, and Moonship reads it only as its " +
                "owner’s alone (mode 600, it is 644). It changes none of them until that file reads again." to
                "Moonship MCP sunucularınızı okuyamadı (~/.config/moonship/mcp-servers): dosyayı başkaları da okuyabiliyor, Moonship ise onu " +
                "yalnızca sahibine açıksa okur (izinleri 600 olmalı, şimdi 644). O dosya yeniden okunana kadar hiçbirini değiştirmez.",
            "Moonship could not read your MCP servers in ~/.config/moonship/mcp-servers: its server linear does not read (it has no name). It " +
                "changes none of them until that file reads again." to
                "Moonship MCP sunucularınızı okuyamadı (~/.config/moonship/mcp-servers): içindeki linear sunucusu okunamıyor (it has no name). O " +
                "dosya yeniden okunana kadar hiçbirini değiştirmez.",
            "Moonship could not read the projects’ settings in ~/.config/moonship/projects: it is a link, and Moonship reads only a file of its " +
                "own there. It changes none of them until that file reads again." to
                "Moonship projelerin ayarlarını okuyamadı (~/.config/moonship/projects): dosya bir bağlantı, Moonship ise orada yalnızca " +
                "dosyanın kendisini okur. O dosya yeniden okunana kadar hiçbirini değiştirmez.",
        )) {
            assertEquals(english, turkish, words.sentences(english))
            assertEquals(english, turkish, words.say(english))
        }
    }

    /** What the computer says of the setups and the pull requests of a workspace of several repositories. */
    @Test fun whatIsSaidOfSeveralRepositoriesIsSaidInTurkish() {
        for ((english, turkish) in listOf(
            "Setting up server: uv sync" to "server kuruluyor: uv sync",
            "Setting up: pnpm install: twice" to "Kuruluyor: pnpm install: twice",
            "Setting up server" to "server kuruluyor",
            "Set up acme/server" to "acme/server kurulumu",
            "Setup of server failed" to "server kurulumu başarısız oldu",
            "Setup of server ended with 4." to "server kurulumu 4 koduyla bitti.",
            "Setup of server was stopped." to "server kurulumu durduruldu.",
            "Setup of server may have run." to "server kurulumu çalışmış olabilir.",
            "Moonship could not run the setup of server: No such file" to "Moonship server kurulumunu çalıştıramadı: No such file",
            "Go On" to "Devam Et",
            "web and server are still open." to "web ve server hâlâ açık.",
            "server is still open." to "server hâlâ açık.",
            "4 other repositories are still open." to "4 depo daha açık.",
            "Went back to before “Fix it”. The files were taken back too, in web. Those in server and docs stay as they are." to
                "“Fix it” öncesine dönüldü. web deposundaki dosyalar da geri alındı. server ve docs depolarındakiler olduğu gibi kalıyor.",
            // A reason the table knows is said with the sentence it stands in; another as it came.
            "server could not be taken back: That checkpoint is no longer kept. Nothing was changed." to
                "server geri alınamadı: O kontrol noktası artık tutulmuyor. Hiçbir şey değişmedi.",
            "Those in server stay as they are: Git could not keep the files." to
                "server deposundakiler olduğu gibi kalıyor: Git dosyaları tutamadı.",
            "Those in server stay as they are: fatal: bad object." to
                "server deposundakiler olduğu gibi kalıyor: fatal: bad object.",
            "Those in server stay as they are: its Git repository has too many files to keep at every message." to
                "server deposundakiler olduğu gibi kalıyor: Git deposunda her mesajda tutulamayacak kadar çok dosya var.",
            "server could not be taken back: none of its files could be written. Nothing was changed." to
                "server geri alınamadı: dosyalarının hiçbiri yazılamadı. Hiçbir şey değişmedi.",
            "server could not be taken back: it is in a partial clone, whose files Git may fetch from the network to read them. Nothing was changed." to
                "server geri alınamadı: kısmi bir klonda; Git dosyaları okumak için onları ağdan indirebilir. Hiçbir şey değişmedi.",
            "Turns here cannot be taken back with their files in server: it is in a partial clone, whose files Git may fetch from the network to read them." to
                "Buradaki turlar server deposundaki dosyalarıyla birlikte geri alınamaz: kısmi bir klonda; Git dosyaları okumak için onları ağdan indirebilir.",
            "This turn could not be recorded in web, so its files there cannot be taken back: it was typed in the Terminal, where its files are not kept as a turn begins." to
                "Bu tur web deposunda kaydedilemedi, bu yüzden oradaki dosyaları geri alınamaz: Terminal’de yazıldı; orada bir tur başlarken dosyaları tutulmuyor.",
            // Other agents work in the repositories beside the conversation's own.
            "Those in server stay as they are: another agent worked in it at the same time." to
                "server deposundakiler olduğu gibi kalıyor: aynı anda orada başka bir ajan çalıştı.",
            "Those in server stay as they are: Moonship could not tell whether another agent worked in it at the same time." to
                "server deposundakiler olduğu gibi kalıyor: Moonship aynı anda orada başka bir ajanın çalışıp çalışmadığını öğrenemedi.",
            "The files cannot be taken back in web: another agent worked in it at the same time." to
                "web deposundaki dosyalar geri alınamaz: aynı anda orada başka bir ajan çalıştı.",
            "A deletion that was cut off left its files at /home/dev/.fix. There are others at /home/dev/fix by now: move those away first." to
                "Yarıda kalan bir silmenin dosyaları şurada duruyor: /home/dev/.fix. Şurada artık başka dosyalar var: /home/dev/fix. Önce onları başka yere taşıyın.",
            "Only on this computer" to
                "Yalnızca bu bilgisayarda",
            // What an agent was told of them: our words to it stay as it got them.
            "Kimi was told: This work has several Git repositories: web (here), server (../server). Each has its own branch and commits." to
                "Kimi ajanına şu söylendi: This work has several Git repositories: web (here), server (../server). Each has its own branch and commits.",
            "Kimi was told where server is. It may ask before it changes files there." to
                "server deposunun yeri Kimi ajanına söylendi. Oradaki dosyaları değiştirmeden önce sorabilir.",
            "Kimi was told where api, server and docs are. It may ask before it changes files there." to
                "api, server ve docs depolarının yeri Kimi ajanına söylendi. Oradaki dosyaları değiştirmeden önce sorabilir.",
            "This Codex works in one folder. It may ask before it changes files in server." to
                "Bu Codex tek bir klasörde çalışıyor. server deposundaki dosyaları değiştirmeden önce sorabilir.",
            "This Codex works in one folder. It may ask before it changes files in api, server and docs." to
                "Bu Codex tek bir klasörde çalışıyor. api, server ve docs depolarındaki dosyaları değiştirmeden önce sorabilir.",
        )) assertEquals(turkish, words.sentences(english))
        // The title of a setup's step names it, whatever its verb would say.
        assertEquals("server kuruluyor", words.step("Setting up server", "run", "doing"))
        assertEquals("server kurulumu", words.step("Set up server", "run", "failed"))
    }

    /** A repository that joined, a branch made in each of several, a fork over them and their deletion. */
    @Test fun whatBecameOfABranchInSeveralIsSaidInTurkish() {
        for ((english, turkish) in listOf(
            "server was added. Claude Code has it from the next message on." to
                "server eklendi. Claude Code bir sonraki mesajdan itibaren ona erişebilir.",
            "docs and api were added. Codex has them from the next message on." to
                "docs ve api eklendi. Codex bir sonraki mesajdan itibaren onlara erişebilir.",
            "Claude Code did not get the message. The folder server is not trusted." to "Claude Code mesajı almadı. server klasörüne güvenilmiyor.",
            "Claude Code did not get the message. The folders api, server and docs are not trusted." to
                "Claude Code mesajı almadı. api, server ve docs klasörlerine güvenilmiyor.",
            "Forked from a conversation with Codex after this answer, into a workspace of its own on branch ms/fix in web and server, with the files as they were then. What is said here does not go there." to
                "Codex ile bir konuşmadan, bu yanıttan sonra, web ve server depolarının ms/fix dalında kendi çalışma alanına, dosyalar o zamanki hâlleriyle çatallandı. Burada söylenenler oraya gitmez.",
            "Forked from “Mend the parser” after this answer, into a workspace of its own on branch ms/fix in web and server, with the files as they were then. What is said here does not go there." to
                "“Mend the parser” konuşmasından, bu yanıttan sonra, web ve server depolarının ms/fix dalında kendi çalışma alanına, dosyalar o zamanki hâlleriyle çatallandı. Burada söylenenler oraya gitmez.",
            "Continues “Mend the parser. Then test it”, a conversation with Codex. What was said there goes along with your first message here." to
                "Codex ile “Mend the parser. Then test it” konuşmasını sürdürür. Orada söylenenler buradaki ilk mesajınızla birlikte gider.",
            "server has a branch ms/fix already. Write another name, or untick server." to
                "server deposunda ms/fix dalı zaten var. Başka bir ad yazın ya da server deposunun işaretini kaldırın.",
            "web has a branch ms/fix already. Write another name. Nothing was made." to
                "web deposunda ms/fix dalı zaten var. Başka bir ad yazın. Hiçbir şey oluşturulmadı.",
            "web, server and 2 more in this folder are Git repositories already." to "Bu klasördeki web, server ve 2 klasör daha zaten Git deposu.",
            "Git couldn’t delete the folder of web. Deleted so far: server, docs." to
                "Git, web deposunun klasörünü silemedi. Şimdiye kadar silinenler: server, docs.",
            "No branch was made in server. Its folder is not there." to
                "server deposunda dal açılmadı. Klasörü yerinde değil.",
            "No branch was made in notes. Make the first commit there to start branches." to
                "notes deposunda dal açılmadı. Dal açmak için orada ilk commit’i yapın.",
            "server is not at /home/dev/server any more. Add it to the project from where it is now first." to
                "server artık burada değil: /home/dev/server. Önce onu şimdi bulunduğu yerden projeye ekleyin.",
            "The project’s folder is not at /home/dev/acme any more. Say on its page where it is now first." to
                "Projenin klasörü artık burada değil: /home/dev/acme. Önce projenin sayfasında şimdi nerede olduğunu söyleyin.",
            "server is a worktree of the same repository as web, which is in this project already." to
                "server, bu projede zaten olan web ile aynı deponun bir worktree’si.",
            // What is said of one begins with its name, which stays as it is, and so does what the table does not know.
            "server: No space left on the disk. Nothing was made." to "server: Diskte yer kalmadı. Hiçbir şey oluşturulmadı.",
            "server: This branch or folder already exists. Choose another name." to "server: Bu dal ya da klasör zaten var. Başka bir ad seçin.",
            "server: Git could not make its folder: invalid reference. The branch ms/fix is still in web, server and docs." to
                "server: Git klasörünü oluşturamadı: invalid reference. ms/fix dalı hâlâ web, server ve docs depolarında.",
            "server: Git can’t read this worktree. Check /home/dev/server in a Terminal." to
                "server: Git bu worktree’yi okuyamıyor. /home/dev/server klasörüne bir Terminal’de bakın.",
            "server: fatal: bad object." to "server: fatal: bad object.",
        )) assertEquals(turkish, words.sentences(english))
    }

    /** The two kinds of notification of 0.31 as the Core words them (`usage/alerts.rs`): the limit's name a renewed one
     * carries and the time a banked reset ends in come out whole in Turkish; a name no row knows stays as the Core wrote it. */
    @Test fun aRenewedLimitAndABankedResetAreSaidWhole() {
        for ((english, turkish) in listOf(
            "Claude Code · second can work again" to "Claude Code · second yeniden çalışabilir",
            "Its week renewed." to "Haftalık sınırı yenilendi.",
            "Its 5-hour window renewed." to "5 saatlik sınırı yenilendi.",
            "Its month renewed." to "Aylık sınırı yenilendi.",
            "Its limit renewed." to "Sınırı yenilendi.",
            "Its Fable week renewed." to "Fable haftalık sınırı yenilendi.",
            "Its Gemini Models 5 hours renewed." to "Gemini Models 5 saatlik sınırı yenilendi.",
            "Its Codex month renewed." to "Codex aylık sınırı yenilendi.",
            "Its Claude and GPT models limit renewed." to "Claude and GPT models sınırı yenilendi.",
            "Its 5-hour window and week renewed." to "5 saatlik ve haftalık sınırları yenilendi.",
            "Its 5-hour window and month renewed." to "5 saatlik ve aylık sınırları yenilendi.",
            "Its week and month renewed." to "Haftalık ve aylık sınırları yenilendi.",
            "Its 5-hour window, week and month renewed." to "5 saatlik, haftalık ve aylık sınırları yenilendi.",
            "Its week and Fable week renewed." to "Haftalık ve Fable haftalık sınırları yenilendi.",
            "Its 5-hour window and Fable week renewed." to "5 saatlik ve Fable haftalık sınırları yenilendi.",
            "Its 5-hour window, week and Fable week renewed." to "5 saatlik, haftalık ve Fable haftalık sınırları yenilendi.",
            // A name no row knows: as the Core wrote it.
            "Its quarter renewed." to "quarter yenilendi.",
            "A banked reset of Codex ends today at 18:24" to "Codex için biriktirilmiş bir sıfırlama bugün saat 18:24 olunca bitiyor",
            "A banked reset of Codex ends tomorrow at 09:20" to "Codex için biriktirilmiş bir sıfırlama yarın saat 09:20 olunca bitiyor",
            "A banked reset of Codex ends in 44m" to "Codex için biriktirilmiş bir sıfırlamanın bitmesine 44 dakika kaldı",
            "A banked reset of Codex ends in 18h" to "Codex için biriktirilmiş bir sıfırlamanın bitmesine 18 saat kaldı",
            "A banked reset of Codex ends in 23h 10m" to "Codex için biriktirilmiş bir sıfırlamanın bitmesine 23 saat 10 dakika kaldı",
            "A banked reset of Codex ends in 2d" to "Codex için biriktirilmiş bir sıfırlamanın bitmesine 2 gün kaldı",
            "A banked reset of Codex ends in 2d 23h" to "Codex için biriktirilmiş bir sıfırlamanın bitmesine 2 gün 23 saat kaldı",
            "2 banked resets of Claude Code · work end today at 18:24" to "Claude Code · work için biriktirilmiş 2 sıfırlama bugün saat 18:24 olunca bitiyor",
            "2 banked resets of Codex end tomorrow at 09:20" to "Codex için biriktirilmiş 2 sıfırlama yarın saat 09:20 olunca bitiyor",
            "2 banked resets of Codex end in 44m" to "Codex için biriktirilmiş 2 sıfırlamanın bitmesine 44 dakika kaldı",
            "2 banked resets of Codex end in 18h" to "Codex için biriktirilmiş 2 sıfırlamanın bitmesine 18 saat kaldı",
            "2 banked resets of Codex end in 23h 10m" to "Codex için biriktirilmiş 2 sıfırlamanın bitmesine 23 saat 10 dakika kaldı",
            "2 banked resets of Codex end in 2d" to "Codex için biriktirilmiş 2 sıfırlamanın bitmesine 2 gün kaldı",
            "2 banked resets of Codex end in 2d 23h" to "Codex için biriktirilmiş 2 sıfırlamanın bitmesine 2 gün 23 saat kaldı",
            "3 banked. Use it or it is gone." to "3 biriktirilmiş hak var. Kullanın, yoksa gider.",
            "3 banked. Use them or they are gone." to "3 biriktirilmiş hak var. Kullanın, yoksa giderler.",
        )) assertEquals(english, turkish, words.say(english))
    }

    @Test fun whatIsNotInTheTableStaysAsItCame() {
        for (text in listOf("", "Measure the frames a hidden pane draws", "cargo test render", "Allow github › create_pull_request ")) {
            assertEquals(text, words.say(text))
        }
    }

    private companion object {
        val MAKERS = setOf("%1\$s in Terminal %2\$s", "A program in Terminal %s", "A program in a Terminal")
    }
}
