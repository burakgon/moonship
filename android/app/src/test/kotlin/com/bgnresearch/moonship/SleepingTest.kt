package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Lost
import com.bgnresearch.moonship.bridge.Sleep
import com.bgnresearch.moonship.bridge.SleepTold
import com.bgnresearch.moonship.kit.MenuRows
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Agents asleep: what is offered for them, what is asked before and what is said of it in both languages, and which key wakes one. */
class SleepingTest {
    private val english = AppWords.english
    private val turkish = AppWords.turkish

    private fun agent(id: Int, sleep: Sleep, says: String = "") = Facts(id, sleep = sleep, sleepSays = says)
    /** What both languages say. */
    private fun says(words: Say) = english.say(words) to turkish.say(words)

    @Test fun thoseThatCanArePutToSleepAndElseThoseThatSleepAreWoken() {
        val can = agent(1, Sleep.Can)
        val works = agent(2, Sleep.NotNow, "Working")
        val sleeps = agent(3, Sleep.Asleep, "All 14 tests pass")
        val failed = agent(4, Sleep.NotWoken, "Its conversation is gone.")
        val wakes = agent(5, Sleep.Waking)
        val shell = agent(6, Sleep.None)
        // One alone is asked about, also beside a shell.
        assertEquals(SleepOffer.Put(listOf(1), alone = true), SleepOffer.of(listOf(shell, can)))
        assertEquals(SleepOffer.Put(listOf(1, 7), alone = false), SleepOffer.of(listOf(can, sleeps, works, can.copy(id = 7))))
        assertEquals(SleepOffer.Wake(listOf(3)), SleepOffer.of(listOf(sleeps)))
        assertEquals(SleepOffer.Wake(listOf(3, 4)), SleepOffer.of(listOf(wakes, sleeps, works, failed)))
        assertEquals(SleepOffer.Not("Working"), SleepOffer.of(listOf(wakes, works, agent(8, Sleep.NotNow, "Asks You"))))
        assertEquals(SleepOffer.Wakes, SleepOffer.of(listOf(wakes)))
        // A shell, a Helper, or a computer that knows no sleep.
        assertNull(SleepOffer.of(listOf(shell)))
        assertNull(SleepOffer.of(emptyList()))
    }

    @Test fun aMenuSaysWhyItCannotBeDoneNow() {
        fun row(offer: SleepOffer?): String {
            val rows = MenuRows { id, values -> english.one(id, values) }
            rows.group { rows.sleepRow(this, offer, AppWords.engine::sentences) {} }
            return rows.groups.flatMap { it.rows }.joinToString { "${it.tag} ${it.words}" + (it.note?.let { note -> " ($note)" } ?: "") + if (it.enabled) "" else " off" }
        }
        assertEquals("agent-sleep Put to Sleep", row(SleepOffer.Put(listOf(1), alone = true)))
        assertEquals("agent-wake Wake", row(SleepOffer.Wake(listOf(1))))
        assertEquals("agent-wake Wake (Waking…) off", row(SleepOffer.Wakes))
        assertEquals("agent-sleep Put to Sleep (Çalışıyor) off", row(SleepOffer.Not("Working")))
        assertEquals("agent-sleep Put to Sleep (Henüz bir konuşması yok.) off", row(SleepOffer.Not("It has no conversation yet.")))
        assertEquals("", row(null))
    }

    @Test fun theQuestionHasALineForEachThingThatIsLost() {
        fun line(kind: Lost.Kind, vararg names: String, count: Int = 0) = says(Lost(kind, names.toList(), count).line("Fix the login"))
        assertEquals("Put “Fix the login” to Sleep?" to "“Fix the login” uykuya alınsın mı?", says(Say.of(R.string.sleep_ask, "Fix the login")))
        assertEquals("What you typed in “Fix the login” and did not send is lost." to "“Fix the login” içinde yazıp göndermediğiniz sözler kaybolur.",
            line(Lost.Kind.Typed))
        assertEquals("npm is still running, and ends." to "npm hâlâ çalışıyor; sona erer.", line(Lost.Kind.Runs, "npm", count = 1))
        assertEquals("npm and cargo are still running, and end." to "npm ve cargo hâlâ çalışıyor; sona erer.", line(Lost.Kind.Runs, "npm", "cargo", count = 2))
        assertEquals("npm, cargo and node are still running, and end.", line(Lost.Kind.Runs, "npm", "cargo", "node", count = 3).first)
        assertEquals("npm, cargo and 2 more are still running, and end." to "npm, cargo ve 2 tane daha hâlâ çalışıyor; sona erer.",
            line(Lost.Kind.Runs, "npm", "cargo", "node", "make", count = 4))
        // The computer cannot always tell their names.
        assertEquals("A command it started is still running, and ends." to "Başlattığı bir komut hâlâ çalışıyor; sona erer.", line(Lost.Kind.Runs, count = 1))
        assertEquals("2 commands it started are still running, and end." to "Başlattığı 2 komut hâlâ çalışıyor; sona erer.", line(Lost.Kind.Runs, count = 2))
        assertEquals("Its loop ends. Type /loop again once it is awake." to "Döngüsü sona erer. Uyanınca /loop komutunu yeniden yazın.", line(Lost.Kind.Loop))
        assertEquals("Its task for later does not run while it sleeps." to "Sonrası için verilen görev uyurken çalışmaz.", line(Lost.Kind.Later))
        assertEquals("It comes back without “--beta x”, which it was started with." to "Başlatılırken verilen “--beta x” olmadan geri gelir.",
            line(Lost.Kind.Words, "--beta", "x"))
        assertEquals("Moonship cannot see whether something is typed there and not sent." to
            "Moonship, orada yazılıp gönderilmemiş bir şey olup olmadığını göremiyor.", line(Lost.Kind.Unseen))
        assertEquals("Moonship cannot see how it is set now. It comes back as it was started, and asks before it acts." to
            "Moonship şu anki ayarlarını göremiyor. Başlatıldığı gibi geri gelir ve bir şey yapmadan önce sorar.", line(Lost.Kind.Mode))
    }

    private val mb = 1024L * 1024

    /** What is said of [told] in both languages, whether as a failure, and whom Undo wakes. */
    private fun came(told: SleepTold, alone: Boolean = true): Triple<String, String, List<Int>> {
        fun words(of: AppWords, say: (String) -> String) = SleepNews.of(told, alone, "Fix the login", of.locale).let { news ->
            news.said.joinToString(" ") { it.theirs?.let(say) ?: of.say(it) } + if (news.failed) " !" else ""
        }
        return Triple(words(english) { it }, words(turkish, AppWords.engine::sentences), SleepNews.of(told, alone, "", english.locale).undo)
    }

    @Test fun whatCameOfItIsSaidWithTheMemoryThatIsFreeAgain() {
        val lost = listOf(Lost(Lost.Kind.Typed))
        assertEquals(Triple("“Fix the login” is asleep. About 640 MB is free again.", "“Fix the login” uykuda. Yaklaşık 640 MB boşaldı.", listOf(7)),
            came(SleepTold(mapOf(7 to 640 * mb), emptyMap(), emptyMap())))
        // So little that it is not worth a word.
        assertEquals("“Fix the login” is asleep.", came(SleepTold(mapOf(7 to 49 * mb), emptyMap(), emptyMap())).first)
        assertEquals(Triple("3 agents are asleep. About 1.8 GB is free again.", "3 ajan uykuda. Yaklaşık 1,8 GB boşaldı.", listOf(1, 2, 3)),
            came(SleepTold(mapOf(1 to 600 * mb, 2 to 640 * mb, 3 to 603 * mb), emptyMap(), emptyMap()), alone = false))
        // Of several one may be all that sleeps: it is told by its name.
        assertEquals(Triple("“Fix the login” is asleep. 2 stay awake, because something would be lost.",
            "“Fix the login” uykuda. 2 ajan uyanık kaldı: uyutulursa bir şey kaybolur.", listOf(1)),
            came(SleepTold(mapOf(1 to 0L), mapOf(2 to lost, 3 to lost), mapOf(4 to "Working")), alone = false))
        assertEquals(Triple("1 stays awake, because something would be lost.", "1 ajan uyanık kaldı: uyutulursa bir şey kaybolur.", emptyList<Int>()),
            came(SleepTold(emptyMap(), mapOf(2 to lost), emptyMap()), alone = false))
        assertEquals("No quiet agent here can be put to sleep." to "Burada uykuya alınabilecek boşta bir ajan yok.",
            came(SleepTold(emptyMap(), emptyMap(), mapOf(4 to "Working")), alone = false).let { it.first to it.second })
        // Why one alone stays awake is a sentence, and what was asked for did not happen.
        fun stays(why: String) = came(SleepTold(emptyMap(), emptyMap(), mapOf(7 to why))).let { it.first to it.second }
        assertEquals("It is working. !" to "Şu an çalışıyor. !", stays("Working"))
        assertEquals("It asks you something. !" to "Size bir şey soruyor. !", stays("Asks You"))
        assertEquals("It is stopped with Ctrl-Z. !" to "Ctrl-Z ile durduruldu. !", stays("Stopped"))
        assertEquals("It goes on by itself later. !" to "Daha sonra kendiliğinden sürdürecek. !", stays("Goes On Later"))
        assertEquals("It has a Helper. !" to "Bir yardımcısı var. !", stays("Has a Helper"))
        // Somebody woke it in that very moment.
        assertEquals("It is waking. !" to "Şu an uyandırılıyor. !", stays("Waking…"))
        assertEquals("It has begun to work. !" to "Çalışmaya başladı. !", stays("It has begun to work."))
        assertEquals("There is no agent in it that can sleep. !" to "İçinde uyuyabilecek bir ajan yok. !", stays("There is no agent in it that can sleep."))
        assertEquals("$full !" to "Ekranını saklayacak yer yok. Uyanık kalıyor. !", stays(full))
        assertEquals("$late !" to "Ona zaman kalmadı. Uyanık kalıyor. !", stays(late))
    }

    /** Of several it is only told how many stay awake; what the person has to do something about is said after that. */
    @Test fun aFullDiskIsToldOfSeveralToo() {
        fun after(vararg why: String, alone: Boolean = false) =
            SleepNews.after(SleepTold(mapOf(1 to 640 * mb), emptyMap(), why.withIndex().associate { (at, words) -> at + 2 to words }), alone)?.theirs
        assertEquals(listOf(null, full, late, full), listOf(after("Working"), after("Working", full), after(late), after(late, full)))
        // One alone has said it already.
        assertNull(after(full, alone = true))
    }
    private val full = "There is no room to keep its screen. It stays awake."
    private val late = "There was no time left for it. It stays awake."

    @Test fun memoryIsSaidInTensAndThenInTenths() {
        fun said(mb: Double) = SleepNews.memory((mb * 1024 * 1024).toLong(), english.locale)
        assertEquals(listOf(null, "50 MB", "50 MB", "640 MB", "990 MB", "1 GB", "1 GB", "1.8 GB", "12 GB"),
            listOf(49.9, 50.0, 52.0, 643.0, 994.0, 996.0, 1024.0, 1843.0, 12_288.0).map(::said))
        assertEquals("1,8 GB", SleepNews.memory(1843 * mb, turkish.locale))
    }

    /** What a computer says of sleep is said in Turkish, wherever the app shows its words as they come. */
    @Test fun whyAnAgentDoesNotSleepOrWakeIsSaidInTurkish() {
        val said = AppWords.engine::sentences
        assertEquals(listOf("Çalışıyor", "Size Soruyor", "Durduruldu", "Sonra Sürecek", "Yardımcısı Var"),
            listOf("Working", "Asks You", "Stopped", "Goes On Later", "Has a Helper").map(said))
        assertEquals("Konuşmasının yeniden nasıl açılacağını bildirmedi.", said("It did not say how to open its conversation again."))
        assertEquals("Sohbet olarak gösteriliyor; kendiliğinden dinlenir.", said("Shown as a chat, it rests by itself."))
        assertEquals("Claude Code artık kurulu değil.", said("Claude Code is not installed any more."))
        // The note at the end of its conversation: why it did not wake, too, and an agent's own last line as it is.
        assertEquals("Uykuda. Yazacağınız mesaj onu uyandırır.", said("Asleep. Your next message wakes it."))
        assertEquals("Claude Code uyandırılıyor…", said("Waking Claude Code…"))
        for ((why, turkish) in listOf("Its conversation is gone." to "Konuşması artık yok.", "Its profile was removed." to "Profili kaldırılmış.",
            "Its folder is no longer there." to "Klasörü artık yok.", "It said nothing for a minute." to "Bir dakika boyunca hiçbir şey söylemedi.",
            "It ended without a word." to "Hiçbir şey söylemeden kapandı.", "Its conversation is open outside Moonship." to "Konuşması Moonship dışında açık.",
            "Its conversation is open in Terminal 3." to "Konuşması Terminal 3 içinde açık.",
            "Moonship's own program is not there any more." to "Moonship’in kendi programı artık yerinde değil.",
            "Cannot start the shell. Check the settings on this computer." to "Kabuk başlatılamıyor. Bu bilgisayardaki ayarları denetleyin.",
            "Codex is not installed any more." to "Codex artık kurulu değil.", "error: no such model" to "error: no such model")) {
            assertEquals("Codex uyanmadı: $turkish", said("Codex did not wake: $why"))
            // Beside its row, under its words.
            assertEquals(turkish, said(why))
        }
        // The alert's title.
        assertEquals("Codex uyanmadı", said("Codex did not wake"))
        assertEquals("Konuşması, uyanınca yeniden görünür.", said("Its conversation shows again once it is awake."))
    }

    @Test fun returnAloneWakesIt() {
        fun key(bytes: String) = SleepersKey.of(bytes.encodeToByteArray())
        // As it always was, and by its number where a program asked for keys that way, with what goes up again after it.
        for (bytes in listOf("\r", "\n", "\u001b[13u", "\u001b[13;1u", "\u001b[13;1:1u", "\u001b[13;129u", "\u001b[57414u", "\u001b[13u\u001b[13;1:3u"))
            assertEquals(bytes.drop(1), SleepersKey.Return, key(bytes))
        // With Shift or Alt, held down, letters, words with a Return after them, what is pasted, an arrow.
        for (bytes in listOf("\u001b[13;2u", "\u001b\r", "a", "go on\r", "\r\r", "\u001b[200~go on\u001b[201~", "\u001b[A", "\u001b[97u", "\u0003", ""))
            assertEquals(bytes, SleepersKey.Other, key(bytes))
        for (bytes in listOf("\u001b[13;1:3u", "\u001b[13;1:2u", "\u001b[97;1:3u")) assertEquals(bytes.drop(1), SleepersKey.LetGo, key(bytes))
    }
}
