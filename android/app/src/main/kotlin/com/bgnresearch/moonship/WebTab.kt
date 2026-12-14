package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.content.Context
import android.content.MutableContextWrapper
import android.graphics.Bitmap
import android.view.View
import android.view.ViewGroup
import android.webkit.*
import androidx.compose.runtime.*
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.ByteArrayInputStream
import java.io.Closeable
import java.util.UUID

/** Most WebView releases support disposable, independent profiles. Never
 * retrieve an old profile. If the app died, remove leftover page profiles
 * on the next browser launch. The legacy fallback disables web storage. */
private object TabProfiles {
    private const val PREFIX = "moonship_tab_"
    private var initialized = false

    fun bind(web: WebView, id: String): Boolean {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            if (!initialized) {
                val names = ProfileStore.getInstance().allProfileNames
                for (name in names) if (name.startsWith(PREFIX)) drop(name.removePrefix(PREFIX))
                initialized = true
            }
            WebViewCompat.setProfile(web, PREFIX + id)
            return true
        }
        CookieManager.getInstance().setAcceptCookie(false)
        return false
    }

    fun drop(id: String) {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            try {
                ProfileStore.getInstance().deleteProfile(PREFIX + id)
            } catch (_: IllegalStateException) {
                // Chromium may still have a reference to a destroyed view.
                // The next process clears this unique profile before use.
            }
        }
    }
}

internal class WebTab(
    val browser: WebBrowser, private val original: WebAddress, val port: WebPort?, settings: SavedPage,
) : Closeable {
    val id: String = UUID.randomUUID().toString()
    val inspector = WebInspector()
    private var profile: String? = null
    private var wrapper: MutableContextWrapper? = null
    @Volatile private var stopped = false
    private var loaded by mutableStateOf(false)
    private var defaultAgent = ""
    var view by mutableStateOf<WebView?>(null)
        private set
    var address by mutableStateOf(original)
        private set
    var title by mutableStateOf("")
        private set
    var problem by mutableStateOf<Int?>(null)
        private set
    var progress by mutableIntStateOf(0)
        private set
    var back by mutableStateOf(false)
        private set
    var next by mutableStateOf(false)
        private set
    var revision by mutableIntStateOf(0)
        private set
    var finding by mutableStateOf("")
        private set
    var match by mutableIntStateOf(0)
        private set
    var matches by mutableIntStateOf(0)
        private set
    var zoom by mutableFloatStateOf(settings.zoom)
        private set
    var desktop by mutableStateOf(settings.desktop)
        private set
    var viewport by mutableIntStateOf(settings.viewport)
        private set
    val ready get() = !stopped && (port == null || port.active)
    val loadedPage get() = ready && view != null && loaded && progress == 100 && problem == null
    val label get() = title.takeUnless { it.isBlank() || it.startsWith("https://") || it.startsWith("http://") } ?: address.authority

    fun saved(include: Boolean) = SavedPage(address.saved(include), zoom, viewport, desktop)

    private fun resolve(url: String): WebAddress? {
        if (stopped) return null
        val target = WebAddress.parse(url, typed = false) ?: return null
        if (!target.local) return target.takeIf { it.tls && !browser.privateSession }
        val link = port?.link ?: return null
        if (!link.active || target.host != link.localHost || target.port != link.localPort ||
            target.scheme != original.scheme) return null
        return target.display(original)
    }

    private fun route(target: WebAddress): String? {
        if (target.local) {
            val forward = port?.link ?: return null
            if (!forward.active || target.tls != original.tls || target.port != original.port ||
                target.ipv6 != original.ipv6 || target.host != original.host) return null
            return target.via(forward.localHost, forward.localPort)
        }
        return target.url.takeIf { target.tls && port == null && !browser.privateSession }
    }

    fun navigate(target: WebAddress): Boolean {
        if (!ready) return false
        val url = route(target) ?: return false
        address = target
        problem = null
        progress = 0
        view?.loadUrl(url)
        return true
    }

    private fun title(value: String?) {
        val text = value.orEmpty().trim().take(256).filterNot { it.isISOControl() || it.code in 0x202a..0x202e }
        title = if (port != null) text.replace("${port.link.localHost}:${port.local}", original.authority) else text
    }

    private fun observe(web: WebView) {
        if (view !== web || stopped) return
        back = web.canGoBack()
        next = web.canGoForward()
        val current = web.url?.let(::resolve) ?: return
        if (current.url != address.url) address = current
    }

    private inner class Navigation : WebViewClient() {
        override fun shouldOverrideUrlLoading(web: WebView, request: WebResourceRequest): Boolean {
            val url = request.url.toString()
            if (view !== web || stopped) return true
            if (resolve(url) != null) return false
            if (request.isForMainFrame && request.hasGesture() && !browser.privateSession && browser.selected === this@WebTab) {
                val site = WebAddress.parse(url, typed = false)
                if (site?.local == true) browser.newLink = site
            }
            return true
        }

        override fun shouldInterceptRequest(web: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url
            if (!stopped && (resolve(url.toString()) != null ||
                !request.isForMainFrame && url.scheme in listOf("data", "blob", "about"))) return null
            return WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", emptyMap(), ByteArrayInputStream(ByteArray(0)))
        }

        override fun doUpdateVisitedHistory(web: WebView, url: String?, isReload: Boolean) { observe(web) }

        override fun onPageStarted(web: WebView, url: String?, favicon: Bitmap?) {
            if (stopped || view !== web) return
            loaded = false
            BrowserDebugging.disable(this@WebTab)
            inspector.reset()
            revision++
            clearMatches()
            title = ""
            progress = 0
            problem = null
            observe(web)
        }

        override fun onPageFinished(web: WebView, url: String?) {
            if (stopped || view !== web || url == null || resolve(url) == null) return
            observe(web)
            web.postVisualStateCallback(revision.toLong(), object : WebView.VisualStateCallback() {
                override fun onComplete(requestId: Long) {
                    if (view === web && !stopped && requestId == revision.toLong()) {
                        title(web.title)
                        loaded = true
                        progress = 100
                    }
                }
            })
        }

        override fun onReceivedError(web: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (view === web && !stopped && request.isForMainFrame) {
                progress = 100
                loaded = false
                problem = if (error.errorCode == ERROR_FAILED_SSL_HANDSHAKE) R.string.web_tls_error else R.string.web_load_error
            }
        }

        override fun onFormResubmission(web: WebView, dontResend: android.os.Message, resend: android.os.Message) {
            dontResend.sendToTarget()
        }

        override fun onRenderProcessGone(web: WebView, detail: RenderProcessGoneDetail): Boolean {
            if (view === web) {
                problem = R.string.web_process_gone
                destroy()
            }
            return true
        }
    }

    private inner class Chrome : WebChromeClient() {
        override fun onProgressChanged(web: WebView, value: Int) {
            if (view === web && !stopped) progress = value.coerceIn(0, 100)
        }
        override fun onReceivedTitle(web: WebView, value: String?) {
            if (view !== web || stopped) return
            title(value)
            observe(web)
        }
        override fun onPermissionRequest(request: PermissionRequest) { request.deny() }
        override fun onConsoleMessage(consoleMessage: ConsoleMessage) = true
    }

    private fun configureAgent(web: WebView) {
        web.settings.userAgentString = if (!desktop) defaultAgent else defaultAgent
            .replaceFirst(Regex("\\([^)]*\\)"), "(X11; Linux x86_64)").replace(" Mobile", "")
    }

    /** The preview is a browser. Scripts stay inside Chromium. No native
     * methods, content provider, file URL, media grant or password store. */
    @SuppressLint("SetJavaScriptEnabled")
    fun create(context: Context) {
        if (!ready || view != null || problem != null) return
        val url = route(address) ?: return
        val base = MutableContextWrapper(context)
        wrapper = base
        try {
            val web = WebView(base)
            val name = UUID.randomUUID().toString().replace("-", "")
            view = web
            BrowserDebugging.created(this)
            val separate = TabProfiles.bind(web, name)
            if (separate) profile = name
            web.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
            web.settings.apply {
                allowFileAccess = false
                allowContentAccess = false
                mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                setGeolocationEnabled(false)
                safeBrowsingEnabled = true
                javaScriptCanOpenWindowsAutomatically = false
                javaScriptEnabled = true
                domStorageEnabled = separate
                textZoom = (zoom * 100).toInt()
                cacheMode = WebSettings.LOAD_NO_CACHE
                mediaPlaybackRequiresUserGesture = true
                builtInZoomControls = true
                displayZoomControls = false
                useWideViewPort = true
                loadWithOverviewMode = true
            }
            defaultAgent = web.settings.userAgentString
            configureAgent(web)
            inspector.bind(this, web, url)
            web.webViewClient = Navigation()
            web.webChromeClient = Chrome()
            web.setDownloadListener { _, _, _, _, _ -> browser.host.notice = R.string.web_download }
            web.setFindListener { current, count, _ ->
                if (view === web && finding.isNotBlank()) {
                    matches = count
                    match = if (count == 0) 0 else current + 1
                }
            }
            web.setInitialScale(0)
            web.loadUrl(url)
        } catch (_: RuntimeException) {
            destroy()
            problem = R.string.web_missing
        }
    }

    fun attach(context: Context) {
        if (ready) {
            wrapper?.baseContext = context
            view?.onResume()
        }
    }

    fun pause() {
        BrowserDebugging.disable(this)
        view?.onPause()
        wrapper?.let { it.baseContext = it.applicationContext }
    }

    fun refresh() {
        if (!ready) return
        val web = view
        problem = null
        if (web == null) revision++ else web.reload()
    }

    fun previous() { if (ready && back) view?.goBack() }
    fun forward() { if (ready && next) view?.goForward() }

    fun find(value: String) {
        finding = value
        if (value.isBlank()) clearMatches() else view?.findAllAsync(value)
    }

    fun clearMatches() {
        finding = ""
        matches = 0
        match = 0
        view?.clearMatches()
    }

    fun scale(value: Float) {
        val requested = value.coerceIn(0.5f, 3f)
        if (requested != zoom) {
            zoom = requested
            view?.settings?.textZoom = (requested * 100).toInt()
        }
    }

    fun width(value: Int) {
        if (value == 0 || value in 240..2048) viewport = value
    }

    fun desktopMode(value: Boolean) {
        if (!ready || value == desktop) return
        desktop = value
        view?.let(::configureAgent)
    }

    private fun destroy() {
        val web = view ?: return
        BrowserDebugging.destroyed(this)
        inspector.reset()
        view = null
        loaded = false
        revision++
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
        wrapper = null
        profile?.let(TabProfiles::drop)
        profile = null
    }

    fun expire() {
        problem = R.string.web_ended
        close()
    }

    override fun close() {
        if (stopped) return
        stopped = true
        destroy()
        port?.close()
    }
}
