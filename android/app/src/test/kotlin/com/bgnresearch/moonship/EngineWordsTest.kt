package com.bgnresearch.moonship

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
        for ((english, turkish) in rows) {
            val places = english.split("%s").size - 1
            when (places) {
                0 -> assertEquals(english, turkish, words.say(english))
                1 -> {
                    // A place filled in with words of its own, even ones that look like the table's.
                    for (filled in listOf("cargo bench idle_frames", "src/render.rs", "İçerik.md")) {
                        assertEquals(english, turkish.replace("%s", filled), words.say(english.replace("%s", filled)))
                    }
                }
                else -> Unit // More than one place is not taken: it stays as it came.
            }
        }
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
        assertEquals("Terminali Göster", words.say("Show Terminal"))
        // A place filled in: a command that is being run.
        assertEquals("Çalıştırıyor: cargo bench idle_frames", words.say("Running cargo bench idle_frames"))
        assertEquals("Web’de arıyor: ghostty font", words.say("Searching the web ghostty font"))
    }

    @Test fun whyACardAsksIsSaidLineByLine() {
        assertEquals("Bir alt ajan için: Turing\nTo measure it\nArdından ağı kullanabilir.",
            words.lines("For a sub-agent: Turing\nTo measure it\nIt may then use the network."))
        assertEquals("Ardından şuraya yazabilir: /opt.", words.lines("It may then write in /opt."))
        assertEquals("e.com adresine erişilsin mi?", words.say("Allow access to e.com?"))
        assertEquals("cargo bench ile başlayan komutlara her zaman izin ver", words.say("Always allow commands that begin with cargo bench"))
    }

    @Test fun whatIsNotInTheTableStaysAsItCame() {
        for (text in listOf("", "Measure the frames a hidden pane draws", "cargo test render", "Allow github › create_pull_request ")) {
            assertEquals(text, words.say(text))
        }
    }
}
