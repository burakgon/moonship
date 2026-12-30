package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.content.Context
import android.content.MutableContextWrapper
import android.graphics.Bitmap
import android.net.http.SslError
import android.os.Bundle
import android.os.Message
import android.view.ViewGroup
import android.webkit.*
import androidx.compose.runtime.*
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.PageTrouble
import java.io.Closeable
import java.util.UUID
import kotlinx.coroutines.CancellationException

/** A page of a computer's browser. Its addresses are those that it has on the computer, and all that it loads comes from there ([PageHome]). It is in one of the profiles of that
 * browser, for good. */
internal class WebTab(
    val browser: WebBrowser, start: WebAddress, settings: SavedPage,
    /** The page that opened this one. */
    val opener: WebTab? = null,
) : Closeable {
    val id: String = UUID.randomUUID().toString()
    private var wrapper: MutableContextWrapper? = null
    private var stopped = false
    private var loaded by mutableStateOf(false)
    private var defaultAgent = ""
    /** What it showed as it was put away, with the way back from there. */
    private var kept: Bundle? = null
    private var seen = false
    var view by mutableStateOf<WebView?>(null)
        private set
    var address by mutableStateOf(start)
        private set
    var title by mutableStateOf("")
        private set
    var problem by mutableStateOf<PageProblem?>(null)
        private set
    var progress by mutableIntStateOf(0)
        private set
    /** There is something of it to look at, also while the next address loads. */
    var drawn by mutableStateOf(false)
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
    val zoom = settings.zoom
    var desktop by mutableStateOf(settings.desktop)
        private set
    val viewport = settings.viewport
    val profile = settings.profile
    /** The person wrote something in it since it came: anew, it would not have that. */
    var written = false
        private set
    val ready get() = !stopped
    val loadedPage get() = ready && view != null && loaded && progress == 100 && problem == null
    /** It did not come because the computer was not there. */
    val waits get() = (problem as? PageProblem.Lost)?.trouble?.why == PageTrouble.Why.Away
    val label get() = title.takeUnless { it.isBlank() || it.startsWith("https://") || it.startsWith("http://") } ?: address.authority

    fun saved(include: Boolean) = SavedPage(address.saved(include), zoom, viewport, desktop, profile)

    fun navigate(target: WebAddress): Boolean {
        if (stopped) return false
        address = target
        problem = null
        progress = 0
        kept = null
        view?.loadUrl(target.url)
        return true
    }

    private fun title(value: String?) {
        title = value.orEmpty().trim().take(256).filterNot { it.isISOControl() || it.code in 0x202a..0x202e }
    }

    /** The place of a web view's address, also of one that is longer than an address may be here. */
    private fun place(url: String?): WebAddress? = url?.let {
        WebAddress.parse(it, typed = false) ?: WebAddress.parse(it.substringBefore('#').substringBefore('?'), typed = false)
    }

    private fun observe(web: WebView) {
        if (view !== web || stopped) return
        back = web.canGoBack()
        next = web.canGoForward()
        val current = place(web.url) ?: return
        if (current.url != address.url) address = current
    }

    private fun fails(why: PageProblem) {
        progress = 100
        loaded = false
        drawn = false
        problem = why
    }

    private inner class Navigation : WebViewClient() {
        /** What was refused for its certificate. */
        private var refused: String? = null

        override fun shouldOverrideUrlLoading(web: WebView, request: WebResourceRequest): Boolean {
            if (view !== web || stopped) return true
            val url = request.url
            return when (url.scheme?.lowercase()) {
                "http", "https" -> url.encodedUserInfo != null
                "about", "blob", "data" -> false
                // A letter, a number, a place: these belong to the phone's own apps. No other program is run by what a page says.
                "mailto", "tel", "sms", "smsto", "geo" -> {
                    if (request.hasGesture() && !web.context.opens(url.toString())) browser.host.notice = R.string.terminal_link_unavailable
                    true
                }
                else -> true
            }
        }

        override fun doUpdateVisitedHistory(web: WebView, url: String?, isReload: Boolean) { observe(web) }

        override fun onPageStarted(web: WebView, url: String?, favicon: Bitmap?) {
            if (stopped || view !== web) return
            loaded = false
            written = false
            refused = null
            revision++
            clearMatches()
            title = ""
            progress = 0
            problem = null
            observe(web)
        }

        override fun onPageCommitVisible(web: WebView, url: String?) {
            if (view === web && problem == null) drawn = true
        }

        override fun onPageFinished(web: WebView, url: String?) {
            if (stopped || view !== web || url == null) return
            // Chromium ends a page without a word where it was the page itself, and not something that it loads.
            if (url == refused) return fails(PageProblem.Told(R.string.web_tls_error))
            observe(web)
            web.postVisualStateCallback(revision.toLong(), object : WebView.VisualStateCallback() {
                override fun onComplete(requestId: Long) {
                    if (view === web && !stopped && problem == null && requestId == revision.toLong()) {
                        title(web.title)
                        loaded = true
                        drawn = true
                        progress = 100
                    }
                }
            })
        }

        override fun onReceivedError(web: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (view !== web || stopped || !request.isForMainFrame) return
            val from = place(request.url.toString()) ?: address
            val why = PageHome.trouble(browser, from)
            fails(if (error.errorCode == ERROR_FAILED_SSL_HANDSHAKE) PageProblem.Told(R.string.web_tls_error)
                else if (why != null) PageProblem.Lost(why, from) else PageProblem.Told(R.string.web_load_error))
        }

        override fun onReceivedSslError(web: WebView, handler: SslErrorHandler, error: SslError) {
            handler.cancel()
            refused = error.url
        }

        override fun onFormResubmission(web: WebView, dontResend: Message, resend: Message) { dontResend.sendToTarget() }

        override fun onRenderProcessGone(web: WebView, detail: RenderProcessGoneDetail): Boolean {
            if (view === web) {
                destroy()
                problem = PageProblem.Told(R.string.web_process_gone)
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
        override fun onCreateWindow(web: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message): Boolean {
            val window = resultMsg.obj as? WebView.WebViewTransport
            if (view !== web || stopped || !isUserGesture || window == null) return false
            window.webView = browser.window(this@WebTab, wrapper?.baseContext ?: web.context) ?: return false
            resultMsg.sendToTarget()
            return true
        }
        override fun onCloseWindow(web: WebView) { if (view === web) browser.remove(this@WebTab) }
        override fun onPermissionRequest(request: PermissionRequest) { request.deny() }
        override fun onConsoleMessage(consoleMessage: ConsoleMessage) = true
    }

    private fun configureAgent(web: WebView) {
        web.settings.userAgentString = if (!desktop) defaultAgent else defaultAgent
            .replaceFirst(Regex("\\([^)]*\\)"), "(X11; Linux x86_64)").replace(" Mobile", "")
    }

    /** The page is in sight: its web view is made once all that it loads goes by its computer, and has what it showed before it was put away. */
    suspend fun create(context: Context) {
        if (stopped || view != null || problem != null) return
        try {
            PageHome.enter(browser)
            if (stopped || view != null) return
            val web = make(context)
            val before = kept
            kept = null
            if (before == null || web.restoreState(before) == null) web.loadUrl(address.url)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            destroy()
            problem = PageProblem.Told(if (error is RuntimeException || error.failure() == Failure.Unsupported) R.string.web_missing else R.string.web_load_error)
        }
    }

    /** The web view of a page that another one opens, which fills it: with an address, or with what it writes there itself. */
    fun window(context: Context): WebView? = try { make(context).also { drawn = true } } catch (_: RuntimeException) {
        destroy()
        null
    }

    /** Scripts stay inside Chromium: no native methods, content provider, file URL or media grant. */
    @SuppressLint("SetJavaScriptEnabled", "RequiresFeature")
    private fun make(context: Context): WebView {
        val base = MutableContextWrapper(context)
        val web = WebView(base)
        wrapper = base
        view = web
        WebViewCompat.setProfile(web, checkNotNull(PageHome.store(browser, profile)).name)
        web.settings.apply {
            allowFileAccess = false
            allowContentAccess = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            setGeolocationEnabled(false)
            safeBrowsingEnabled = true
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(true)
            javaScriptEnabled = true
            domStorageEnabled = true
            textZoom = (zoom * 100).toInt()
            mediaPlaybackRequiresUserGesture = true
            builtInZoomControls = true
            displayZoomControls = false
            useWideViewPort = true
            loadWithOverviewMode = true
        }
        // What tells of the person's own writing. A page finds nothing of it.
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER))
            WebViewCompat.addWebMessageListener(web, PEN, setOf("*")) { from, _, _, _, _ -> if (view === from) written = true }
        // A call from one browser to another takes no proxy: it would go over the phone's own network.
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) WebViewCompat.addDocumentStartJavaScript(web, """
            delete window.RTCPeerConnection; delete window.webkitRTCPeerConnection;
            (pen => { delete window.$PEN; if (pen) addEventListener('input', event => { if (event.isTrusted) pen.postMessage('written') }, true) })(window.$PEN)
        """, setOf("*"))
        defaultAgent = web.settings.userAgentString
        configureAgent(web)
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
        return web
    }

    fun attach(context: Context) {
        if (stopped) return
        seen = true
        wrapper?.baseContext = context
        view?.onResume()
    }

    fun pause() {
        seen = false
        view?.onPause()
        wrapper?.let { it.baseContext = it.applicationContext }
    }

    fun refresh() {
        if (stopped) return
        problem = null
        loaded = false
        progress = 0
        // One without a web view gets it as it is seen.
        view?.reload()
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

    fun desktopMode(value: Boolean) {
        if (!ready || value == desktop) return
        desktop = value
        view?.let(::configureAgent)
    }

    /** The pages of another computer load now, and it comes back as it is seen again. */
    fun putAway() {
        val web = view ?: return
        val looked = seen
        kept = Bundle().takeIf { web.saveState(it) != null }
        destroy()
        // Another window did that while this one is looked at: here a person says when it is to come back, or the two would take the way from each other for ever.
        if (looked && problem == null) problem = PageProblem.Told(R.string.web_process_gone)
    }

    private fun destroy() {
        val web = view ?: return
        view = null
        loaded = false
        drawn = false
        revision++
        (web.parent as? ViewGroup)?.removeView(web)
        web.destroy()
        wrapper = null
    }

    override fun close() {
        if (stopped) return
        stopped = true
        kept = null
        destroy()
    }

    private companion object { const val PEN = "moonshipPen" }
}
