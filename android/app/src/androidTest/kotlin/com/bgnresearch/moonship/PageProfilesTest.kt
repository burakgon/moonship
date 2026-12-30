package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.BrowserAgents
import com.bgnresearch.moonship.bridge.BrowserProfile
import com.bgnresearch.moonship.bridge.BrowserProfiles
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.kit.Look
import com.bgnresearch.moonship.kit.LookRule
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

/** A computer that is made up, whose browser has two profiles of the person's own: Work, which Claude Code alone may use and which the project in front opens its pages in, and Shop. */
private fun ToldList.withProfiles() = computer("MacBook Pro") {
    profiles = listOf(AgentProfile("claude", "claude"), AgentProfile("claude@work", "claude", "Claude Code · Work", "Work"), AgentProfile("codex", "codex"), AgentProfile("pi", "pi"))
    browser = ToldProfiles(BrowserProfile(WORK, "Work", 0, BrowserAgents(false, listOf("claude", "claude@work"))), BrowserProfile(SHOP, "Shop", 2), projects = mapOf("/code/orbit" to WORK))
    project("orbit", ToldTab(1, "Fix the login"))
    project("atlas", ToldTab(2, "Read the map"))
}.apply {
    wire()
    host.now("selected", 1)
}

private const val WORK = "p0000000a"
private const val SHOP = "p0000000b"

/** The profiles of a computer's browser from a press on them to what is there then: at the head of an address, and on the pages that say who may use them. */
internal class PageProfilesFlowTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val told by lazy { ToldList(ui.activity) }
    private val fleet get() = told.fleet
    private val mac by lazy { main { told.withProfiles() } }
    private val book get() = checkNotNull(mac.browser)

    private fun <T> main(block: () -> T): T = ui.runOnUiThread(block)
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun wait(tag: String) = try { ui.waitUntil("$tag is there", 15_000) { there(tag) } } catch (late: Throwable) {
        throw AssertionError("$tag is not there: " + main { mac.host.run { "$phase, asked ${mac.heard}, it has ${pageProfiles.list?.profiles?.map { it.name }}" } }, late)
    }
    private fun tap(tag: String) { wait(tag); ui.onNodeWithTag(tag).performClick() }
    /** Something further down the page. */
    private fun down(tag: String) { ui.onNodeWithTag("page-profile-list").performScrollToNode(hasTestTag(tag)) }
    private fun heard(words: String) = ui.waitUntil("it hears “$words”, of ${mac.heard}", 15_000) { mac.heard.lastOrNull { it != "browser list" && it.startsWith("browser") } == "browser $words" }

    private fun show(page: Panel) {
        main { fleet.open(page) }
        ui.setContent { MoonTheme(Preferences(ui.activity)) { CompositionLocalProvider(LocalFleet provides fleet) {
            Box(Modifier.fillMaxSize().background(Plane.ground).safeDrawingPadding()) { fleet.panel?.let { key(it) { PageScreen(fleet, it) } } }
        } } }
    }

    @After fun over() = main {
        while (fleet.panel != null) fleet.back()
        for (host in fleet.saved) PageStore.clear(host.app, host.id)
        told.over()
    }

    @Test fun aPressAtTheAddressHasThePageInAnotherProfile() {
        val page = main { BrowserPage(mac.host, WebBrowser(mac.host) { throw LinkException(Failure.Offline) }) }
        show(page)
        // The next page of this project comes in the project's.
        wait("browser-profile")
        assertEquals(WORK, main { page.profile })
        tap("browser-profile")
        tap("browser-profile-$SHOP")
        assertEquals(SHOP, main { page.profile })
        main { page.visit("http://localhost:5173/") }
        assertEquals(listOf(SHOP), main { page.browser.tabs.map { it.profile } })
        // What stands there is in another one at a press, and at one more the project's pages all are.
        tap("browser-profile")
        tap("browser-profile-${BrowserProfiles.SECRET}")
        assertEquals(listOf(BrowserProfiles.SECRET), main { page.browser.tabs.map { it.profile } })
        tap("browser-profile")
        wait("browser-profile-agents")
        assertFalse("Private is no project's", there("browser-profile-project"))
        tap("browser-profile-$SHOP")
        tap("browser-profile")
        tap("browser-profile-project")
        heard("project /code/orbit $SHOP")
        ui.waitUntil("the project's is Shop", 15_000) { main { mac.host.pageProfile } == SHOP }
        // One that is made here has the page at once.
        tap("browser-profile")
        tap("browser-profile-new")
        wait("page-profile-new-field")
        ui.onNodeWithTag("page-profile-new-field").performTextReplacement("Bank")
        ui.pressOnceSettled("page-profile-new-save")
        heard("add Bank")
        ui.waitUntil("the page is in it", 15_000) { main { page.browser.tabs.single().profile } == book.list.profiles.last().id }
        // Its menu leads to who may use it.
        tap("browser-profile")
        tap("browser-profile-agents")
        wait("page-profile-name")
        assertEquals(book.list.profiles.last().id, main { (fleet.panel as PageProfilePage).id })
        main { page.browser.close() }
    }

    @Test fun whoMayUseAProfileIsSetOnItsPage() {
        show(main { PageProfilesPage(mac.host) })
        for (id in listOf(BrowserProfiles.STANDARD, WORK, SHOP, BrowserProfiles.SECRET)) wait("page-profile-$id")
        // A name that is taken is not given twice, and the computer's own words say so.
        tap("page-profile-add")
        wait("page-profile-new-field")
        ui.onNodeWithTag("page-profile-new-field").performTextReplacement("Work")
        ui.pressOnceSettled("page-profile-new-save")
        ui.waitUntil("it says why", 15_000) { main { fleet.notices.shown?.tag } == "page-profile-refused" }
        assertEquals("A profile is called Work already.", main { fleet.notices.shown?.words })
        tap("page-profile-$SHOP")
        wait("page-profile-agent-codex")
        ui.onNodeWithTag("page-profile-agent-codex").assertIsOn().performClick()
        heard("agents $SHOP but codex")
        ui.waitUntil("it is off", 15_000) { main { mac.host.pageProfiles.list?.get(SHOP)?.agents?.has("codex") } == false }
        ui.onNodeWithTag("page-profile-agent-codex").assertIsOff()
        // The ones there are stay as they are where those that come later are kept out.
        down("page-profile-later")
        tap("page-profile-later")
        heard("agents $SHOP only claude claude@work pi")
        down("page-profile-opens")
        tap("page-profile-opens")
        tap("page-profile-opens-pi")
        heard("opens pi $SHOP")
        down("page-profile-new-pages")
        tap("page-profile-new-pages")
        heard("new-pages $SHOP")
        down("page-profile-delete")
        tap("page-profile-delete")
        wait("page-profile-delete-now")
        ui.pressOnceSettled("page-profile-delete-now")
        heard("remove $SHOP")
        ui.waitUntil("its page goes", 15_000) { main { fleet.panel is PageProfilesPage } }
        ui.waitUntil("its row goes", 15_000) { !there("page-profile-$SHOP") }
        assertTrue(there("page-profile-$WORK"))
    }

    @Test fun aMoonshipOfBeforeThemShowsTheBrowserAsItWas() {
        mac.browser = null
        val page = main { BrowserPage(mac.host, WebBrowser(mac.host) { throw LinkException(Failure.Offline) }) }
        show(page)
        wait("web-address")
        ui.waitUntil("it was asked", 15_000) { "browser list" in mac.heard }
        ui.waitForIdle()
        assertFalse(there("browser-profile"))
        assertEquals(BrowserProfiles.STANDARD, main { page.profile })
        main { fleet.open(PageProfilesPage(mac.host)) }
        wait("page-profiles-none")
    }
}

/** The same places as they are drawn, in the language and the size of words that a phone has; on a narrow phone, a larger one and in the place beside a list. It holds that nothing
 * there is cut and that what can be pressed is large enough for a finger. With `capture=yes` it leaves a picture of each; `looks` and `pages` name the few that are wanted. */
@RunWith(Parameterized::class)
internal class PageProfilesGalleryTest(private val look: Look) {
    companion object {
        @JvmStatic @Parameterized.Parameters(name = "{0}") fun looks() =
            listOf("light", "dark", "oled").flatMap { theme -> listOf("en", "tr").flatMap { language -> listOf("1.0", "2.0").map { Look(theme, language, it) } } }
                .filter { look -> (asked("looks") ?: listOf("light-tr-1.0", "dark-en-1.0", "light-tr-2.0")).let { "$look" in it } }

        private fun asked(kind: String) = InstrumentationRegistry.getArguments().getString(kind)?.split(',')
    }

    @get:Rule(order = 0) val around = LookRule(look)
    @get:Rule(order = 1) val ui = createAndroidComposeRule<ComponentActivity>()
    private val told by lazy { ToldList(ui.activity) }
    private val wrong = mutableListOf<String>()

    /** A page in a window of a size of its own, or on the whole screen where something lies over it. */
    private class Shown(val size: DpSize?, val content: @Composable () -> Unit)
    private var page by mutableStateOf<Shown?>(null)

    private fun <T> main(block: () -> T): T = ui.runOnUiThread(block)
    private fun there(tag: String) = ui.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun wait(tag: String) = ui.waitUntil("$tag is there", 15_000) { there(tag) }

    @After fun over() = main {
        page = null
        for (host in told.fleet.saved) PageStore.clear(host.app, host.id)
        told.over()
    }

    @Test fun everyPlaceInThisLook() {
        val settings = Preferences(ui.activity)
        settings.selectTheme(look.theme)
        val fleet = told.fleet
        val mac = main {
            val bars = if (look.theme == "light") SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            ui.activity.enableEdgeToEdge(bars, bars)
            told.withProfiles()
        }
        val old = main { told.computer("studio") }
        ui.setContent {
            MoonTheme(settings) {
                CompositionLocalProvider(LocalFleet provides fleet) {
                    page?.let { now -> key(now) {
                        val ground = @Composable { Box(Modifier.fillMaxSize().background(Plane.ground)) { now.content() } }
                        if (now.size == null) Box(Modifier.fillMaxSize().background(Plane.ground).safeDrawingPadding()) { now.content() }
                        else Box(Modifier.fillMaxSize().safeDrawingPadding()) { InWindow(now.size.width, now.size.height, look.text.toFloat(), content = ground) }
                    } }
                }
            }
        }
        // Its list is there.
        show("wait", null) { PageProfilesScreen(fleet, PageProfilesPage(mac.host)) }
        wait("page-profile-$WORK")
        val sizes = if (look.text == "1.0") listOf(DpSize(360.dp, 780.dp), DpSize(411.dp, 860.dp), DpSize(590.dp, 660.dp)) else listOf(DpSize(360.dp, 780.dp))
        for (size in sizes) {
            val wide = "${size.width.value.toInt()}"
            for ((name, content) in linkedMapOf<String, @Composable () -> Unit>(
                "profiles" to { PageProfilesScreen(fleet, PageProfilesPage(mac.host)) },
                "profile" to { PageProfileScreen(fleet, PageProfilePage(mac.host, WORK)) },
                "default" to { PageProfileScreen(fleet, PageProfilePage(mac.host, BrowserProfiles.STANDARD)) },
                "none" to { PageProfilesScreen(fleet, PageProfilesPage(old.host)) },
            )) if (show("$name-$wide", size, content)) {
                hold("$look $name-$wide")
                shot("$name-$wide", whole = false)
            }
        }
        fun browser() = BrowserPage(mac.host, WebBrowser(mac.host) { throw LinkException(Failure.Offline) })
        val empty = main { browser() }
        if (show("start", null) { BrowserScreen(fleet, empty) }) shot("start")
        if (show("start-menu", null) { BrowserScreen(fleet, empty) }) {
            ui.onNodeWithTag("browser-profile").performClick()
            wait("browser-profile-$SHOP")
            shot("start-menu")
        }
        val open = main { browser().apply { visit("http://shop.example/basket", profile = SHOP); visit("http://localhost:5173/") } }
        if (show("page", null) { BrowserScreen(fleet, open) }) shot("page")
        if (show("page-menu", null) { BrowserScreen(fleet, open) }) {
            ui.onNodeWithTag("browser-profile").performClick()
            wait("browser-profile-agents")
            shot("page-menu")
        }
        for ((name, tool) in mapOf("address" to BrowserTool.Address, "tabs" to BrowserTool.Tabs)) if (show(name, null) { BrowserScreen(fleet, open) }) {
            main { if (tool == BrowserTool.Address) open.address(true) else open.tool = tool }
            ui.waitForIdle()
            shot(name)
            main { open.tool = null }
        }
        main { open.browser.close() }
        assertEquals("", wrong.joinToString("\n"))
    }

    /** Whether it is one of those that are wanted. */
    private fun show(name: String, size: DpSize?, content: @Composable () -> Unit): Boolean {
        if (name != "wait" && asked("pages")?.let { name.substringBeforeLast('-') in it || name in it } == false) return false
        main { page = Shown(size, content) }
        ui.waitForIdle()
        return true
    }

    private fun hold(at: String) {
        val scale = ui.onNodeWithTag("window").fetchSemanticsNode().size.width / checkNotNull(page?.size).width.value
        for (node in ui.onAllNodes(hasClickAction() or isToggleable()).fetchSemanticsNodes()) {
            val tag = node.config.getOrNull(SemanticsProperties.TestTag) ?: continue
            // One of eight colours side by side is as wide as there is room.
            if (node.size.height < 47.5f * scale || node.size.width < (if ("colour" in tag) 36f else 47.5f) * scale) wrong += "$at: $tag is too small for a finger, ${node.size}"
        }
        for (words in ui.cutIn("window")) wrong += "$at: “$words” is cut"
    }

    private fun shot(name: String, whole: Boolean = true) {
        if (asked("capture") != listOf("yes")) return
        val all = ui.picture()
        val image = if (whole) all else ui.onNodeWithTag("window").fetchSemanticsNode().boundsInWindow.let { at ->
            Bitmap.createBitmap(all, at.left.toInt(), at.top.toInt(), at.width.toInt().coerceAtMost(all.width - at.left.toInt()), at.height.toInt().coerceAtMost(all.height - at.top.toInt()))
        }
        File(ui.activity.cacheDir, "test-profiles-$look-$name.png".replace(".0", "")).outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        if (image !== all) image.recycle()
        all.recycle()
    }
}
