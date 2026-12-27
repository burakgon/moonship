package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.Looper
import android.util.Log
import android.view.WindowInsets
import android.view.inspector.WindowInspector
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasClickAction
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.Directory
import com.bgnresearch.moonship.bridge.RemoteFile
import com.bgnresearch.moonship.kit.Look
import java.io.File
import kotlin.concurrent.thread
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** The page of new work as it looks, in the whole app on a device of whatever size, with computers that are told what they have ([ToldStart]): each of the three ways to begin, with and
 * without words, what is in the way of each, a repository from its address until it is there or did not come, and what opens over the page. It holds what is true of all of them: what can
 * be pressed is large enough for a finger and inside the window, and no line ends in a word. `look=dark-tr-2.0` names the look, `pages=new,none` the pages, and `capture=yes` leaves a
 * picture of each. */
internal class StartGalleryTest : StartStage((InstrumentationRegistry.getArguments().getString("look") ?: "light-en-1.0").split('-').let { (theme, language, text) -> Look(theme, language, text) }) {
    private val asked = InstrumentationRegistry.getArguments()
    private val wrong = mutableListOf<String>()
    private val pages: Map<String, () -> Unit> = linkedMapOf(
        "project" to { usual(); begin(); wait("its branches") { page.branches?.naming != null } },
        "project-words" to { usual(); begin(); words() },
        "project-branch" to { usual(); begin(); press("new-workspace-branch"); words() },
        "agents" to { usual(); begin(); press("new-workspace-agent") },
        "computers" to { usual(); begin(); press("new-workspace-computer") },
        "new" to { usual(); begin(StartKind.New) },
        "new-named" to { usual(); begin(StartKind.New); type("new-workspace-project-name", if (turkish) "Çeviri Aracı" else "Tide Table") },
        "new-words" to { usual(); begin(StartKind.New); type("new-workspace-project-name", if (turkish) "Çeviri Aracı" else "Tide Table"); words() },
        "new-taken" to { usual(); begin(StartKind.New); type("new-workspace-project-name", "orbit"); words() },
        "new-elsewhere" to { usual(); begin(StartKind.New); type("new-workspace-project-name", "lantern") },
        "new-address" to { usual(); begin(StartKind.New); type("new-workspace-project-name", "https://github.com/charmbracelet/gum") },
        "none" to { usual(); begin(StartKind.None); words() },
        "none-folder" to { usual(); begin(StartKind.None); main { page.loose("/home/ada/Downloads") } },
        "repository" to { usual(); begin(); repository("https://github.com/charmbracelet/gum"); told() },
        "repository-words" to { usual(); begin(); repository("https://github.com/charmbracelet/gum/pull/812"); told(); words() },
        "moves" to { usual().let { (_, bench) -> begin(); main { page.computer(page.view.computers().first { it.id == bench.host.id }) }; told(); wait("what stays") { fleet.finds.left(fleet.saved[0].id, "/home/ada/Developer/orbit") != null } } },
        "cloning" to { usual(); begin(); repository("https://github.com/charmbracelet/gum"); told(); press("start-workspace"); wait("how far it is") { page.view.says.percent != null } },
        "failed" to {
            usual().let { (studio) ->
                begin(); repository("https://github.com/charmbracelet/gum"); told(); press("start-workspace")
                wait("its row") { page.view.coming != null }
                main { studio.arrives("github.com did not answer.", "fatal: unable to access 'https://github.com/charmbracelet/gum/': Could not resolve host: github.com") }
                wait("its page") { (page.draft.aim as? StartAim.Repository)?.failed?.isNotEmpty() == true }
            }
        },
        "refused" to {
            main { told.usual().first().looks["github.com/ada/secret"] = JSONObject().put("state", "refused").put("why", "Repository not found.").put("signIn", "github") }
            begin(); repository("https://github.com/ada/secret"); told()
        },
        "away" to { usual(); begin(); main { page.pick(StartThing.Project(fleet.saved[2].id, "/home/ada/Developer/harbor")) } },
        "older" to { usual().let { (studio) -> main { studio.begins = false; studio.tells() }; main { fleet.newWork() }; main { page.kind(StartKind.New) }; type("new-workspace-project-name", "Tide Table") } },
        "gone" to { main { told.site("Studio") { project("orbit", gone = true) } }; begin() },
        "lost" to {
            main { val studio = told.site("Studio") { project("orbit", origin = "", tabs = arrayOf("Keep the list still")) }; told.site("workbench") { project("lantern") }; told.front(studio) }
            begin(); main { page.computer(page.view.computers().last()) }
        },
        "first-found" to { main { told.site("Studio") { folder("kiln"); folder("heart", days = 9); folder("clips", git = false, days = 20) } }; begin() },
        "first" to { main { told.site("Studio") { usualThere = false } }; begin() },
        "one" to { main { val studio = told.site("Studio") { project("orbit", tabs = arrayOf("Keep the list still")); project("notes", git = false) }; told.front(studio) }; begin() },
        "long" to {
            main {
                val long = "a-library-that-reads-every-station-of-the-northern-sea"
                val studio = told.site("Ada’s MacBook Pro in the Office", "/Users/ada-of-the-northern-sea") { project(long, tabs = arrayOf("Read the stations again once an hour, and once a day those that did not answer")) }
                told.site("orbit-render-node-eu-west-1") { project("tide") }
                told.front(studio)
            }
            begin(); words()
        },
        "list" to { usual(); begin(); press("new-workspace-name") },
        "list-rest" to { usual(); begin(); press("new-workspace-name"); main { WindowInspector.getGlobalWindowViews().last { it.hasWindowFocus() }.windowInsetsController?.hide(WindowInsets.Type.ime()) }; ui.waitUntil(5_000) { !ui.runOnUiThread<Boolean> { WindowInspector.getGlobalWindowViews().last { it.hasWindowFocus() }.rootWindowInsets.isVisible(WindowInsets.Type.ime()) } } },
        "list-typed" to { usual(); begin(); press("new-workspace-name"); type("start-find", "k") },
        "list-nothing" to { usual(); begin(); press("new-workspace-name"); type("start-find", "yepyeni") },
        "list-clone" to { usual(); begin(); main { fleet.open(StartSheet(page, StartSheet.Place.List(StartIn.Clone))) } },
        "list-address" to { usual(); begin(); press("new-workspace-name"); type("start-find", "github.com/charmbracelet/gum") },
        "list-which" to { usual(); begin(); main { fleet.open(StartSheet(page, StartSheet.Place.List(StartIn.Which))) } },
        "folders" to {
            usual(); begin()
            main {
                val sheet = StartSheet(page, StartSheet.Place.Folders(fleet.saved[0].id, StartUse.Open))
                fun folder(name: String) = RemoteFile.folder("/home/ada/Developer/$name")
                runBlocking { sheet.here.folders!!.read("/home/ada/Developer") { Directory(it, listOf("atlas", "clips", "ferry", "heart", "kiln", "notes", "orbit", "old things").map(::folder)) } }
                fleet.open(sheet)
            }
        },
        "turn-made" to { turn("photo-names", made = listOf("photo-names")) },
        "turn-new" to { turn(loose = listOf("rename_photos.py")); type("new-workspace-project-name", if (turkish) "Fotoğraf Adları" else "Photo Names") },
        "turn-talk" to { turn() },
        "turn-several" to { turn(made = listOf("gallery", "scratch", "photo-names")); press("new-workspace-name") },
        "turn-ends" to { turn("photo-names", made = listOf("photo-names"), program = "agy") { put("ends", JSONArray(listOf("npm run dev", "cargo watch"))) } },
        "turn-unsent" to { turn("photo-names", made = listOf("photo-names")) { put("prompt", "and the videos") } },
        "turn-neither" to { turn(made = listOf("photo-names")) { put("now", "") } },
        "turn-waits" to { turn("photo-names", made = listOf("photo-names")) { put("can", false).put("waits", "Its agent is at work") } },
        "turn-project" to { turn("photo-names", made = listOf("photo-names")); main { into.kind(StartKind.Project) } },
        "turn-orbit" to { turn(); main { into.pick(StartThing.Project(fleet.saved[0].id, "/home/ada/Developer/orbit")) }; wait("its branches") { into.branches != null } },
        "turn-terminal-made" to { talked(made = listOf("photo-names")) },
        "turn-terminal-menu" to { talked(made = listOf("photo-names")); if (shown("session-turned")) press("session-turned") },
        "turn-terminal-moved" to { talked(made = listOf("photo-names"), loose = listOf("rename_photos.py"), goes = true); if (shown("session-turned")) press("session-turned") },
        "turn-list" to { turn(); main { into.kind(StartKind.Project) }; press("new-workspace-name") },
        "path" to { usual(); begin(StartKind.New); type("new-workspace-project-name", "Tide Table"); press("new-workspace-path") },
    )

    @Test fun everyStateInThisLook() {
        opens()
        for ((name, goes) in pages) {
            if (asked.getString("pages")?.split(',')?.let { name in it } == false) continue
            anew()
            val stuck = watch(name)
            try {
                goes()
                ui.waitForIdle()
                Thread.sleep(400)
                hold(name)
            } catch (error: Throwable) {
                wrong += "$name: ${error.message?.lineSequence()?.first()?.take(300)}"
            } finally {
                stuck.interrupt()
            }
            shot(name)
        }
        assertEquals("", wrong.joinToString("\n"))
    }

    /** One that never comes to rest says where it goes round, and what changes meanwhile. */
    private fun watch(name: String) = thread(isDaemon = true) {
        try {
            Thread.sleep(30_000)
            Log.e("StartGallery", "$name does not rest:\n" + Looper.getMainLooper().thread.stackTrace.take(90).joinToString("\n"))
            var left = 40
            val changes = Snapshot.registerApplyObserver { all, _ -> if (left-- > 0) Log.e("StartGallery", "changed: " + all.joinToString().take(600)) }
            // Of a thousand moments: how many of them it lays out in, and what of the app that is.
            val seen = HashMap<String, Int>()
            repeat(1_000) {
                val stack = Looper.getMainLooper().thread.stackTrace.map { it.toString() }
                val own = stack.filter { "moonship" in it && "androidTest" !in it }.joinToString(" < ") { it.removePrefix("com.bgnresearch.moonship.") }
                val at = (if (stack.any { "measureAndLayout" in it }) "lays out: " else if (stack.any { "performRecompose" in it || "recompose" in it }) "composes: " else "else: ") + own
                seen[at] = (seen[at] ?: 0) + 1
                Thread.sleep(1)
            }
            changes.dispose()
            for ((at, count) in seen.entries.sortedByDescending { it.value }.take(24)) Log.e("StartGallery", "$count times $at")
        } catch (_: InterruptedException) {}
    }

    private val SemanticsNode.place get() = Rect(positionInRoot, Size(size.width.toFloat(), size.height.toFloat()))
    private val SemanticsNode.tag get() = config.getOrNull(SemanticsProperties.TestTag)

    private fun hold(name: String) {
        val dp = ui.density.density
        for (node in ui.onAllNodes(hasClickAction()).fetchSemanticsNodes()) {
            val tag = node.tag ?: continue
            if (tag in WIDE) continue
            val touch = node.touchBoundsInRoot
            // Out of sight in what scrolls.
            if (touch.isEmpty || node.boundsInRoot.let { it.height < node.size.height - 1 || it.width < node.size.width - 1 }) continue
            if (touch.height < 47.5f * dp || touch.width < 43.5f * dp) wrong += "$name: $tag is too small for a finger, ${touch.size / dp}"
        }
        for (tag in listOf("new-workspace-page", "into-project-page", "start")) if (shown(tag)) for (words in ui.brokenIn(tag)) wrong += "$name: “$words” ends a line in a word"
        if (name != "long" && look.text == "1.0") for (tag in listOf("new-workspace-page", "into-project-page", "start")) if (shown(tag)) for (words in ui.cutIn(tag)) if (words.none { it in "/\\" }) wrong += "$name: “$words” is cut"
    }

    /** Fields, which are as wide as what is written in them. */
    private val WIDE = setOf("new-workspace-task", "new-workspace-project-name", "start-find", "start-path", "start-folder-filter")

    private fun shot(name: String) {
        if (asked.getString("capture") != "yes") return
        val image = ui.picture()
        File(ui.activity.cacheDir, "test-start-$look-$name.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        image.recycle()
    }
}
