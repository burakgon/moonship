package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.os.ParcelFileDescriptor
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.activity.ComponentActivity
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
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.lifecycle.ViewModelProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.bgnresearch.moonship.bridge.BrowserProfiles
import com.bgnresearch.moonship.bridge.BytePipe
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.FarPlace
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PageDoor
import com.bgnresearch.moonship.bridge.PagePipe
import com.bgnresearch.moonship.bridge.PageWay
import com.bgnresearch.moonship.kit.Plane
import java.io.File
import java.io.IOException
import java.net.ConnectException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.util.concurrent.CopyOnWriteArraySet
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import kotlin.concurrent.thread
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The browser that this phone has for each computer: the phone's own web view, and computers that are made up. They have places that nobody else knows, so what a page gets
 * from there came by way of its computer. With `capture=yes` it leaves a picture of a page and one of the question that a link asks. */
@RunWith(AndroidJUnit4::class)
internal class ComputerBrowserTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()
    private val phone = InstrumentationRegistry.getInstrumentation()
    private val app = phone.targetContext.applicationContext as MoonshipApp
    private val all = mutableListOf<Far>()
    private var shown by mutableStateOf<(@Composable (Fleet) -> Unit)?>(null)

    private inner class Far(name: String) {
        /** What its pages wanted of it. */
        val asked = CopyOnWriteArraySet<FarPlace>()
        @Volatile var here = true
        @Volatile var knows = true
        val server = ServerSocket(0, 50, LOOPBACK)
        val sealed: ServerSocket by lazy { sealed() }
        val host = Computer(app, Profile(name, Endpoint("$name.example", "ada", fingerprints = listOf("SHA256:" + "k7Qf".repeat(10) + "k7Q")))) { null }
        val page = BrowserPage(host, WebBrowser(host) { way() })

        private fun way(): PageWay {
            if (!here) throw LinkException(Failure.Offline)
            return PageWay { place ->
                asked += place
                if (!knows) throw LinkException(Failure.NotFound)
                val line = Socket(LOOPBACK, (if (place.port == 443) sealed else server).localPort)
                PagePipe(Line(line), line::shutdownOutput)
            }
        }
    }

    private class Line(private val socket: Socket) : BytePipe {
        override fun read(target: ByteArray, offset: Int, count: Int) = maxOf(0, socket.getInputStream().read(target, offset, count))
        override fun write(bytes: ByteArray, offset: Int, count: Int) = socket.getOutputStream().write(bytes, offset, count)
        override fun close() = socket.close()
    }

    private fun far(name: String) = main { Far(name).also { it.host.foreground(true) } }.also {
        all += it
        serves(it.server, name)
    }

    private fun serves(server: ServerSocket, name: String) {
        thread(isDaemon = true) {
            try {
                while (true) server.accept().let { line ->
                    thread(isDaemon = true) { try { line.use { answers(it, name) } } catch (_: IOException) { } }
                }
            } catch (_: IOException) { }
        }
    }

    private fun answers(line: Socket, name: String) {
        val input = line.getInputStream().bufferedReader(Charsets.ISO_8859_1)
        val output = line.getOutputStream()
        while (true) {
            val wants = input.readLine() ?: return
            val heads = generateSequence { input.readLine()?.takeIf(String::isNotEmpty) }.associate { it.substringBefore(':').lowercase() to it.substringAfter(':').trim() }
            val host = heads["host"].orEmpty()
            heads["sec-websocket-key"]?.let { key ->
                val word = Base64.encodeToString(MessageDigest.getInstance("SHA-1").digest((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").toByteArray()), Base64.NO_WRAP)
                output.write("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: $word\r\n\r\n".toByteArray())
                output.write(byteArrayOf(0x81.toByte(), 4) + "live".toByteArray())
                input.read()
                return
            }
            val page = if (host.startsWith("localhost")) """<title>own</title><script>new WebSocket("ws://$host/live").onmessage = e => document.title = "own " + e.data</script>"""
                // It writes in its field itself, as a page does that fills one in, and looks for what the app has in it.
                else if (host.startsWith("form")) """<!doctype html><meta name="viewport" content="width=device-width"><title>no</title><body style="margin:0"><textarea style="width:100%;height:100vh"></textarea>
                    <script>const field = document.querySelector("textarea"); field.value = "its own"; field.dispatchEvent(new InputEvent("input", {bubbles: true}))
                    document.title = "app: " + typeof moonshipPen; field.addEventListener("input", () => document.title = field.value)</script>"""
                else """<!doctype html><meta name="viewport" content="width=device-width"><title>nobody</title><body style="margin:0;font:28px sans-serif">
                    <a href="http://localhost:5173/" target="_blank" style="display:block;height:100vh;padding:40px 24px">The handbook of $name</a>
                    <script>if (document.cookie) document.title = document.cookie; document.cookie = "who=$name; max-age=9999"</script>"""
            val body = (if ("favicon" in wants) "" else page).toByteArray()
            output.write("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: ${body.size}\r\nCache-Control: no-store\r\n\r\n".toByteArray() + body)
        }
    }

    /** One whose certificate nobody signed but itself. */
    private fun sealed(): ServerSocket {
        val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        if (!keys.containsAlias(SEAL)) KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").apply {
            initialize(KeyGenParameterSpec.Builder(SEAL, KeyProperties.PURPOSE_SIGN).setDigests(KeyProperties.DIGEST_NONE, KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA384,
                KeyProperties.DIGEST_SHA512).build())
        }.generateKeyPair()
        val holders = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm()).apply { init(keys, null) }.keyManagers
        return SSLContext.getInstance("TLS").apply { init(holders, null, null) }.serverSocketFactory.createServerSocket(0, 50, LOOPBACK).also { serves(it, "sealed") }
    }

    private fun <T> main(block: () -> T): T = ui.runOnUiThread(block)

    @Before fun window() {
        val fleet = main { ViewModelProvider(ui.activity)[Fleet::class.java] }
        ui.setContent {
            MoonTheme(Preferences(ui.activity)) {
                CompositionLocalProvider(LocalFleet provides fleet) {
                    Box(Modifier.fillMaxSize().background(Plane.ground).safeDrawingPadding()) { shown?.let { now -> key(now) { now(fleet) } } }
                }
            }
        }
    }

    @After fun nothingStays() = main {
        shown = null
        for (one in all) {
            one.host.close()
            PageStore.clear(app, one.host.id)
            one.server.close()
        }
    }

    private fun show(far: Far) = main { shown = { fleet -> BrowserScreen(fleet, far.page) } }

    /** Opens [address] in the browser of [far], where its page says who came. */
    private fun opens(far: Far, address: String, says: String) {
        main { far.page.visit(address) }
        comes(far, says)
    }

    private fun comes(far: Far, says: String) = try {
        ui.waitUntil(20_000) { main { far.page.tab?.run { loadedPage && title == says } == true } }
    } catch (late: Throwable) {
        throw AssertionError(main { "wanted “$says”, has ${far.page.tab?.run { "“$title” at ${address.url}, $progress %, $problem" }}, asked ${far.asked}" }, late)
    }

    private fun says(words: String) = ui.waitUntil(20_000) { ui.onAllNodes(hasText(words), useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }

    private fun words(id: Int, vararg values: Any) = ui.activity.getString(id, *values)

    private fun picture(name: String) {
        if (InstrumentationRegistry.getArguments().getString("capture") != "yes") return
        File(app.getExternalFilesDir(null), "picture-$name.png").outputStream().use { ui.picture().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test fun pagesComeByWayOfTheirComputerAloneAndEachComputerKeepsItsOwnSignIns() {
        val studio = far("studio")
        val attic = far("attic")
        show(studio)
        opens(studio, "http://handbook.acme.example/", "nobody")
        // A finger on its link, which wants a new page: that is one of the computer itself, with a connection that stays.
        ui.onNodeWithTag("browser-view").performTouchInput { click(center) }
        comes(studio, "own live")
        assertEquals(listOf("http://handbook.acme.example/", "http://localhost:5173/"), main { studio.page.browser.tabs.map { it.address.url } })
        opens(studio, "http://handbook.acme.example/again", "who=studio")
        picture("browser")
        // The other computer's browser knows nothing of that. While it is in sight the pages of the first one are put away, and come back as they were.
        show(attic)
        opens(attic, "http://handbook.acme.example/", "nobody")
        assertTrue(main { studio.page.browser.tabs.all { it.view == null } })
        show(studio)
        comes(studio, "who=studio")
        assertEquals("http://handbook.acme.example/again", main { studio.page.tab?.address?.url })
        assertEquals(setOf(FarPlace("handbook.acme.example", 80), FarPlace("localhost", 5173)), studio.asked.toSet())
        assertEquals(setOf(FarPlace("handbook.acme.example", 80)), attic.asked.toSet())
    }

    /** A page is in one of the profiles of its computer's browser, and what it keeps on this phone is that one's alone. */
    @Test fun aProfileHasSignInsOfItsOwnAndPrivateForgetsThem() {
        val studio = far("studio")
        val page = studio.page
        fun at(profile: String) = main { page.browser.tabs.single().run { assertEquals(profile to "http://handbook.acme.example/again", this.profile to address.url) } }
        show(studio)
        opens(studio, "http://handbook.acme.example/", "nobody")
        main { page.closeTab(page.tab) }
        opens(studio, "http://handbook.acme.example/again", "who=studio")
        // The same page in another one, in its place: nobody is signed in there as yet.
        main { page.use("p0a1b2c3") }
        comes(studio, "nobody")
        at("p0a1b2c3")
        main { page.use(BrowserProfiles.SECRET) }
        comes(studio, "nobody")
        at(BrowserProfiles.SECRET)
        main { page.tab!!.refresh() }
        comes(studio, "who=studio")
        val secret = main { PageStore.of(app, studio.host.id, BrowserProfiles.SECRET).name }
        for (profile in listOf("p0a1b2c3", BrowserProfiles.STANDARD)) {
            main { page.use(profile) }
            comes(studio, "who=studio")
            at(profile)
        }
        // Its last page is closed: who comes next in Private is nobody again, and what was kept for it is no more.
        main { page.use(BrowserProfiles.SECRET) }
        comes(studio, "nobody")
        assertTrue(main { PageStore.of(app, studio.host.id, BrowserProfiles.SECRET).name } != secret)
        // Of Private nothing is offered again; and signing out of one leaves the other's sign-ins.
        main { page.closeTab(page.tab) }
        assertTrue(main { page.browser.closed.none { it.profile == BrowserProfiles.SECRET } })
        assertEquals(setOf("p0a1b2c3"), main { PageStore.kept(app, studio.host.id) })
        main { PageStore.clear(app, studio.host.id, "p0a1b2c3") }
        assertEquals(emptySet<String>(), main { PageStore.kept(app, studio.host.id) })
        main { page.visit("http://handbook.acme.example/again", profile = "p0a1b2c3") }
        comes(studio, "nobody")
        main { page.use(BrowserProfiles.STANDARD) }
        comes(studio, "who=studio")
    }

    /** What the person wrote in a page is not lost to another profile. What the page wrote there itself comes again with it. */
    @Test fun aPageThatWasWrittenInStaysBesideTheOther() {
        val studio = far("studio")
        val page = studio.page
        show(studio)
        // It finds nothing of the app in it.
        opens(studio, "http://form.acme.example/", "app: undefined")
        assertFalse(main { page.tab!!.written })
        main { page.use("p0a1b2c3") }
        comes(studio, "app: undefined")
        assertEquals(listOf("p0a1b2c3"), main { page.browser.tabs.map { it.profile } })
        ui.onNodeWithTag("browser-view").performTouchInput { click(center) }
        ui.waitUntil(10_000) { main { page.tab!!.view!!.hasFocus() } }
        phone.sendStringSync("hello")
        ui.waitUntil(20_000) { main { page.tab!!.run { written && "hello" in title } } }
        main { page.use(BrowserProfiles.STANDARD) }
        comes(studio, "app: undefined")
        assertEquals(listOf("p0a1b2c3", BrowserProfiles.STANDARD), main { page.browser.tabs.map { it.profile } })
        assertEquals(R.string.web_profile_typed, main { studio.host.notice })
        assertTrue(main { page.browser.tabs.first().run { ready && "hello" in title } })
    }

    @Test fun aPageThatDoesNotComeSaysWhy() {
        val studio = far("studio")
        show(studio)
        studio.knows = false
        main { studio.page.visit("http://handbook.acme.example/") }
        says(words(R.string.web_unknown, "studio", "handbook.acme.example"))
        studio.knows = true
        ui.onNodeWithTag("web-place-action").performClick()
        comes(studio, "nobody")
        main { studio.page.visit("https://sealed.acme.example/") }
        says(words(R.string.web_tls_error))
        studio.here = false
        main { studio.page.visit("http://wiki.acme.example/") }
        says(words(R.string.kit_offline, "studio"))
        ui.onNodeWithTag("web-place-action").assertIsDisplayed()
    }

    @Test fun noOtherAppOfThePhoneComesInByTheDoor() {
        val hello = byteArrayOf(5, 1, 0)
        fun stranger(port: Int): ByteArray {
            val (said, asks) = phone.uiAutomation.executeShellCommandRw("timeout 10 nc 127.0.0.1 $port")
            ParcelFileDescriptor.AutoCloseOutputStream(asks).use { it.write(hello) }
            return ParcelFileDescriptor.AutoCloseInputStream(said).use { it.readBytes() }
        }
        // It does reach a port where everybody may come in.
        ServerSocket(0, 1, LOOPBACK).use { open ->
            thread { open.accept().use { it.getOutputStream().write(hello) } }
            assertArrayEquals(hello, stranger(open.localPort))
        }
        runBlocking { PageDoor.forPages { throw LinkException(Failure.Offline) } }.use { door ->
            assertEquals(0, stranger(door.port).size)
            Socket(LOOPBACK, door.port).use { own ->
                own.soTimeout = 5_000
                own.getOutputStream().write(hello)
                assertEquals(5, own.getInputStream().read())
            }
        }
    }

    @Test fun aLinkAsksWhereItOpensAndTheAnswerOfASignInFindsItsPort() {
        val studio = far("studio")
        val link = "https://accounts.example.com/authorize?client_id=moonship&redirect_uri=http%3A%2F%2Flocalhost%3A18085%2Fcallback"
        main { shown = { LinkQuestion(PressedLink(studio.host, link)) {} } }
        for (tag in listOf("link-here", "link-via", "link-copy")) ui.onNodeWithTag(tag).assertIsDisplayed()
        says(words(R.string.link_sign_in, "studio"))
        picture("link")
        val place = FarPlace("localhost", 18085)
        assertTrue(runBlocking(Dispatchers.Main) { app.signIns.lead(studio.host, place) })
        // This computer is not connected, and the browser that comes back shows that in words.
        for (address in listOf("127.0.0.1", "::1")) Socket(address, place.port).use { browser ->
            browser.soTimeout = 10_000
            browser.getOutputStream().write("GET /callback?code=1 HTTP/1.1\r\nHost: localhost\r\n\r\n".toByteArray())
            val page = browser.getInputStream().readBytes().decodeToString()
            assertTrue(page, words(R.string.kit_offline, "studio") in page)
        }
        main { app.signIns.end(studio.host, place) }
        assertThrows(ConnectException::class.java) { Socket("127.0.0.1", place.port) }
    }

    private companion object {
        val LOOPBACK: InetAddress = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))
        const val SEAL = "computer-browser-test"
    }
}
