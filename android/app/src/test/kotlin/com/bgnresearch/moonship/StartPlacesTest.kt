package com.bgnresearch.moonship

import java.util.Locale
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What new work is called, and what its places say. */
class StartPlacesTest {
    private val english = StartWords(NewTabTest.english, Locale.ENGLISH)
    private val turkish = StartWords(NewTabTest.turkish, Locale.forLanguageTag("tr"))

    @Test fun anAgentThatIsNotOnTheComputerIsNamedWithIt() {
        assertEquals("Codex is not on Mac mini", StartTells(NewTabTest.english, Locale.ENGLISH).lacks("Codex", "Mac mini"))
        val turkish = StartTells(NewTabTest.turkish, Locale.forLanguageTag("tr"))
        assertEquals("Codex Mac mini’de yok", turkish.lacks("Codex", "Mac mini"))
        assertEquals("Claude Code Studio’da yok", turkish.lacks("Claude Code", "Studio"))
    }

    /** As its computer names it (`names.rs`), whose examples these are. */
    @Test fun aNameFromATaskEndsBeforeItsLittleWords() {
        for ((task, name) in listOf(
            "Make the retry test wait for the server instead of sleeping" to "Make the retry test wait",
            "Add a retry budget to the uploader" to "Add a retry budget to the uploader",
            "Giriş sayfasındaki hatayı düzelt ve testleri bir de" to "Giriş sayfasındaki hatayı düzelt",
            "\n\n  Fix login\nsecond line" to "Fix login",
            "\r\nFix login\r\nsecond line" to "Fix login",
            "Refactor the scheduler so that it is able to" to "Refactor the scheduler so that it",
            "???" to "Task",
            "Ünlü harfleri büyük ve küçük yaz ile birlikte uzun" to "Ünlü harfleri büyük ve küçük yaz",
            "Fix the login" to "Fix the login",
            "Fix the login." to "Fix the login",
            "Why is the build slow?" to "Why is the build slow?",
            "Rename foo(bar) to baz" to "Rename foo(bar) to baz",
            "Write a function refuel(fuel, liters) in orbit/math.py that never goes over 100, with a test" to "Write a function refuel",
            "Fix the crash in the parser. It happens when a file is empty." to "Fix the crash in the parser",
            "Can you make it faster? The fans are loud." to "Can you make it faster?",
            "Support macOS e.g. Sonoma, then newer ones too please" to "Support macOS e.g. Sonoma",
            "Update to v1.2. Then run everything once more again" to "Update to v1.2. Then run everything",
            "Girişi düzelt. Boş parola kabul ediliyor." to "Girişi düzelt",
            "Bir dosyanın adını değiştirince açık sekme için uyarı ver" to "Bir dosyanın adını değiştirince açık",
            "Add tests:\n- one\n- two" to "Add tests",
            "..." to "Task",
            "(wip" to "(wip",
            // A wide letter has the room of two, and one word alone is cut where the room ends.
            "起動時に設定ファイルが読み込まれない問題を修正してください" to "起動時に設定ファイルが読み込まれない",
            "a".repeat(50) to "a".repeat(36),
            "Bring the new pictures to the list ⭐ of it" to "Bring the new pictures to the list",
            "Bring the new pictures to the list ♥ of it" to "Bring the new pictures to the list ♥",
        )) assertEquals(task, name, WorkName.of(task))
        // What is drawn as a picture is as wide as the computer takes it for, also where Android cannot tell which signs those are.
        for (sign in 0..0x1FFFF) if (Character.isEmojiPresentation(sign)) assertEquals(Integer.toHexString(sign), 2, WorkName.width(String(Character.toChars(sign))))
        assertEquals(listOf(1, 1, 1, 2, 2, 2), listOf("ğ", "→", "♥", "♥\uFE0F", "🇹🇷", "起").map(WorkName::width))
    }

    @Test fun onlyATakenNameGetsTheNextNumber() {
        assertEquals(listOf("Fix login", "Fix login 2", "Fix login 3"), WorkName.tries("Fix login", emptySet()).take(3))
        assertEquals("Fix login 3", WorkName.tries("Fix login", setOf("fix login", "fix login 2")).first())
        assertEquals("Workspace 1", WorkName.tries("  ", emptySet()).first())
        assertEquals("Workspace 2", WorkName.tries("  ", setOf("workspace 1")).first())
        // Past the first few further apart, for branches the list does not know of.
        val names = WorkName.tries("Fix login", setOf("fix login 3", "fix login 16"))
        assertEquals(listOf("", " 2", " 4", " 5", " 10", " 20", " 40"), names.take(7).map { it.drop(9) })
        assertEquals(20, names.toSet().size)
    }

    @Test fun aBranchIsNamedAsThePlaceItStartsFrom() {
        for ((name, said) in listOf("main" to "main’den", "master" to "master’den", "topic" to "topic’ten", "develop" to "develop’tan",
            "canary" to "canary’dan", "next" to "next’ten", "yayın" to "yayın’dan", "release/2" to "release/2’den", "gh-128" to "gh-128’den",
            "fix-3" to "fix-3’ten", "v6" to "v6’dan", "sprint-40" to "sprint-40’tan", "sprint-70" to "sprint-70’ten", "sprint-100" to "sprint-100’den",
            "fix-the-window" to "fix-the-window’dan")) assertEquals(said, BranchWords.from(name, turkish = true))
        assertEquals("main", BranchWords.from("main", turkish = false))
        assertEquals("topic’te", BranchWords.on("topic", turkish = true))
        assertEquals("canary’da", BranchWords.on("canary", turkish = true))
    }

    /** Computers, folders and files take the endings too, and a name that is not read as it is written takes those of how it is read. */
    @Test fun aNameTakesTheEndingOfHowItIsRead() {
        for ((name, on, to) in listOf(
            listOf("Studio", "Studio’da", "Studio’ya"), listOf("workbench", "workbench’te", "workbench’e"), listOf("laptop", "laptop’ta", "laptop’a"),
            listOf("Ada’s Mac", "Ada’s Mac’te", "Ada’s Mac’e"), listOf("iPhone", "iPhone’da", "iPhone’a"), listOf("iPad", "iPad’de", "iPad’e"),
            listOf("PC", "PC’de", "PC’ye"), listOf(".env", ".env’de", ".env’e"), listOf("notes", "notes’te", "notes’e"),
            listOf("orbit-2", "orbit-2’de", "orbit-2’ye"), listOf("orbit-6", "orbit-6’da", "orbit-6’ya"), listOf("orbit-3", "orbit-3’te", "orbit-3’e"),
            listOf("mac-40", "mac-40’ta", "mac-40’a"), listOf("mac-100", "mac-100’de", "mac-100’e"))) {
            assertEquals(listOf(on, to, on + "ki"), listOf(BranchWords.on(name, true), BranchWords.to(name, true), BranchWords.its(name, true)))
            assertEquals(List(3) { name }, listOf(BranchWords.on(name, false), BranchWords.to(name, false), BranchWords.its(name, false)))
        }
    }

    @Test fun eachPlaceSaysWhatHappensToTheFilesThere() {
        val long = "feature/rewrite-the-retry-loop-of-the-bridge"
        for ((head, changed, said) in listOf(
            Triple(Head.Branch("main"), 3, "On main, with your 3 uncommitted files" to "main’de, 3 değişen dosyanızla"),
            Triple(Head.Branch("main"), 1, "On main, with your 1 uncommitted file" to "main’de, 1 değişen dosyanızla"),
            Triple(Head.Branch("topic"), 0, "On topic, in your own files" to "topic’te, kendi dosyalarınızda"),
            // Not counted yet: nothing is said of it.
            Triple(Head.Branch("main"), null, "On main, in your own files" to "main’de, kendi dosyalarınızda"),
            Triple(Head.Commit("1f13b37c0"), 2, "On commit 1f13b37c0, with your 2 uncommitted files" to "1f13b37c0 commit’inde, 2 değişen dosyanızla"),
            Triple(null, null, "In your own files" to "Kendi dosyalarınızda"),
            Triple(Head.Branch(long), 12, "On feature/rewrit…of-the-bridge, with your 12 uncommitted files" to "feature/rewrit…of-the-bridge’de, 12 değişen dosyanızla"),
        )) {
            assertEquals(said.first, english.folder(head, changed))
            assertEquals(said.second, turkish.folder(head, changed))
        }
        assertEquals("From main, in a folder of its own", english.branch("main"))
        assertEquals("main’den, kendi klasöründe", turkish.branch("main"))
        assertEquals("Kendi klasöründe", turkish.branch(null))
        assertEquals("Named after your task, from main", english.unnamed("main"))
        assertEquals("Adını işinizden alır, main’den başlar", turkish.unnamed("main"))
        // Whole: the card cuts it where it has to, before the ending that says from where.
        assertEquals("from $long" to "", english.beside(long))
        assertEquals(long to "’den", turkish.beside(long))
        assertEquals("On ms/skip-idle-frames, in the folder it already has", english.work("ms/skip-idle-frames"))
        assertEquals("ms/skip-idle-frames’te, zaten olan klasöründe", turkish.work("ms/skip-idle-frames"))
        assertEquals("Zaten olan klasöründe", turkish.work(""))
        assertEquals("Works in ~/Notes itself. Without Git there are no branches.", english.alone("~/Notes", git = false, busy = null))
        assertEquals("~/Notes klasörünün kendisinde çalışır. Dal açmak için ilk commit’i yapın.", turkish.alone("~/Notes", git = true, busy = null))
        assertEquals("Codex is at work there now. Without Git there are no branches.", english.alone("~/Notes", git = false, busy = english.busy(listOf(Worker("Codex")))))
    }

    @Test fun whoIsAtWorkInAFolderIsNamedUpToTwo() {
        for ((there, said) in listOf(
            listOf(Worker("Claude Code")) to ("Claude Code is at work there now" to "Claude Code şu an orada çalışıyor"),
            listOf(Worker("Codex", true)) to ("Codex waits for you there" to "Codex orada sizi bekliyor"),
            listOf(Worker("Claude Code"), Worker("Codex", true)) to ("Claude Code and Codex are at work there now" to "Claude Code ve Codex şu an orada çalışıyor"),
            listOf(Worker("Pi", true), Worker("Codex", true)) to ("Pi and Codex wait for you there" to "Pi ve Codex orada sizi bekliyor"),
            listOf(Worker("Codex"), Worker("Codex")) to ("2 agents are at work there now" to "Şu an orada 2 ajan çalışıyor"),
            listOf(Worker("A", true), Worker("B", true), Worker("C", true)) to ("3 agents wait for you there" to "3 ajan orada sizi bekliyor"),
        )) {
            assertEquals(said.first, english.busy(there))
            assertEquals(said.second, turkish.busy(there))
        }
        assertNull(english.busy(emptyList()))
    }

    /** By the project's settings, else by those of all projects, else as it always was. */
    @Test fun aNewBranchIsNamedByTheComputersRule() {
        fun naming(settings: String) = BranchNaming.of(JSONObject(settings))
        assertEquals("ms/fix-login", BranchNaming().name("Fix login"))
        assertEquals("work/fix-login", naming("""{"branch":"work/{name}","all":{"branch":"{user}/{name}"},"defaults":{"branch":"ms/{name}"}}""").name("Fix login"))
        assertEquals("ada/fix-login", naming("""{"branch":null,"all":{"branch":"{user}/{name}"},"defaults":{"branch":"ms/{name}"},"user":"ada"}""").name("Fix login"))
        assertEquals("ms/fix-login", naming("""{"branch":null,"all":{},"defaults":{"branch":"ms/{name}"},"user":""}""").name("Fix login"))
        // No person is known there: only the computer can say it.
        assertNull(naming("""{"branch":"{user}/{name}"}""").name("Fix login"))
        // What names nothing is no pattern.
        assertEquals("ms/fix-login", naming("""{"branch":"all"}""").name("Fix login"))
    }

    @Test fun aPlaceIsKeptByItsWord() {
        for (place in listOf(StartPlace.Main, StartPlace.Folder, StartPlace.Row, StartPlace.From("release/2"))) assertEquals(place, StartPlace.of(place.kept))
        assertNull(StartPlace.of(null))
        assertNull(StartPlace.of("elsewhere"))
    }
}
