package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.content.Context
import androidx.core.content.edit
import androidx.webkit.Profile as PageProfile
import androidx.webkit.ProfileStore
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebStorageCompat
import androidx.webkit.WebViewFeature
import com.bgnresearch.moonship.bridge.BrowserProfiles
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PageDoor
import com.bgnresearch.moonship.bridge.PageTrouble
import com.bgnresearch.moonship.bridge.PageWay
import java.util.UUID
import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** Why a page is not there. */
internal sealed interface PageProblem {
    /** For a reason of its own, or of Android's. */
    data class Told(val words: Int) : PageProblem
    /** Its computer got nothing from [place]. */
    data class Lost(val trouble: PageTrouble, val place: WebAddress) : PageProblem
}

/** The one way by which the web views of this app load: out from the computer whose browser is in sight, and by nothing else, for there is no other way they could take.
 * Android has it for the whole app, so the pages of one computer are put away before those of another load. All of it is used by the main thread. */
@SuppressLint("RequiresFeature") // [leadBy] asks for what it takes, and nothing is done before it.
internal object PageHome {
    private class Home(val id: String, val door: PageDoor) {
        /** What the pages of each profile keep here, once one of them was open. */
        val stores = HashMap<String, PageProfile>()
    }

    /** A port at which nobody is. */
    private const val NOWHERE = "http://127.0.0.1:9"

    private val turn = Mutex()
    private var home: Home? = null
    /** All web views ask where the app said, be it at a computer's door or at one where nobody is. */
    private var led = false
    /** Those that have a page. Each window has a browser of its own for a computer. */
    private val browsers = linkedSetOf<WebBrowser>()

    private fun of(id: String) = browsers.filter { it.host.id == id }

    fun came(browser: WebBrowser) { browsers += browser }

    /** Pages of it were closed. What those of Private kept goes with the last of them, and the way with the last of all. */
    fun left(browser: WebBrowser) {
        val id = browser.host.id
        if (of(id).none { one -> one.tabs.any { it.profile == BrowserProfiles.SECRET } }) {
            home?.takeIf { it.id == id }?.stores?.remove(BrowserProfiles.SECRET)?.loads(false)
            PageStore.forgetSecret(browser.host.app, id)
        }
        if (browser.tabs.isNotEmpty()) return
        browsers -= browser
        if (home?.id == id && of(id).isEmpty()) shut()
    }

    /** Whether a web view for [browser] loads by its own computer now. */
    fun leads(browser: WebBrowser) = home?.id == browser.host.id

    /** What its pages of a [profile] keep on this phone. */
    fun store(browser: WebBrowser, profile: String): PageProfile? = home?.takeIf { leads(browser) }?.run {
        stores.getOrPut(profile) { PageStore.of(browser.host.app, id, profile).also { it.loads(true) } }
    }

    /** Chromium writes what they keep down only now and then. */
    fun writeDown(browser: WebBrowser) { home?.takeIf { leads(browser) }?.stores?.values?.forEach { it.cookieManager.flush() } }

    /** Whether what goes on behind the pages may ask. */
    private fun PageProfile.loads(on: Boolean) { serviceWorkerController.serviceWorkerWebSettings.blockNetworkLoads = !on }

    /** Why [place] did not come from its computer, where that is known. */
    fun trouble(browser: WebBrowser, place: WebAddress): PageTrouble? = home?.takeIf { leads(browser) }?.door?.trouble(place.host, place.port)

    /** Once this returns every web view of the app loads by way of [browser]'s computer. [Failure.Unsupported] where this phone's web view cannot be led, or cannot keep the
     * pages of the computers apart. It is never left half done. */
    suspend fun enter(browser: WebBrowser) = turn.withLock { withContext(NonCancellable) { leadBy(browser) } }

    private suspend fun leadBy(browser: WebBrowser) {
        val id = browser.host.id
        if (home?.id == id) return
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE) || !WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE))
            throw LinkException(Failure.Unsupported)
        home?.let { before ->
            of(before.id).forEach(WebBrowser::putAway)
            shut()
        }
        val door = PageDoor.forPages { way(id) }
        var stands = false
        try {
            led = lead("socks5://127.0.0.1:${door.port}")
            if (!led) throw LinkException(Failure.Timeout)
            home = Home(id, door)
            stands = true
        } finally { if (!stands) door.close() }
        // Its page was closed meanwhile.
        if (of(id).isEmpty()) shut()
    }

    /** Before a web view that is no computer's: nothing leads out as long as no computer is entered, whatever a page in it tries beside what the app gives it. */
    suspend fun still() = turn.withLock {
        if (led || !WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) return@withLock
        withContext(NonCancellable) { led = lead(NOWHERE) }
    }

    /** Has all web views ask at [place] on this phone; whether that stands. */
    private suspend fun lead(place: String): Boolean = withTimeoutOrNull(5_000) {
        val config = ProxyConfig.Builder().addProxyRule(place).removeImplicitRules().build()
        suspendCancellableCoroutine<Unit> { ready ->
            ProxyController.getInstance().setProxyOverride(config, Runnable::run) { if (ready.isActive) ready.resume(Unit) }
        }
    } != null

    /** Nothing loads any more until the next one is entered: what still asks finds nobody at the port. */
    private fun shut() {
        val before = home ?: return
        home = null
        // What goes on behind the pages would ask by the next computer's way.
        before.stores.values.forEach { it.loads(false) }
        before.door.close()
    }

    /** Several windows may show the same computer, each with a connection of its own. */
    private suspend fun way(id: String): PageWay = withContext(Dispatchers.Main.immediate) {
        val there = of(id)
        (there.firstOrNull { it.host.online } ?: there.lastOrNull() ?: throw LinkException(Failure.Offline)).way()
    }

    /** All pages of a computer are closed, in every window. */
    fun close(id: String) = of(id).forEach(WebBrowser::close)

    /** Those of one of its profiles are. */
    fun close(id: String, profile: String) {
        of(id).forEach { it.leave(profile) }
        home?.takeIf { it.id == id }?.stores?.remove(profile)?.loads(false)
    }
}

/** What the pages of a computer keep on this phone, such as sign-ins: one set for each profile of its browser, apart from every other one's, from those of the other computers and
 * from the phone's own browser. The name it has on this phone says nothing of the computer. What Private keeps goes with its last page; where Android ended the app before that, soon
 * after the next start. */
@SuppressLint("RequiresFeature") // There is one only where [PageHome] was entered.
internal object PageStore {
    private const val KEY = "pages."
    /** Says that Private kept something here. */
    private const val SECRET = "secret-pages"
    private var swept = false
    /** What Private has for each computer. Its name stands nowhere else. */
    private val secrets = HashMap<String, String>()

    private fun key(id: String, profile: String) = if (profile == BrowserProfiles.STANDARD) KEY + id else "$KEY$id/$profile"

    fun of(app: MoonshipApp, id: String, profile: String = BrowserProfiles.STANDARD): PageProfile {
        sweep(app)
        val file = app.settings.file
        val name = if (profile == BrowserProfiles.SECRET) secrets.getOrPut(id) { UUID.randomUUID().toString().also { file.edit { putBoolean(SECRET, true) } } }
            else file.getString(key(id, profile), null) ?: UUID.randomUUID().toString().also { file.edit { putString(key(id, profile), it) } }
        return ProfileStore.getInstance().getOrCreateProfile(name)
    }

    /** What was still in use when it was to go goes now, and so does what the pages of older versions left behind. */
    private fun sweep(app: MoonshipApp) {
        if (swept) return
        swept = true
        val file = app.settings.file
        val known = file.all.filterKeys { it.startsWith(KEY) }.values
        ProfileStore.getInstance().allProfileNames.filter { it != PageProfile.DEFAULT_PROFILE_NAME && it !in known }.forEach(::drop)
        file.edit { remove(SECRET) }
    }

    /** The app has begun: what Private left as Android ended it goes. */
    fun begin(app: MoonshipApp) {
        if (!app.settings.file.contains(SECRET) || !WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) return
        try { sweep(app) } catch (_: RuntimeException) {
            // This phone has no web view now.
            swept = false
        }
    }

    /** The profiles besides Default whose pages may have left something here. */
    fun kept(app: MoonshipApp, id: String): Set<String> = key(id, "").let { own -> app.settings.file.all.keys.filter { it.startsWith(own) }.mapTo(HashSet()) { it.removePrefix(own) } }

    fun keeps(app: MoonshipApp, id: String, profile: String) = app.settings.file.contains(key(id, profile))

    /** The pages of a computer are closed, and the next one knows nobody, whichever profile it is in. */
    fun clear(app: MoonshipApp, id: String) {
        PageHome.close(id)
        for (profile in kept(app, id) + BrowserProfiles.STANDARD) empty(app, key(id, profile))
    }

    /** The same for one of its profiles. */
    fun clear(app: MoonshipApp, id: String, profile: String) {
        PageHome.close(id, profile)
        empty(app, key(id, profile))
    }

    /** The last page of Private was closed. */
    fun forgetSecret(app: MoonshipApp, id: String) {
        goes(secrets.remove(id) ?: return)
        if (secrets.isEmpty()) app.settings.file.edit { remove(SECRET) }
    }

    private fun empty(app: MoonshipApp, key: String) {
        val name = app.settings.file.getString(key, null) ?: return
        app.settings.file.edit { remove(key) }
        goes(name)
    }

    private fun goes(name: String) = try { drop(name) } catch (_: RuntimeException) {
        // This phone has no web view now. It goes as there is one again.
    }

    private fun drop(name: String) {
        val store = ProfileStore.getInstance()
        try { store.deleteProfile(name) } catch (_: IllegalStateException) {
            // It was used since the app began, and goes once that begins anew: until then there is nothing in it.
            val used = store.getProfile(name) ?: return
            if (WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA)) WebStorageCompat.deleteBrowsingData(used.webStorage) {}
            else {
                used.cookieManager.removeAllCookies(null)
                used.cookieManager.flush()
                used.webStorage.deleteAllData()
            }
        }
    }
}

/** The one whose Moonship the pages of this computer come by: itself, or the computer in between that leads there. */
internal val Computer.leads get() = (if (link?.through != null) hop else null) ?: this

/** What is told where a page, or the answer of a sign-in, did not come from [host]: what is wrong, and what helps. */
internal fun PageTrouble.words(context: Context, host: Computer, place: WebAddress): String {
    val name = visibleText(host.profile.name)
    return when (why) {
        PageTrouble.Why.Away -> context.getString(R.string.kit_offline, name)
        PageTrouble.Why.Older -> context.getString(R.string.web_older, visibleText(host.leads.profile.name))
        PageTrouble.Why.Denied -> context.getString(if (host.app.phone.kind == DeviceKind.Tablet) R.string.web_denied_tablet else R.string.web_denied, name)
        PageTrouble.Why.Closed -> context.getString(R.string.web_closed, name)
        PageTrouble.Why.Unknown -> context.getString(R.string.web_unknown, name, place.host)
        PageTrouble.Why.Silent -> if (place.local) context.getString(R.string.web_load_error) else context.getString(R.string.web_silent, place.authority, name)
        PageTrouble.Why.Said -> said
    }
}
