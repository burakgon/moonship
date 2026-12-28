package com.bgnresearch.moonship

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import org.json.JSONArray
import org.json.JSONObject

/** Conversations to look at, made up: each as it is before it is opened, and what comes of it then. */
internal class ReadingScenes(private val ui: AndroidComposeTestRule<*, ComponentActivity>) {
    class Scene(val chat: (ComponentActivity) -> ToldChat = { ToldChat(it, version = "0.51.0") }, val begins: (ToldChat) -> Unit, val goesOn: (ToldChat) -> Unit = {})

    private var at = 0
    private fun item(id: String, kind: String, turn: String? = null) = JSONObject().put("id", id).put("kind", kind).put("at", ++at).putOpt("turn", turn)
    private fun said(id: String, text: String) = item(id, "user").put("text", text).put("state", "sent")
    private fun turn(id: String, end: String? = null) = item(id, "turn").put("began", 5).apply { if (end != null) put("ms", 84_000).put("end", end) }
    private fun words(id: String, turn: String, text: String) = item(id, "text", turn).put("text", text)
    private fun step(id: String, turn: String, verb: String, title: String, what: String) = item(id, "step", turn).put("verb", verb).put("title", title).put("what", what).put("state", "done")
    private val works = JSONObject().put("phase", "working").put("now", JSONObject().put("text", "Thinking").put("since", System.currentTimeMillis() - 4_000))

    /** Somebody writes [text] in it, and the chat has it a moment later. */
    private fun ToldChat.says(id: String, text: String) {
        ui.runOnUiThread { room.writing.say(text, now = true) }
        ui.waitForIdle()
        ui.runOnUiThread { tells(said(id, text), turn("t$id"), more = works) }
        ui.waitForIdle()
    }

    private fun ToldChat.before() = tells(said("u1", "Which tests of the timer are slow?"), turn("t1", "done"), step("s1", "t1", "run", "Ran", "cargo test timer"),
        words("w1", "t1", "Two of them:\n\n- `timer_sleeps` waits a whole second for a frame that never comes\n- `timer_wakes` starts three programs, one after the other\n\nBoth can be made to take no time at all."))

    /** Its last turn with all that was done in it, of which these are opened. */
    private fun ToldChat.opens(vararg steps: JSONObject, open: List<String> = steps.map { it.getString("id") }, then: String = "It has a clock of its own now, which the test moves by hand.") {
        tells(said("u2", "Then make the first one quick, and leave the other as it is."), turn("t2", "done"), *steps, words("w2", "t2", then))
        room.opened["t2"] = true
        for (id in open) room.opened[id] = true
    }

    private val change = """
        --- a/src/timer/sleep.rs
        +++ b/src/timer/sleep.rs
        @@ -98,6 +98,7 @@
         #[test]
         fn timer_sleeps() {
        -    let clock = Clock::system();
        -    thread::sleep(Duration::from_millis(1_000));
        +    let clock = Clock::by_hand();
        +    clock.goes_on(Duration::from_millis(1_000));
        +    // The frame it waits for never comes: what counts is that the timer asks for none of them, however long that is.
             assert!(clock.frames().is_empty());
         }
        @@ -212,2 +213,2 @@
         /// How often a clock is looked at.
        -const EVERY: u64 = 1_000;
        +const EVERY: u64 = 250;
    """.trimIndent()
    private fun edit(id: String, diff: String, add: Int, del: Int, what: String = "src/timer/sleep.rs") = step(id, "t2", "edit", "Edited", what).put("add", add).put("del", del).put("diff", diff)

    val all: Map<String, Scene> = linkedMapOf(
        "change" to Scene(begins = { it.before(); it.opens(edit("s2", change, 4, 3)) }),
        "changes" to Scene(begins = { chat ->
            chat.before()
            val far = "packages/desktop-window/src/components/conversation/feed/collapsed-sections/CollapsedSectionHeaderWithActions.tsx"
            chat.opens(edit("s2", "--- a/src/Ölçümler.kt\n+++ b/src/Ölçümler.kt\n@@ -7,2 +7,2 @@\n-val başlık = \"Eski\"\n+val başlık = \"Yeni ölçümler\"\n fun çiz() {}\n--- a/$far\n+++ /dev/null\n@@ -1 +0,0 @@\n-export {}\n",
                1, 2, what = "src/Ölçümler.kt, $far"),
                edit("s3", "--- a/$far\n+++ b/$far\n@@ -1204,2 +1204,2 @@\n-\treturn <Header title={t(\"sections.collapsed\")} actions={actions} onToggle={() => setOpen(!open)} />\n+\treturn <Header title={t(\"sections.collapsed.with_actions\")} actions={actions} onToggle={() => setOpen(open => !open)} />\n }\n", 1, 1, far)
                    .put("state", "failed").put("out", "String to replace not found in file."))
        }),
        "sent" to Scene(begins = { it.before() }, goesOn = { it.says("u2", "Then make the first one quick, and leave the other as it is.") }),
        "answered" to Scene(begins = { it.before() }, goesOn = { chat ->
            chat.says("u2", "Then make the first one quick, and leave the other as it is.")
            ui.runOnUiThread {
                chat.tells(step("s2", "tu2", "read", "Read", "src/timer.rs"), step("s3", "tu2", "edit", "Edited", "src/timer.rs"), words("w2", "tu2", "`timer_sleeps` has a clock of its own now, which the test moves by hand."), turn("tu2", "done"))
            }
        }),
        // Answers that show pages their agent drew.
        "page" to pages("How long do the tests take on each computer?", "The timer is the slowest part everywhere:\n\n${shows("time-7c1e", "Time of each test, by computer")}\n\nOn the oldest one it is **two thirds** of the whole.", DrawnPages.bars),
        "page-chart" to pages("How long do they take one after the other?", "The first one stands out:\n\n${shows("each-20bd", "Each test by itself")}\n\nThe others are close together.", DrawnPages.canvas),
        "page-table" to pages("And all of it in numbers?", "Every test of the timer, a press on a head sorts by it:\n\n${shows("runs-91aa", "All runs of the night")}\n\nNone of them failed twice.", DrawnPages.table),
        "page-mockup" to pages("What could the page of the week look like?", "Like this, for example:\n\n${shows("week-03fe", "The week in Hava Durumu")}\n\nThe button leads to the hours.", DrawnPages.mockup),
        "page-long" to pages("Show me every run.", "All sixty of them:\n\n${shows("night-77c0", "Every run of the night")}\n\nThat was all.", DrawnPages.long),
        "page-large" to pages("And all of it in numbers?", "Every test of the timer:\n\n${shows("runs-91aa", "All runs of the night")}", DrawnPages.table).let { chat -> Scene(chat.chat, chat.begins) {
            ui.runOnUiThread { it.fleet.open(PageLarge(it.room, ChatVisual("runs-91aa.html", "All runs of the night"))) }
        } },
        "page-asks" to pages("And all of it in numbers?", "Every test of the timer:\n\n${shows("runs-91aa", "All runs of the night")}\n\nNone of them failed twice.", DrawnPages.table, full = false),
        "page-gone" to pages("And all of it in numbers?", "Every test of the timer:\n\n${shows("runs-91aa", "All runs of the night")}\n\nNone of them failed twice.", null),
        "page-comes" to Scene({ drawing(it, DrawnPages.bars) }, begins = { chat ->
            chat.tells(said("u1", "How long do the tests take on each computer?"), turn("t1"), words("w1", "t1", "The timer is the slowest part everywhere:\n\n${shows("time-7c1e", "Time of each test, by computer")}\n\nOn the oldest").put("open", true), more = works)
        }, goesOn = { chat -> ui.runOnUiThread { chat.grows("w1", " one it is two thirds of the whole, and that is the one most of them run on at night") } }),
    )

    // Pages that answers show.

    private fun shows(name: String, title: String) = "::moonship-visual{file=\"$name.html\" title=\"$title\"}"

    /** A chat whose computer has [page] for every page it is asked for, or none. */
    private fun drawing(activity: ComponentActivity, page: String?) = ToldChat(activity, version = "0.51.0").apply {
        knows["visual"] = { if (page == null) JSONObject().put("visual", JSONObject().put("file", it.getString("file")).put("why", "gone")) else DrawnPages.told(it.getString("file"), page) }
    }

    private fun pages(asks: String, answer: String, page: String?, full: Boolean = true) = Scene({ drawing(it, page) }, begins = { chat ->
        val mode = JSONObject().put("id", "mode").put("name", "Permissions").put("value", if (full) "full" else "ask")
            .put("choices", JSONArray().put(JSONObject().put("id", "ask").put("name", "Ask").put("access", "ask")).put(JSONObject().put("id", "full").put("name", "Full Access").put("access", "full")))
        chat.tells(said("u1", asks), turn("t1", "done"), words("w1", "t1", answer), more = JSONObject().put("options", JSONArray().put(mode)))
    })
}
