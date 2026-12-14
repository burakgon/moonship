package com.bgnresearch.moonship

import android.webkit.WebView
import androidx.compose.runtime.*
import androidx.webkit.JavaScriptExecutionException
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import androidx.webkit.WebViewOutcomeReceiver
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import java.util.UUID
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull

/** DevTools is process-wide on Android. Allow it only while this is the
 * sole live WebView. Stop before creating another view, navigation, pause,
 * loss of the tab or a pause of the owning Activity. */
internal object BrowserDebugging {
    private val living = mutableStateSetOf<WebTab>()
    var owner by mutableStateOf<WebTab?>(null)
        private set

    fun created(tab: WebTab) {
        WebView.setWebContentsDebuggingEnabled(false)
        owner = null
        living.add(tab)
    }

    fun allowed(tab: WebTab) = living.singleOrNull() === tab && tab.loadedPage && !tab.browser.privateSession &&
        tab.browser.selected === tab && tab.view?.isAttachedToWindow == true && !tab.browser.host.background

    fun enable(tab: WebTab) {
        if (!allowed(tab)) return
        WebView.setWebContentsDebuggingEnabled(true)
        owner = tab
    }

    fun disable(tab: WebTab) {
        if (owner === tab) {
            WebView.setWebContentsDebuggingEnabled(false)
            owner = null
        }
    }

    fun destroyed(tab: WebTab) {
        disable(tab)
        living.remove(tab)
    }
}

/** Only the isolated main-frame world at this tab's original origin can
 * offer its reply handle. Page scripts have no native methods to call.
 * Measurements run on explicit user action and return untrusted data. */
internal class WebInspector {
    private var reply: JavaScriptReplyProxy? = null
    private var origin = ""
    val isolated get() = WebViewFeature.isFeatureSupported(WebViewFeature.JS_INJECTION_IN_FRAME_AND_WORLD)

    private fun origin(url: String) = WebAddress.parse(url, typed = false)?.let { "${it.scheme}://${it.authority}" }

    fun bind(tab: WebTab, web: WebView, url: String) {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.JS_INJECTION_IN_FRAME_AND_WORLD)) {
            origin = requireNotNull(origin(url))
            val name = "Inspector" + UUID.randomUUID().toString().replace("-", "")
            val world = WebViewCompat.getExecutionWorld(web, name)
            WebViewCompat.addWebMessageListener(web, name, setOf(origin), world) { view, message, source, main, sender ->
                if (view === web && view === tab.view && main && origin(source.toString()) == origin &&
                    message.data == "ready") reply = sender
            }
            WebViewCompat.addJavaScriptOnEvent(web,
                "if (self === top) { self.$name.postMessage('ready') }",
                WebViewCompat.INJECTION_EVENT_DOCUMENT_END, setOf(origin), world)
        }
    }

    fun reset() { reply = null }

    suspend fun measure(web: WebView, expression: String): String = withTimeoutOrNull(5_000) {
        suspendCancellableCoroutine { result ->
            if (WebViewFeature.isFeatureSupported(WebViewFeature.JS_INJECTION_IN_FRAME_AND_WORLD)) {
                val frame = reply
                if (frame == null || web.url?.let(::origin) != origin) {
                    result.resumeWithException(LinkException(Failure.Conflict))
                    return@suspendCancellableCoroutine
                }
                frame.executeJavaScript(expression, object : WebViewOutcomeReceiver<String, JavaScriptExecutionException> {
                    override fun onResult(value: String) { result.resume(value) }
                    override fun onError(error: JavaScriptExecutionException) {
                        result.resumeWithException(LinkException(Failure.CannotRead))
                    }
                })
            } else {
                // Legacy WebView has no isolated execution API. Send only a
                // fixed query and normalize the response before review.
                web.evaluateJavascript(expression) { result.resume(it.orEmpty()) }
            }
        }
    } ?: throw LinkException(Failure.Timeout)
}
