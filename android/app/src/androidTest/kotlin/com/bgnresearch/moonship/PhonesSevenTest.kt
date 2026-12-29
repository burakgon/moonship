package com.bgnresearch.moonship

import android.content.pm.ShortcutManager
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.ListMark
import com.bgnresearch.moonship.bridge.ListMarks
import com.bgnresearch.moonship.bridge.ListRow
import com.bgnresearch.moonship.bridge.RowsSaid
import com.bgnresearch.moonship.kit.Plane
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

/** What stands under a finger in a conversation, its tab and its row since 0.53: menus, questions, keys, and what was put away. */
internal class PhonesSevenTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val stage by lazy { ChatStage(ui, "seven") }
    private fun item(json: String) = JSONObject(json)
    private val user = item("""{"id":"u","kind":"user","at":1,"text":"Look at the tides"}""")
    private val turn = item("""{"id":"t","kind":"turn","at":1.5,"began":1000,"end":"done","ms":40000}""")
    private fun answer(text: String, more: String = "") = item("""{"id":"a","kind":"text","turn":"t","at":3$more}""").put("text", text)
    /** The key that every window has: a menu takes it for itself. */
    private fun back() {
        InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        ui.waitForIdle()
    }
    private fun hold(tag: String) {
        stage.seen(tag)
        ui.onNodeWithTag(tag).performTouchInput { longClick() }
        ui.waitForIdle()
    }

    @Test fun aKeyIsOneThingAndNeverItsPlace() {
        stage.draw("queue", "steer", "stop", "draft", "secrets")
        stage.main {
            stage.chat.tells(item("""{"id":"u","kind":"user","at":1,"text":"Publish it with ⟦NPM_TOKEN⟧ now"}"""), turn, answer("It is out."), more = JSONObject().put("phase", "quiet"))
            stage.chat.drafts(item("""{"text":"And once more with ⟦NPM_TOKEN⟧ please","by":"window","secrets":[{"name":"NPM_TOKEN","tail":"35Mn"}]}"""))
        }
        ui.waitUntil("the draft is here", 5_000) { "NPM_TOKEN" in stage.room.draft }
        fun letters() = ui.onAllNodes(SemanticsMatcher("shows a place") { node -> node.config.getOrNull(SemanticsProperties.Text).orEmpty().any { "⟦" in it.text } }, useUnmergedTree = true).fetchSemanticsNodes().size
        assertEquals("no place is read as letters", 0, letters())
        stage.shows("key")
        stage.main { stage.room.writing.keys.asks = "NPM_TOKEN" }
        stage.seen("key-again")
        stage.shows("key-again")
        ui.onNodeWithTag("key-again-field").performTextInput("npm_made_up_for_a_test_77Xy")
        stage.tap("key-again-save")
        assertEquals("77Xy", stage.room.writing.keys.tails["NPM_TOKEN"])
        // One that is pasted never stands in the words, either.
        val token = "npm_" + "aBC3E5gH7jK9mN1pQ3sT5vW7xY9zA1cD3eF5"
        stage.main { stage.room.writing.insert(token) }
        assertTrue("its place: ${stage.room.draft}", "⟦NPM_TOKEN_2⟧" in stage.room.draft && token !in stage.room.draft)
        stage.shows("key-two", ChatStage.Look())
        stage.tap("chat-send")
        ui.waitUntil("it is sent", 5_000) { stage.chat.heard("send").isNotEmpty() }
        val sent = stage.chat.heard("send").single()
        assertEquals("""[{"name":"NPM_TOKEN","value":"npm_made_up_for_a_test_77Xy"},{"name":"NPM_TOKEN_2","value":"$token"}]""", sent.getJSONArray("secrets").toString())
        assertFalse("the words have only its place", "77Xy" in sent.getString("text"))
    }

    @Test fun aWorkflowIsAskedAboutAndAFolderChosen() {
        stage.draw("queue", "steer", "stop", "draft")
        val steps = stage.settings.chatSteps
        val flow = item("""{"id":"s1","kind":"step","turn":"t","at":2,"verb":"agent","state":"doing","began":${System.currentTimeMillis() - 65_000},"stop":true,"title":"Running a workflow","what":"Look at every tide",
            "agent":{"type":"workflow","flow":[{"name":"Read","had":3,"done":1,"failed":0,"members":[{"id":"m1","what":"Read the north","state":"done","ms":4000},{"id":"m2","what":"Read the south","state":"doing","began":1000}]}]}}""")
        val note = item("""{"id":"other-folder","kind":"note","of":"no-folder","at":2.5,"text":"The folder of this conversation is gone: /orbit/tides","actions":["continue"]}""")
        try {
            stage.main {
                stage.settings.chatSteps(Shows.EVERYTHING.steps)
                stage.chat.tells(user, item("""{"id":"t","kind":"turn","at":1.5,"began":1000}"""), flow, note, more = ChatStage.phase("working"))
                stage.room.opened["t"] = true
            }
            stage.tap("step-stop-s1")
            assertTrue("it is asked", stage.reads("Stop this workflow?"))
            assertTrue("and not stopped", stage.chat.heard("act").isEmpty())
            stage.shows("flow-stop")
            stage.tap("confirm-action")
            ui.waitUntil("it is stopped", 5_000) { stage.chat.heard("act").singleOrNull()?.getString("id") == "s1" }
            stage.shows("no-folder")
            stage.tap("note-folder")
            stage.seen("start-folder-filter")
            ui.onNodeWithTag("start-folder-filter").performTextInput("/orbit/work")
            stage.shows("folder", ChatStage.Look(), ChatStage.Look("dark", "tr", 360, 780))
            stage.tap("start-folder-choose")
            ui.waitUntil("it goes on there", 5_000) { stage.chat.heard("act").size == 2 }
            assertEquals("other-folder folder /orbit/work", stage.chat.heard("act").last().let { "${it.getString("id")} ${it.getString("action")} ${it.getString("folder")}" })
        } finally { stage.main { stage.settings.chatSteps(steps) } }
    }

    @Test fun aCommandHasTheColoursOfItsScriptAndItsPage() {
        stage.draw(follows = true)
        val steps = stage.settings.chatSteps
        fun run(id: String, at: String, what: String, out: String) = item("""{"id":"$id","kind":"step","turn":"t","at":$at,"verb":"run","state":"done","title":"Ran","exit":0}""").put("what", what).put("out", out)
        try {
            stage.main {
                stage.settings.chatSteps(Shows.EVERYTHING.steps)
                stage.chat.tells(user, turn, run("s1", "2", "python3 - <<'PY'\nimport json\n# The tides of a day\nfor tide in json.load(open(\"tides.json\")):\n    print(tide[\"at\"], 12.5)\nPY", "00:12 12.5"),
                    run("s2", "2.1", "moonship browser open http://localhost:5173", "4\nTides"), run("s3", "2.2", "moonship browser click 4 '#noon'", "done"), more = JSONObject().put("phase", "quiet"))
                for (id in listOf("t", "s1", "s2", "s3")) stage.room.opened[id] = true
            }
            stage.shows("script", *ChatStage.LOOKS.map { it.copy(high = 1200) }.toTypedArray())
            for (id in listOf("s2", "s3")) assertTrue(id, stage.there("step-page-$id"))
            assertFalse(stage.there("step-page-s1"))
        } finally { stage.main { stage.settings.chatSteps(steps) } }
    }

    @Test fun whatIsUnderAFingerInTheWords() {
        stage.draw("queue", "steer", "stop", "draft", follows = true)
        val plan = (1..24).joinToString("\n") { "$it. Read the tide of day $it and write it down in the table" }
        stage.main {
            stage.chat.tells(item("""{"id":"u","kind":"user","at":1,"text":"Write down the tide of today, and say when it is highest.","task":{"id":"k1","name":"Tides of the day"}}"""), turn,
                item("""{"id":"p","kind":"text","turn":"t","at":4,"plan":true}""").put("text", "# The table\n\n$plan"),
                item("""{"id":"u2","kind":"user","at":5,"text":"Where is it?"}"""), item("""{"id":"t2","kind":"turn","at":5.5,"began":1000,"end":"done","ms":4000}"""),
                item("""{"id":"a","kind":"text","turn":"t2","at":6}""").put("text", "[src/tides.rs](/orbit/src/tides.rs)"), more = JSONObject().put("phase", "quiet"))
            stage.room.writing.quote("Answer", "The tide is highest at noon.")
        }
        val list = ui.onNodeWithTag("chat-list")
        list.performScrollToNode(hasTestTag("scheduled-u"))
        stage.seen("plan-all-p")
        stage.shows("folds", *ChatStage.LOOKS)
        list.performScrollToNode(hasTestTag("scheduled-u"))
        stage.tap("scheduled-u")
        stage.seen("scheduled-words-u")
        list.performScrollToNode(hasTestTag("words-a"))
        ui.waitForIdle()
        ui.textWith("src/tides.rs").performTouchInput { longClick(ui.placeOf("src/tides.rs")) }
        stage.seen("link-open")
        stage.shows("link-menu")
        back()
        stage.main {}
        ui.onAllNodesWithTag("quote-Answer")[0].performClick()
        stage.tap("quote-remark")
        ui.onNodeWithTag("remark-field").performTextInput("At noon of which day?")
        stage.shows("remark")
        stage.tap("remark-send")
        ui.waitUntil("the remark is there", 5_000) { stage.room.writing.quotes.single().optString("remark") == "At noon of which day?" }
        stage.shows("remarked", ChatStage.Look())
    }

    @Test fun whatAnAgentStartsWithHasSwitches() {
        stage.draw("queue", "steer", "stop", "draft")
        fun switch(id: String, name: String, on: Boolean, about: String) = item("""{"id":"$id","name":"$name","value":"${if (on) "on" else "off"}","choices":[{"id":"on","name":"On","about":"$about"},{"id":"off","name":"Off"}]}""")
        val model = item("""{"id":"model","name":"Model","value":"m1","choices":[{"id":"m1","name":"Opus 5.6"},{"id":"m2","name":"Haiku 5.5"}]}""")
        stage.main { stage.chat.tells(user, turn, answer("Yes."), more = JSONObject().put("phase", "quiet").put("options", JSONArray().put(model).put(switch("fast", "Fast mode", true, "Answers come faster and count more."))
            .put(switch("thinking", "Thinking", true, "It thinks before it answers.")).put(switch("ultracode", "Ultracode", false, "Works with many sub-agents at once.")))) }
        stage.draws { CompositionLocalProvider(LocalFleet provides stage.chat.fleet) { Box(Modifier.fillMaxSize().background(Plane.ground)) { ChatStartsWith(stage.room) {} } } }
        stage.main { stage.chat.isThere() }
        stage.seen("chat-start-fast")
        stage.shows("switches")
        stage.tap("chat-start-ultracode")
        ui.waitUntil("it is asked for", 5_000) { stage.chat.heard("option").singleOrNull()?.let { it.getString("id") to it.getString("value") } == "ultracode" to "on" }
    }

    @Test fun theTabTheRowAndWhatWasPutAway() {
        stage.draw(follows = true)
        lateinit var list: ToldList
        lateinit var told: ToldComputer
        val until = System.currentTimeMillis() / 1000 + hours(3)
        stage.main {
            list = ToldList(ui.activity)
            told = list.computer("Studio") {
                project("orbit", ToldTab(1, "Tides of the day", wrote = minutes(4)), ToldTab(2, "A table by the week", wrote = hours(2), put = ListMark(ListMark.Put.Snoozed, until, 1, ListMark.Why.Person)),
                    ToldTab(3, "Moons", wrote = hours(3), put = ListMark(ListMark.Put.Done, 0, 1, ListMark.Why.Person)))
            }
            // As a computer of now tells its list.
            told.host.now("sidebar", told.host.sidebar.let { it.copy(list = it.list?.copy(says = RowsSaid())) })
            told.wire()
            told.host.now("selected", 1)
            list.fleet.show(told.host)
        }
        try {
            stage.draws { CompositionLocalProvider(LocalFleet provides list.fleet) { Column(Modifier.fillMaxSize().background(Plane.ground)) {
                SessionTop(WorkspaceState(list.fleet, told.host))
                PutAwayLine(told.host, 2, checkNotNull(told.host.putOf(2, 1)))
                PutAwayLine(told.host, 3, checkNotNull(told.host.putOf(3, 1)))
            } } }
            assertEquals("both say so", 2, ui.onAllNodesWithTag("chat-put-away").fetchSemanticsNodes().size)
            hold("workspace-tab-1")
            stage.seen("tab-pin")
            stage.shows("tab-menu")
            stage.tap("tab-snooze")
            stage.shows("tab-snooze", ChatStage.Look(), ChatStage.Look("light", "tr", 360, 780))
            back()
            stage.draws { CompositionLocalProvider(LocalFleet provides list.fleet) { Box(Modifier.fillMaxSize().background(Plane.ground)) { Home(list.fleet) } } }
            stage.main { list.fleet.leave() }
            stage.main { told.host.now("sidebar", told.host.sidebar.let { it.copy(list = it.list?.copy(says = RowsSaid())) }) }
            hold("agent-row-1")
            assertEquals("None true true", ui.runOnUiThread<String> { told.host.let { "${it.sessions[1]?.signal} ${it.board.able} ${it.board.marks?.says != null}" } })
            stage.seen("row-unread")
            stage.shows("row-menu", ChatStage.Look(), ChatStage.Look("dark", "tr", 360, 780))
            stage.tap("row-unread")
            ui.waitUntil("it is asked for: ${told.heard}", 5_000) { told.heard.any { "unread" in it || "unseen" in it } }
        } finally { stage.main { list.over() } }
    }

    /** What else is put away on its computer is no line of this chat: a message still goes to the top and rests there. */
    @Test fun aLineAtItsEndIsCountedOnlyWhereItStands() {
        stage.draw("queue", "steer", "stop", "draft")
        val terminal = stage.room.terminal
        fun put(vararg marks: Pair<Int, ListMark>) = stage.main { stage.chat.host.let { it.now("sidebar", it.sidebar.copy(list = ListMarks(marks = marks.associate { (id, mark) -> ListRow(terminal = id) to mark }))) } }
        val done = ListMark(ListMark.Put.Done, 0, 1, ListMark.Why.Person)
        put(99 to done)
        val long = (1..60).joinToString("\n\n") { "The tide of day $it is high at noon." }
        stage.main { stage.chat.tells(user, turn, answer(long), more = JSONObject().put("phase", "quiet")) }
        assertFalse(stage.there("chat-put-away"))
        stage.main { stage.room.write("And tomorrow?") }
        stage.tap("chat-send")
        ui.waitUntil("it is sent", 5_000) { stage.chat.heard("send").isNotEmpty() }
        val key = stage.chat.heard("send").single().getString("key")
        stage.main { stage.chat.tells(item("""{"id":"u9","kind":"user","at":9,"text":"And tomorrow?","key":"$key"}"""), item("""{"id":"t9","kind":"turn","at":9.5,"began":${System.currentTimeMillis()}}"""),
            item("""{"id":"a9","kind":"text","turn":"t9","at":10,"text":"At one."}"""), more = ChatStage.phase("working")) }
        ui.mainClock.advanceTimeBy(2_000)
        ui.waitForIdle()
        assertTrue("the message is in sight", stage.reads("And tomorrow?"))
        put(terminal to done)
        stage.seen("chat-put-away")
        ui.waitForIdle()
        stage.shows("put-away")
    }

    @Test fun theIconNamesTheLastThreeAndNoneOfALockedApp() {
        stage.draw(follows = true)
        lateinit var list: ToldList
        stage.main {
            list = ToldList(ui.activity)
            list.computer("Studio") { project("orbit", *(1..5).map { ToldTab(it, "Tide $it", wrote = minutes(it)) }.toTypedArray()) }
                .let { told -> told.host.now("sidebar", told.host.sidebar.copy(chats = (1..5).associateWith { "c$it" })) }
        }
        val manager = ui.activity.getSystemService(ShortcutManager::class.java)
        val locked = list.fleet.settings.locked
        fun named(locks: Boolean): List<String> {
            stage.main {
                list.fleet.settings.toggle("lock", locks)
                list.fleet.tellsIcon(ui.activity)
            }
            return manager.dynamicShortcuts.sortedBy { it.rank }.map { it.shortLabel.toString() }
        }
        try {
            assertEquals(listOf("New Work", "Tide 1", "Tide 2", "Tide 3"), named(locks = false))
            assertEquals(listOf("New Work"), named(locks = true))
        } finally { stage.main { list.fleet.settings.toggle("lock", locked); list.over(); manager.removeAllDynamicShortcuts() } }
    }

    @Test fun aSideQuestionStandsOverTheField() {
        stage.draw("queue", "steer", "stop", "draft", "kin", follows = true)
        stage.chat.knows["kin"] = { JSONObject().put("came", JSONArray().put(item("""{"chat":"c2","as":"side","agent":"claude","name":"Side: Why is noon the highest?","terminal":77,"when":2}"""))
            .put(item("""{"chat":"c3","as":"side","agent":"claude","name":"Side: Which moon","terminal":78,"when":3}"""))) }
        stage.main {
            for (id in listOf(77, 78)) stage.chat.host.sessions[id] = Session(stage.chat.host, id)
            stage.chat.tells(user, turn, answer("At noon."), more = JSONObject().put("phase", "quiet").put("came", item("""{"side":2,"fork":0,"rev":4}""")))
        }
        stage.seen("side-77")
        stage.shows("sides")
    }
}
