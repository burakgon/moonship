package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import org.json.JSONArray
import androidx.compose.ui.test.*
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import java.net.Socket
import java.util.concurrent.atomic.AtomicReference
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
internal class BrowserHostTest : EmulatorClient() {
    private fun press(tag: String) {
        ui.onNodeWithTag(tag).assertIsEnabled().performSemanticsAction(SemanticsActions.OnClick)
    }

    private fun openServer(stopped: Boolean = false): BrowserPage {
        val device = ui.runOnUiThread { host }
        if (stopped) {
            ui.runOnUiThread { device.disconnect(); fleet.home() }
            waitFor("stopped computer can list paired services") { device.canReadServices && device.phase == Phase.Idle }
            capture("paired-computers")
            press("quick-all-servers")
        } else {
            openTerminal()
            ui.onNodeWithTag("workspace-tools").performClick()
            click("quick-servers")
        }
        waitFor("approved development listeners") {
            (fleet.panel as? ServicesPage)?.reports?.get(device.id)?.values?.size == 2
        }
        ui.onNodeWithTag("server-search").performTextInput("guest 4173")
        waitFor("account and port search") { (fleet.panel as? ServicesPage)?.query == "guest 4173" }
        press("server-${device.id}-4173")
        waitFor("review before dialing") { (fleet.panel as? ServicesPage)?.choice?.service?.runtime == "Vite" }
        assertTrue(ui.runOnUiThread { device.browser.ports.isEmpty() && device.browser.tabs.isEmpty() })
        capture("web-confirm")
        press("preview-start")
        waitFor("interactive WebView over the authenticated tunnel", 25_000) {
            val tab = (fleet.panel as? BrowserPage)?.tab
            tab?.loadedPage == true && tab.title.contains("Atlas")
        }
        val page = ui.runOnUiThread { fleet.panel as BrowserPage }
        assertTrue(ui.runOnUiThread {
            val tab = page.tab!!
            tab.port?.remote == 4173 && tab.address.authority == "localhost:4173" &&
                !tab.address.url.contains(tab.port.link.localHost) &&
                tab.view?.settings?.allowFileAccess == false && tab.view?.settings?.allowContentAccess == false
        })
        return page
    }

    private fun script(tab: WebTab, code: String): String {
        val response = AtomicReference<String?>()
        ui.runOnUiThread { tab.view!!.evaluateJavascript(code) { response.set(it) } }
        ui.waitUntil(5000) { response.get() != null }
        return response.get()!!
    }

    private fun tap(tab: WebTab, selector: String, area: String = "browser-view") {
        val point = JSONArray(script(tab, """(() => {
            const r = document.querySelector('$selector').getBoundingClientRect()
            return [(r.left+r.width/2)/window.innerWidth, (r.top+r.height/2)/window.innerHeight]
        })()"""))
        ui.onNodeWithTag(area).performTouchInput {
            click(Offset(width * point.getDouble(0).toFloat(), height * point.getDouble(1).toFloat()))
        }
    }

    private fun validatePage(page: BrowserPage) {
        val tab = ui.runOnUiThread { page.tab!! }
        ui.waitUntil(8_000) { script(tab, "document.querySelector('#distance')?.textContent").contains("Ferry") }
        tap(tab, "#visit")
        ui.waitUntil(8_000) { script(tab, "document.querySelector('#visit')?.textContent") == "\"Trip saved\"" }
        capture(if (tab.port?.direct == true) "direct-web" else "ssh-web")
        tap(tab, "a")
        waitFor("forward navigation under the original address") {
            tab.title == "Evening plan" && tab.back && tab.address.url == "http://localhost:4173/evening"
        }
        press("web-back")
        waitFor("back navigation") { tab.title.contains("Atlas") && tab.next && tab.loadedPage }
        press("web-find")
        ui.onNodeWithTag("browser-find").performTextInput("lighthouse")
        waitFor("find on page") { tab.matches == 1 }
        press("close-find")
        press("web-full")
        waitFor("full screen") { page.full }
        ui.onNodeWithTag("web-show-controls").performClick()
        waitFor("controls restored") { !page.full }
    }

    private fun startMovie(page: BrowserPage) {
        press("browser-options")
        press("web-record")
        waitFor("same page recording confirmation") { page.recording?.valid == true && !page.recorder.busy }
        press("movie-start")
        waitFor("page pixels entering encoder") { page.recorder.frames >= 6 }
    }

    @Test fun directSilentRecordingPlaybackAndReviewedUpload() {
        loginDirect()
        val page = openServer()
        val tab = ui.runOnUiThread { page.tab!! }
        val origin = ui.runOnUiThread { session }
        startMovie(page)
        val start = ui.onNodeWithTag("movie-stop").fetchSemanticsNode().boundsInRoot
        ui.onNodeWithTag("movie-stop").performTouchInput { swipe(center, center + Offset(-125f, 280f), 220) }
        waitFor("recording remains after drag") { page.recorder.started }
        val moved = ui.onNodeWithTag("movie-stop").fetchSemanticsNode().boundsInRoot
        assertTrue(moved.top > start.top + 40)
        tap(tab, "#visit")
        waitFor("bounded page recording") { page.recorder.seconds >= 2 }
        capture("direct-movie-record")
        press("movie-stop")
        waitFor("local clip playback ready") {
            val player = fleet.panel as? MoviePage
            player?.prepared == true && player.clip.samples > 4 && player.clip.durationUs > 1_000_000
        }
        val review = ui.runOnUiThread { fleet.panel as MoviePage }
        val clip = review.clip
        assertTrue(clip.file.length() in 1L..ATTACHMENT_LIMIT)
        val metadata = android.media.MediaMetadataRetriever()
        try {
            metadata.setDataSource(clip.file.path)
            assertNull(metadata.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO))
            val image = checkNotNull(metadata.getFrameAtTime(100_000, android.media.MediaMetadataRetriever.OPTION_CLOSEST))
            val header = image.getPixel(image.width / 10, image.height * 24 / 100)
            assertTrue(android.graphics.Color.green(header) > android.graphics.Color.red(header) + 20)
        } finally {
            metadata.release()
        }
        press("movie-play")
        waitFor("playback has advanced") { review.position > 200 && review.playing }
        press("movie-play")
        waitFor("user paused") { !review.playing }
        capture("direct-movie-review")
        press("movie-upload")
        waitFor("MP4 review before upload") {
            review.review?.file?.size == clip.file.length() && !review.busy && review.receipt == null
        }
        press("media-confirm")
        waitFor("one completed video in private folder") { review.receipt != null && !review.busy }
        val path = ui.runOnUiThread { review.receipt!!.reference.path }
        val bytes = remoteFiles { files ->
            val remote = files.list(path.substringBeforeLast('/')).files.single { it.path == path }
            files.preview(remote)
        }
        assertArrayEquals(clip.file.readBytes(), bytes)
        press("media-draft")
        waitFor("unsent video reference only") {
            fleet.panel is AgentPage && origin.agent.text.contains(path) && origin.agent.attempt == null && !origin.agent.task
        }
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directRecordingStopsAfterSixtySeconds() {
        org.junit.Assume.assumeTrue(options.getString("longClip") == "yes")
        loginDirect()
        val page = openServer()
        startMovie(page)
        waitFor("one minute recording stops and opens local review", 76_000) {
            (fleet.panel as? MoviePage)?.prepared == true && !page.recorder.busy
        }
        val clip = ui.runOnUiThread { (fleet.panel as MoviePage).clip }
        assertEquals(60_000_000L, clip.durationUs)
        assertTrue(clip.file.length() in 1L..ATTACHMENT_LIMIT)
        assertTrue(clip.samples in 300..725)
        java.io.File(context.cacheDir, "clip-results").writeText(
            "frames=${clip.samples} durationUs=${clip.durationUs} bytes=${clip.file.length()}"
        )
    }

    @Test fun sshRetakeStopOnBackgroundAndDelete() {
        loginSSH()
        val page = openServer()
        startMovie(page)
        press("movie-stop")
        waitFor("first recording") { (fleet.panel as? MoviePage)?.prepared == true }
        val first = ui.runOnUiThread { (fleet.panel as MoviePage).clip }
        press("movie-retake")
        waitFor("original page and explicit retake") {
            fleet.panel === page && page.recording?.valid == true && !page.recorder.busy
        }
        assertTrue(first.file.exists())
        press("movie-start")
        waitFor("new frames") { page.recorder.frames >= 10 }
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        try {
            waitFor("background finalizes privately") {
                !page.recorder.busy && page.browser.movie?.second !== first && fleet.panel === page
            }
        } finally {
            ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        }
        assertFalse(first.file.exists())
        press("browser-options")
        press("web-movie")
        waitFor("playback of the replacement") { (fleet.panel as? MoviePage)?.prepared == true }
        val second = ui.runOnUiThread { (fleet.panel as MoviePage).clip }
        assertTrue(!ui.runOnUiThread { (fleet.panel as MoviePage).playing })
        press("movie-share")
        waitFor("prepared share without launching an external app") {
            (fleet.panel as? MoviePage)?.review?.file?.size == second.file.length()
        }
        ui.runOnUiThread { (fleet.panel as MoviePage).dismiss() }
        press("movie-delete")
        press("confirm-action")
        waitFor("recording deleted") { fleet.panel === page && page.browser.movie == null }
        assertFalse(second.file.exists())
    }

    @Test fun directDrawResumeAndUploadOnlyFlattenedPixels() {
        loginDirect()
        val page = openServer()
        val origin = ui.runOnUiThread { session }
        val tab = ui.runOnUiThread { page.tab!! }
        ui.waitUntil(5000) { script(tab, "document.querySelector('#distance')?.textContent").contains("Ferry") }
        press("browser-options")
        press("web-capture")
        waitFor("local screenshot") { fleet.panel is MarkupPage }
        val draft = ui.runOnUiThread { (fleet.panel as MarkupPage).draft }
        val base = draft.image
        // The synthetic test site has a dark green header on cream paper.
        assertEquals(0xff184940.toInt(), base.getPixel(base.width / 10, base.height * 24 / 100))
        press("markup-pin")
        ui.onNodeWithTag("markup-image").performTouchInput { click(Offset(width * .24f, height * .24f)) }
        press("markup-arrow")
        ui.onNodeWithTag("markup-image").performTouchInput { swipe(
            Offset(width * .75f, height * .6f), Offset(width * .48f, height * .45f), 150) }
        waitFor("pin and arrow") { draft.marks.committed.size == 2 }
        press("markup-undo")
        waitFor("undo") { draft.marks.committed.size == 1 }
        press("markup-redo")
        press("markup-cover")
        ui.onNodeWithTag("markup-image").performTouchInput { swipe(
            Offset(width * .19f, height * .68f), Offset(width * .77f, height * .74f), 175) }
        waitFor("redaction") { draft.marks.committed.lastOrNull()?.tool == MarkTool.Cover }
        press("markup-note")
        ui.onNodeWithTag("markup-note-field").performTextInput("Move the heading")
        press("markup-note-done")
        press("markup-back")
        waitFor("return to original page") { fleet.panel === page && page.tab === tab && tab.loadedPage }
        press("browser-options")
        press("web-markup-resume")
        waitFor("resume same screenshot") { (fleet.panel as? MarkupPage)?.draft === draft }
        val current = ui.runOnUiThread { fleet.panel as MarkupPage }
        assertEquals("Move the heading", draft.note.text.toString())
        capture("direct-markup")
        press("markup-upload")
        waitFor("one reviewed PNG") { !current.busy && current.review?.file?.image != null }
        val ready = ui.runOnUiThread { current.review!! }
        assertTrue("Move the heading" in ready.summary && "#1" in ready.summary && "cover" in ready.summary)
        assertEquals("", ui.runOnUiThread { origin.agent.text })
        capture("direct-markup-review")
        press("media-confirm")
        waitFor("upload, no automatic insertion") { current.receipt != null && !current.busy && origin.agent.text.isBlank() }
        val path = ui.runOnUiThread { current.receipt!!.reference.path }
        val uploaded = remoteFiles { files ->
            val item = files.list(path.substringBeforeLast('/')).files.single { it.path == path }
            files.preview(item)
        }
        val png = android.graphics.BitmapFactory.decodeByteArray(uploaded, 0, uploaded.size)
        assertEquals(base.width, png.width)
        assertEquals(base.height, png.height)
        assertEquals(android.graphics.Color.BLACK, png.getPixel(png.width / 2, png.height * 71 / 100))
        assertNotEquals(android.graphics.Color.BLACK, base.getPixel(base.width / 2, base.height * 71 / 100))
        press("media-draft")
        waitFor("editing unsent annotated feedback") {
            fleet.panel is AgentPage && "Move the heading" in origin.agent.text &&
                "cover" in origin.agent.text && path in origin.agent.text
        }
        assertTrue(ui.runOnUiThread { origin.agent.attempt == null && !origin.agent.task && origin.draft.isEmpty() })
    }

    @Test fun sshInterruptedCoverBlocksSharingUntilReview() {
        loginSSH()
        openServer()
        press("browser-options")
        press("web-capture")
        waitFor("local screenshot") { fleet.panel is MarkupPage }
        val page = ui.runOnUiThread { fleet.panel as MarkupPage }
        press("markup-cover")
        ui.onNodeWithTag("markup-image").performTouchInput {
            down(center)
            moveTo(center + Offset(35f, 20f))
            cancel()
        }
        waitFor("retained interrupted cover") { page.draft.checkCover && !page.draft.drawing }
        assertTrue(ui.runOnUiThread { page.draft.marks.committed.single().tool == MarkTool.Cover && !page.toolbar })
        press("markup-check")
        press("markup-box")
        press("markup-coordinates")
        ui.onNodeWithTag("coordinate-x").performTextReplacement("99999")
        ui.onNodeWithTag("markup-place").assertIsNotEnabled()
        ui.onNodeWithTag("coordinate-x").performTextReplacement("0")
        ui.onNodeWithTag("coordinate-y").performTextReplacement("0")
        press("markup-place")
        waitFor("accessible coordinate entry") { page.draft.marks.committed.last().tool == MarkTool.Box }
        press("markup-share")
        waitFor("share snapshot") { page.review?.upload == false && !page.busy }
        val image = ui.runOnUiThread { page.review!!.file.image!! }
        assertEquals(android.graphics.Color.BLACK, image.getPixel(image.width / 2 + 1, image.height / 2 + 1))
        ui.runOnUiThread { page.dismiss() }
        press("markup-remove")
        press("confirm-action")
        waitFor("discarded image and strokes") { host.browser.markup == null && fleet.panel is BrowserPage }
    }

    @Test fun directReadOnlyInspectionAndElementFeedback() {
        loginDirect()
        val page = openServer()
        val tab = ui.runOnUiThread { checkNotNull(page.tab) }
        val origin = ui.runOnUiThread { session }
        ui.waitUntil(5000) { script(tab, "document.querySelector('#distance')?.textContent").contains("Ferry") }
        script(tab, """history.replaceState({}, '', '/?token=private#section');
            document.body.insertAdjacentHTML('beforeend','<input type=password value=secret><img width=4 height=4>')""")
        waitFor("address contains private test parameters") { tab.address.parameters }
        press("browser-options")
        press("web-report")
        waitFor("report read") { page.inspection?.page != null || page.inspection?.error != null }
        ui.runOnUiThread {
            val report = page.inspection!!
            val content = report.page
            assertNotNull("report isolated=${tab.inspector.isolated}, error=${report.error}", content)
            checkNotNull(content)
            assertTrue(content.width > 100 && content.height > 100)
            assertEquals(2, content.headings)
            assertEquals(1, content.missing)
            assertFalse("private" in content.location || "section" in content.location)
            assertFalse("secret" in content.summary || "lighthouse" in content.summary)
            assertTrue(content.resources.any { it.domain == "" && it.kind == "fetch" })
            assertNull(BrowserDebugging.owner)
        }
        capture("direct-web-report")
        ui.runOnUiThread { page.inspection = null }
        press("browser-options")
        press("web-pick")
        waitFor("inspect mode") { page.picking != null }
        ui.waitForIdle()
        capture("direct-web-pick")
        tap(tab, "#visit", "inspect-area")
        waitFor("picked element") { page.inspection?.element != null || page.inspection?.error != null }
        ui.runOnUiThread {
            val info = checkNotNull(page.inspection!!.element)
            assertEquals("#visit", info.selector)
            assertEquals("button", info.tag)
            assertFalse("private" in info.summary || "secret" in info.summary)
            assertTrue("px" in info.size && "rgb" in info.foreground)
            assertTrue(origin.agent.text.isEmpty())
        }
        assertEquals("\"Save trip\"", script(tab, "document.querySelector('#visit').textContent"))
        capture("direct-web-element")
        ui.onNodeWithTag("inspect-notes").performTextInput("Make the button larger")
        waitFor("feedback") { page.inspection?.notes == "Make the button larger" }
        press("inspect-transfer")
        waitFor("unsent review draft") {
            fleet.panel is AgentPage && origin.agent.text.endsWith("Make the button larger")
        }
        ui.runOnUiThread {
            assertTrue("#visit" in origin.agent.text && "secret" !in origin.agent.text && "private" !in origin.agent.text)
            assertTrue(origin.draft.isEmpty() && !origin.agent.task && origin.agent.attempt == null)
            host.disconnect()
        }
    }

    @Test fun directStoppedComputerServesOnePrivateTabWithoutStartingTerminal() {
        loginDirect()
        val device = ui.runOnUiThread { host }
        val page = openServer(stopped = true)
        val port = ui.runOnUiThread { page.tab!!.port!! }
        assertTrue(ui.runOnUiThread {
            device.phase == Phase.Idle && device.link == null && !device.wantsConnection &&
                device.browser.tabs.isEmpty() && page.browser.privateSession && device.browser.saved.isEmpty()
        })
        validatePage(page)
        ui.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        assertTrue(ui.runOnUiThread { port.link.closed && page.departed && page.browser.tabs.isEmpty() })
        ui.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        waitFor("private preview ended") { fleet.panel !== page && !device.wantsConnection }
    }

    @Test fun sshDevelopmentServerBrowser() {
        loginSSH()
        val page = openServer()
        validatePage(page)
        resume(page)
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directDevelopmentServerBrowser() {
        loginDirect()
        val page = openServer()
        validatePage(page)
        resume(page)
        ui.runOnUiThread { host.disconnect() }
    }

    private fun resume(page: BrowserPage) {
        val tab = ui.runOnUiThread { page.tab!! }
        val port = ui.runOnUiThread { tab.port!! }
        val local = port.local
        val link = ui.runOnUiThread { host.connectionId }
        val revision = ui.runOnUiThread { tab.revision }
        ui.runOnUiThread { host.bridge!!.stop(LinkException(Failure.Offline)) }
        waitFor("verified computer reconnected", 25_000) {
            host.connectionId != link && host.interactive && port.active && page.tab === tab
        }
        assertEquals(local, port.local)
        assertEquals(revision, ui.runOnUiThread { tab.revision })
        assertEquals("\"Coastal trail · 4.2 km · Ferry at 18:00\"", script(tab, "document.querySelector('#distance').textContent"))
        press("browser-reload")
        waitFor("manual reload on resumed tunnel") {
            tab.revision > revision && tab.loadedPage && tab.title.contains("Atlas")
        }
        ui.activityRule.scenario.recreate()
        waitFor("page survived recreation") { page.tab === tab && tab.loadedPage && tab.view?.isAttachedToWindow == true }
    }

    @Test fun sshTerminalLinkAddressAndHardwareShortcuts() {
        loginSSH()
        openTerminal()
        val address = "http://localhost:4173/evening?view=private#notes"
        submit("printf 'http://localhost:%s/ev%s?view=private#notes\\n' 4173 ening")
        waitFor("terminal URL") { session.screen?.text?.contains(address) == true }
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-browser")
        waitFor("browser landing page") { fleet.panel is BrowserPage }
        val page = ui.runOnUiThread { fleet.panel as BrowserPage }
        press("suggested-web-${R.string.web_terminal_links}-0")
        waitFor("review terminal URL") { page.edit == address }
        press("web-go")
        waitFor("unopened listener") { page.request?.sites?.singleOrNull()?.url == address && page.browser.ports.isEmpty() }
        press("preview-start")
        waitFor("evening plan") { page.tab?.loadedPage == true && page.tab?.title == "Evening plan" }
        val tab = ui.runOnUiThread { checkNotNull(page.tab) }
        fun key(code: Int, meta: Int = KeyEvent.META_CTRL_ON) {
            ui.runOnUiThread {
                for (event in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
                    ui.activity.dispatchKeyEvent(KeyEvent(0L, 0L, event, code, 0, meta))
                }
            }
        }
        key(KeyEvent.KEYCODE_D)
        waitFor("bookmark shortcut") { page.tool == BrowserTool.Save }
        press("web-save")
        waitFor("private parameters excluded by default") {
            val entry = page.browser.saved.singleOrNull()
            entry?.pages?.singleOrNull()?.url == "http://localhost:4173/evening"
        }
        key(KeyEvent.KEYCODE_L)
        waitFor("address shortcut") { page.replace === tab && page.edit == address }
        ui.onNodeWithTag("web-address").performTextReplacement("http://localhost:4173/")
        waitFor("edit address") { page.edit == "http://localhost:4173/" }
        press("web-go")
        waitFor("same authorized origin") { page.tab === tab && tab.title.contains("Atlas") && tab.loadedPage }
        key(KeyEvent.KEYCODE_W)
        waitFor("closed with shortcut") { tab.port!!.link.closed && page.browser.tabs.isEmpty() }
        key(KeyEvent.KEYCODE_T, KeyEvent.META_CTRL_ON or KeyEvent.META_SHIFT_ON)
        waitFor("reopen requires approval") { page.request?.sites?.singleOrNull()?.port == 4173 }
        ui.runOnUiThread { page.request = null; host.disconnect() }
    }

    @Test fun sshForwardSearchAndCloseUsesTheExactItem() {
        loginSSH()
        openTerminal()
        ui.onNodeWithTag("workspace-tools").performClick()
        click("quick-ports")
        waitFor("ports page") { fleet.panel is PortsPage }
        val page = ui.runOnUiThread { fleet.panel as PortsPage }
        press("port-new")
        ui.onNodeWithTag("port-remote").performTextInput("4173")
        press("port-review")
        waitFor("explicit approval") { page.creating?.remote == 4173 && host.browser.ports.isEmpty() }
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("manual port") { !page.adding && host.browser.ports.singleOrNull()?.active == true }
        val port = ui.runOnUiThread { host.browser.ports.single() }
        assertFalse(port.preview)
        Socket("127.0.0.1", port.local).use { socket ->
            socket.soTimeout = 6_000
            socket.getOutputStream().write("GET /detail HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n".toByteArray())
            assertTrue(socket.getInputStream().readBytes().decodeToString().contains("Ferry"))
        }
        ui.onNodeWithTag("port-query").performTextInput(port.local.toString())
        waitFor("local port filter") { page.query == port.local.toString() }
        capture("ssh-ports")
        press("port-close-4173")
        waitFor("closure pending") { page.removing === port && port.active }
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("only selected port closed") { port.link.closed && host.browser.ports.isEmpty() }
        ui.runOnUiThread { host.disconnect() }
    }

    @Test fun directTabsGroupsAndDisplaySettingsStayInTheSelectedAccount() {
        loginDirect()
        val page = openServer()
        val browser = page.browser
        val first = ui.runOnUiThread { checkNotNull(page.tab) }
        press("browser-options")
        press("web-settings")
        click("web-width-390")
        press("web-larger")
        press("web-settings-close")
        waitFor("display settings") { first.zoom > 1f && first.viewport == 390 && page.tool == null }
        press("web-tabs")
        press("web-duplicate")
        waitFor("second preview pending approval") { page.request?.sites?.size == 1 && browser.tabs.size == 1 }
        press("preview-start")
        waitFor("duplicate with separate tunnel") {
            page.tab !== first && browser.ports.size == 2 && page.tab?.loadedPage == true &&
                page.tab?.viewport == 390 && page.tab?.port?.local != first.port?.local
        }
        val second = ui.runOnUiThread { checkNotNull(page.tab) }
        press("web-tabs")
        press("web-tab-before")
        waitFor("reordered") { browser.tabs.first() === second }
        press("tabs-save")
        ui.onNodeWithTag("web-save-name").performTextInput("Atlas")
        waitFor("valid name") { page.tool == BrowserTool.Save }
        press("web-save")
        waitFor("saved group") { browser.saved.singleOrNull()?.pages?.size == 2 && page.tool == null }
        assertTrue(ui.runOnUiThread {
            val group = browser.saved.single()
            group.selected == 0 && group.pages.all { it.viewport == 390 && it.url.startsWith("http://localhost:4173") } &&
                !host.profile.storage().toString().contains(first.port!!.link.localHost)
        })
        capture("direct-tabs")
        press("browser-options")
        press("web-mark")
        press("web-save")
        waitFor("saved bookmark") { browser.saved.count { it.bookmark } == 1 }
        press("web-tabs")
        press("web-keep")
        ui.onNodeWithTag("confirm-action").performClick()
        waitFor("kept one tab") { browser.tabs.singleOrNull() === second && first.port!!.link.closed }
        press("browser-options")
        press("group-open")
        press("saved-web-false-0")
        waitFor("group approval lists every port") {
            page.request?.sites?.map { it.port } == listOf(4173, 4173) && browser.tabs.size == 1
        }
        press("preview-start")
        waitFor("verified group opened") { browser.tabs.size == 3 && browser.ports.size == 3 && page.tab?.loadedPage == true }
        val last = ui.runOnUiThread { checkNotNull(page.tab) }
        press("browser-options")
        press("web-close")
        waitFor("tab closed") { browser.tabs.size == 2 && last.port!!.link.closed }
        press("web-tabs")
        press("web-reopen")
        press("preview-start")
        waitFor("reopened with new tunnel") {
            browser.tabs.size == 3 && page.tab?.loadedPage == true && page.tab?.port !== last.port
        }
        ui.runOnUiThread {
            host.disconnect()
            assertTrue(browser.tabs.isEmpty() && browser.ports.isEmpty())
        }
    }
}
