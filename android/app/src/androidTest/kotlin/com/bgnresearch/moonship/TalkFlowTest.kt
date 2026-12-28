package com.bgnresearch.moonship

import android.Manifest
import android.os.Build
import android.speech.RecognizerIntent
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.Endpoint
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

/** Talking into a chat's field as a person sees it, heard by one who hears what a test tells it. */
internal class TalkFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "talk") }
    private val ear = ToldEar()
    private val words get() = stage.room.writing.draft

    private class ToldEar : Ear {
        private var tell: (Heard) -> Unit = {}
        var language = ""
        var finished = 0
        var cancelled = 0
        override fun listen(language: String, names: List<String>, tell: (Heard) -> Unit): Hearing {
            this.language = language
            this.tell = tell
            return object : Hearing {
                override fun finish() { finished++ }
                override fun cancel() { cancelled++ }
            }
        }
        fun hears(vararg heard: Heard) = heard.forEach { tell(it) }
        fun hears(settled: String, open: String = "") = tell(Heard.Words(settled, open))
        /** Somebody speaks, now louder and now lower. */
        fun loud() = repeat(TalkBars.MOST) { at ->
            tell(Heard.Level((.25f + .6f * kotlin.math.abs(kotlin.math.sin(at * .7)) * kotlin.math.abs(kotlin.math.sin(at * .19))).toFloat()))
            Thread.sleep(52)
        }
    }

    private fun listens(language: String = "en-US") {
        stage.main { stage.room.talk.start(ear, language) }
        stage.main { ear.hears(Heard.Began) }
    }

    @Test fun wordsStandInTheFieldAsTheyAreSaidAndGoWithSend() {
        stage.draw("queue", "steer", "stop", "draft", "move", follows = true)
        assumeTrue("nobody hears on this phone", stage.there("talk"))
        stage.shows("rests")
        listens()
        stage.seen("talk-strip")
        stage.main { ear.loud() }
        stage.shows("begins", *ChatStage.LOOKS, ChatStage.WIDE)
        stage.main { ear.hears("Take the parser apart, um, and give each part", "a test of its own") }
        assertEquals("Take the parser apart, and give each part a test of its own", words)
        assertFalse("the microphone at rest has gone", stage.there("talk"))
        stage.shows("listens", *ChatStage.LOOKS, ChatStage.WIDE, ChatStage.SIDEWAYS)
        stage.tap("chat-send")
        assertEquals("it waits for the last words", 1, ear.finished)
        assertTrue(stage.chat.heard("send").isEmpty())
        // One look: the last words are waited for some seconds, and no longer.
        stage.shows("ends", ChatStage.Look())
        stage.main { ear.hears("Take the parser apart, and give each part a test of its own. Then run them all."); ear.hears(Heard.Ended) }
        ui.waitUntil("it is sent", 5_000) { stage.chat.heard("send").isNotEmpty() }
        assertEquals("Take the parser apart, and give each part a test of its own. Then run them all.", stage.chat.heard("send").single().getString("text"))
        stage.seen("talk-strip", there = false)
    }

    @Test fun whatWasSaidIsTakenBackAndBroughtAgain() {
        stage.draw("queue", "steer", "stop", "draft", "move")
        assumeTrue(stage.there("talk"))
        stage.main { stage.room.type("Look at feed.rs") }
        listens("tr-TR")
        assertEquals("tr-TR", ear.language)
        stage.main { ear.hears("ve ııı satır sonlarını düzelt") }
        assertEquals("Look at feed.rs ve satır sonlarını düzelt", words)
        stage.tap("talk-cancel")
        assertEquals("what was there before stays", "Look at feed.rs", words)
        assertEquals(1, ear.cancelled)
        stage.seen("talk-note")
        stage.shows("dropped")
        stage.tap("talk-undo")
        assertEquals("Look at feed.rs ve satır sonlarını düzelt", words)
        stage.seen("talk-note", there = false)
        // The microphone itself stops it, and the words stay.
        listens()
        stage.main { ear.hears("and the tabs") }
        stage.tap("talk-stop")
        stage.main { ear.hears(Heard.Ended) }
        assertTrue(words.endsWith("düzelt and the tabs"))
        assertTrue(stage.chat.heard("send").isEmpty())
    }

    @Test fun whyItStoppedIsSaidOverTheField() {
        stage.draw("queue", "steer", "stop", "draft", "move", follows = true)
        assumeTrue(stage.there("talk"))
        listens()
        stage.main { ear.hears("Take the parser"); ear.hears(Heard.Failed(TalkTrouble.Away)) }
        assertEquals("nothing of it is lost", "Take the parser", words)
        assertTrue(stage.reads("was not reached"))
        stage.shows("away")
        stage.main { stage.room.talk.note = TalkNote.Trouble(TalkTrouble.Refused) }
        stage.seen("talk-settings")
        stage.shows("refused")
    }

    @Test fun theMicrophoneLeavesItsRoomToTheWords() {
        stage.draw("queue", "steer", "stop", "draft", "move")
        assumeTrue(stage.there("talk"))
        fun shown() = ui.onAllNodesWithTag("talk").fetchSemanticsNodes().any { it.layoutInfo.isPlaced }
        assertTrue(shown())
        stage.main { stage.room.type("Look at feed.rs") }
        assertTrue("one line has room for all of it", shown())
        stage.main { stage.room.type("Look at all of parser.rs and more") }
        assertFalse("it would cost the words a line", shown())
        stage.tap("chat-add")
        stage.seen("chat-talk")
        stage.shows("in-add", ChatStage.Look())
    }

    /** The names of one's projects help the phone itself to write them. Nobody said them to the service that hears for all apps. */
    @Test fun aServiceIsToldNoNames() {
        val names = listOf("orbit", "hava-durumu")
        fun told(own: Boolean) = PhoneHearing.intent("tr-TR", names, own).getStringArrayListExtra(RecognizerIntent.EXTRA_BIASING_STRINGS)
        if (Build.VERSION.SDK_INT >= 33) assertEquals(names, told(own = true))
        assertNull(told(own = false))
    }

    /** What hears on the phone may take a while to say what it hears. */
    @Test fun nobodyIsListenedToWhoHasLeftMeanwhile() {
        stage.draw("queue", "steer", "stop", "draft", "move")
        val app = ui.activity.applicationContext
        assumeTrue("nobody hears on this phone", PhoneHearing.service(app) != null)
        InstrumentationRegistry.getInstrumentation().uiAutomation.grantRuntimePermission(app.packageName, Manifest.permission.RECORD_AUDIO)
        stage.settings.talk(ear = Ears.SERVICE)
        val talk = stage.room.talk
        val talker = Talker(talk, app, stage.settings, emptyList(), CoroutineScope(Dispatchers.Main.immediate)) { emptyList() }
        talker.front = { false }
        stage.main { talker.press() }
        assertFalse(talk.busy)
        talker.front = { true }
        stage.main { talker.press() }
        assertTrue(talk.busy)
        stage.main { talk.drop() }
        stage.settings.talk(ear = "")
    }

    @Test fun aLongPressOnTheMicrophoneAsksWhoHears() {
        stage.draw("queue", "steer", "stop", "draft", "move")
        assumeTrue(stage.there("talk"))
        val computers = stage.chat.fleet.saved
        val workbench = Computer(ui.activity.application as MoonshipApp, Profile("workbench", Endpoint("192.0.2.2", "guest"), automatic = false)) { null }
        stage.main { computers += workbench }
        ui.onNodeWithTag("talk").performTouchInput { longClick() }
        stage.seen("heard-by")
        Thread.sleep(1_500)
        ui.waitForIdle()
        for (look in ChatStage.LOOKS) stage.shows("heard-by", look)
        // A computer is there to be chosen once it says that it has a model to hear with.
        assertTrue(stage.reads("Not connected."))
        ui.onNodeWithTag("ear-${workbench.id}").assertIsNotEnabled()
        stage.main { computers -= workbench }
    }
}
