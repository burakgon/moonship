package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.content.Context
import android.content.MutableContextWrapper
import android.graphics.Rect
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.os.SystemClock
import android.view.ContextThemeWrapper
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityManager
import android.webkit.ConsoleMessage
import android.webkit.GeolocationPermissions
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import androidx.webkit.WebViewMediaIntegrityApiStatusConfig
import androidx.webkit.WebViewRenderProcess
import androidx.webkit.WebViewRenderProcessClient
import java.io.ByteArrayInputStream
import java.security.SecureRandom
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** A page of an answer as its computer gave it: whole, with its policy and its pictures in it. */
internal class VisualPage(
    /** Another one where the page changed. */
    val stamp: String,
    /** The document. */
    val html: String,
    /** Whether a script runs in it. */
    val runs: Boolean = true,
    /** It has a picture of its computer in it: nothing is loaded for it, and nothing runs. */
    val sealed: Boolean = false,
    /** Where its file lies on its computer. */
    val path: String? = null,
)

/** What holds the page of an answer in, and what is asked of it: all of it without a web view, so that each can be tried by itself. */
internal object PageWalls {
    /** Where the web view's own document is: a place that is nowhere, and that nobody can be asked for. */
    const val HOME = "https://page.moonship.invalid/"
    const val PORT = "moonshipPage"
    /** What an app's page may ask of a phone, and this one may not. */
    private val NONE = listOf("accelerometer", "ambient-light-sensor", "autoplay", "bluetooth", "browsing-topics", "camera", "clipboard-read", "clipboard-write", "compute-pressure", "display-capture",
        "encrypted-media", "fullscreen", "gamepad", "geolocation", "gyroscope", "hid", "identity-credentials-get", "idle-detection", "local-fonts", "magnetometer", "microphone", "midi", "nfc", "payment",
        "picture-in-picture", "publickey-credentials-create", "publickey-credentials-get", "screen-wake-lock", "serial", "speaker-selection", "storage-access", "usb", "web-share", "window-management", "xr-spatial-tracking")

    /** What may be loaded for [page], and into [frames]. It holds beside the page's own policy, whatever that says. */
    private fun policy(page: VisualPage, frames: String): String {
        val from = if (page.sealed) "data: blob:" else "data: blob: " + PageNet.PLACES.joinToString(" ") { "https://$it" }
        val scripts = if (page.runs && !page.sealed) "'unsafe-inline' $from" else "'none'"
        return "default-src 'none'; script-src $scripts; style-src 'unsafe-inline' $from; font-src $from; img-src $from; connect-src 'none'; frame-src $frames; child-src 'none'; worker-src 'none'; " +
            "object-src 'none'; media-src 'none'; manifest-src 'none'; form-action 'none'; base-uri 'none'"
    }

    /** What the web view's own document comes with, for the [page] that is to stand in it: that has all of it from there. */
    fun headers(page: VisualPage): Map<String, String> {
        return mapOf(
            // Where a page would go itself, its frame asks for that and is given nothing, so that it stays as it is. Refused here, it would be gone, with a page of the web view's in its place.
            "Content-Security-Policy" to "sandbox allow-scripts; " + policy(page, "https: http:"),
            "Permissions-Policy" to NONE.joinToString(", ") { "$it=()" },
            "Referrer-Policy" to "no-referrer",
            "X-DNS-Prefetch-Control" to "off",
            "X-Content-Type-Options" to "nosniff",
            "Cache-Control" to "no-store",
        )
    }

    /** The web view's own document. Nothing is in it but a frame, and in that stands the page [html], drawn as the [look] says from its first picture on. It is never the web view's own document
     * itself: in a frame with `sandbox` a page belongs to nobody, and a stranger to it is each frame that it makes, so that it gets nothing out of a new window there that was taken out of its own. */
    fun document(page: VisualPage, look: PageLook) = "<!doctype html>\n<html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><style>html,body{margin:0;height:100%;overflow:hidden}" +
        "iframe{display:block;border:0;width:100%;height:100%}</style><style id=\"$AROUND\">${around(look)}</style></head><body><iframe sandbox=\"allow-scripts\" srcdoc=\"" +
        walled(page, look.colors).replace("&", "&amp;").replace("\"", "&quot;") + "\"></iframe></body></html>"

    private const val AROUND = "around"
    /** The page's frame is as light or dark as the page: what that asks of the system goes by it. */
    private fun around(look: PageLook) = "html{background:#%06x}iframe{color-scheme:%s}".format(look.ground and 0xffffff, if (look.dark) "dark" else "light")
    /** The web view's own document goes along with another [look]. */
    fun goesAlong(look: PageLook) = "document.getElementById(\"$AROUND\").textContent=${JSONObject.quote(around(look))}"

    /** [page] with these [colors], and with the policy that a page has here before all that is in it: no frame of it goes anywhere. */
    fun walled(page: VisualPage, colors: String): String {
        val html = colored(page.html, colors)
        val own = "<meta http-equiv=\"Content-Security-Policy\" content=\"${policy(page, "'none'")}\">"
        val head = html.indexOf("<head>")
        return if (head in 0..200) html.substring(0, head + 6) + own + html.substring(head + 6) else "<!doctype html>$own$html"
    }

    /** [html] with these [colors]. */
    fun colored(html: String, colors: String): String {
        val open = "<style id=\"${PageColors.THEME}\">"
        val from = html.indexOf(open).takeIf { it >= 0 } ?: return html
        val end = html.indexOf("</style>", from).takeIf { it >= 0 } ?: return html
        return html.substring(0, from + open.length) + colors + html.substring(end)
    }

    // What the app says to a page, by one letter: whether it hears, other colours, that it is to keep in mind how far it is scrolled, and to go there again.
    const val HEARS = "h"
    const val COLORS = "c"
    const val KEEPS = "k"
    const val BACK = "b"
    /** With how far down, in the page's own measure: it stands there at once, with no bar beside it, until it goes back. */
    const val STANDS = "s"

    /** Runs at the start of each document, before anything of the page does: what only this may say to the app is out of the page's reach by then, and so are calls to other browsers, for which
     * no policy has a word. In the page's own frame, and in none that the page makes, it goes on: it says how high the page is at which width, which parts of it a finger moves, each with its
     * place and the ways it can still go, and which link was pressed by a person. What it says has the [key], by which the app knows it from what a frame would say of itself; and what it goes by
     * was taken before the page could put something else in its place. */
    fun first(key: String) = """(()=>{
const port=self.$PORT;try{delete self.$PORT}catch{}
for(const name of["RTCPeerConnection","webkitRTCPeerConnection","android"])try{Object.defineProperty(self,name,{value:undefined})}catch{}
if(self===self.top||self.parent!==self.top||!port)return;
const post=port.postMessage.bind(port),say=words=>post('{"key":"$key",'+words+"}"),write=JSON.stringify,doc=document,frame=self.requestAnimationFrame.bind(self),after=self.setTimeout.bind(self),
 how=self.getComputedStyle.bind(self),go=self.scrollTo.bind(self),Address=self.URL,{ceil,round,min,max,abs}=Math;
let told=0,width=0,box=0,out=0,due=false,seeks=false,parts="",at=0;
say('"here":1');
port.addEventListener("message",event=>{const words=event.data,own=doc.getElementById("${PageColors.THEME}");
 if(words==="$HEARS")say('"hears":1');else if(words[0]==="$COLORS"){if(own)own.textContent=words.slice(1)}else if(words==="$KEEPS")at=self.scrollY;
 else if(words[0]==="$STANDS"){doc.documentElement.style.scrollbarWidth="none";go({left:0,top:+words.slice(1),behavior:"instant"})}
 else if(words==="$BACK"){doc.documentElement.style.scrollbarWidth="";const goes=()=>go(0,at);goes();self.addEventListener("resize",goes,{once:true});after(()=>self.removeEventListener("resize",goes),1500)}});
const measure=()=>{due=false;const all=doc.documentElement;if(!all||!doc.body)return;
 const high=ceil(all.getBoundingClientRect().height-.1),whole=all.scrollHeight,wide=round(self.innerWidth);
 if(whole>self.innerHeight&&whole>high)out=whole;else if(high!==box)out=0;
 box=high;const next=max(high,out);if(next!==told||wide!==width){told=next;width=wide;say('"high":'+next+',"wide":'+wide)}seek()};
const later=()=>{if(!due){due=true;frame(measure)}};
const moves=(one,wide,high,style)=>{const x=/auto|scroll|overlay/.test(style.overflowX)&&wide>1,y=/auto|scroll|overlay/.test(style.overflowY)&&high>1;
 return(y&&one.scrollTop>1?1:0)|(y&&one.scrollTop<high-1?2:0)|(x&&abs(one.scrollLeft)>1?4:0)|(x&&abs(one.scrollLeft)<wide-1?8:0)};
const find=()=>{seeks=false;const all=doc.documentElement;if(!all)return;let found="",many=0;const w=self.innerWidth,h=self.innerHeight;
 const add=(r,ways)=>{const x=max(0,r.left),y=max(0,r.top),right=min(w,r.right),low=min(h,r.bottom);
  if(ways&&right>x&&low>y&&many<40){many++;found+=(found?",[":"[")+round(x)+","+round(y)+","+round(right-x)+","+round(low-y)+","+round(ways)+"]"}};
 const top=all.scrollHeight-h;if(top>1)add({left:0,top:0,right:w,bottom:h},(self.scrollY>1?1:0)|(self.scrollY<top-1?2:0));
 const every=doc.body?doc.body.querySelectorAll("*"):[];
 if(every.length<20000)for(const one of every){if(one.localName==="input"){if(one.type==="range")add(one.getBoundingClientRect(),12);continue}
  const wide=one.scrollWidth-one.clientWidth,high=one.scrollHeight-one.clientHeight;if(wide<=1&&high<=1||!one.clientHeight)continue;
  const ways=moves(one,wide,high,how(one));if(ways)add(one.getBoundingClientRect(),ways)}
 if(found!==parts){parts=found;say('"parts":['+found+"]")}};
const seek=()=>{if(!seeks){seeks=true;after(find,150)}};
self.addEventListener("pagehide",()=>say('"leaves":1'));
self.addEventListener("scroll",seek,{capture:true,passive:true});
self.addEventListener("resize",later);self.addEventListener("load",later,true);self.addEventListener("error",later,true);self.addEventListener("toggle",later,true);
const within=to=>{const place=to.href.split("#")[0];return to.href.includes("#")&&(place===doc.baseURI.split("#")[0]||place===self.location.href.split("#")[0])};
self.addEventListener("click",event=>{if(event.defaultPrevented)return;
 for(const one of event.composedPath()){if(one.localName!=="a"||typeof one.href!=="string")continue;let to;try{to=new Address(one.href,doc.baseURI)}catch{return}if(!within(to))return;
  event.preventDefault();const part=to.hash.slice(1);let name=part;try{name=decodeURIComponent(part)}catch{}const own=part?doc.getElementById(part)||doc.getElementById(name)||doc.getElementsByName(name)[0]:null;
  if(own)own.scrollIntoView();else if(!part||name.toLowerCase()==="top")go(0,0);return}});
self.addEventListener("click",event=>{if(!event.isTrusted)return;
 for(const one of event.composedPath()){if(one.localName!=="a"&&one.localName!=="area")continue;const said=one.href&&(one.href.baseVal??one.href);if(typeof said!=="string"||!said)continue;
  let to;try{to=new Address(said,doc.baseURI)}catch{event.preventDefault();return}
  if(within(to))return;
  event.preventDefault();const leads=to.href;if(typeof leads==="string"&&(to.protocol==="https:"||to.protocol==="http:")&&to.origin!==new Address("$HOME").origin)say('"to":'+write(leads));return}},true);
const watch=()=>{const all=doc.documentElement;if(!all||!doc.body)return false;const sizes=new ResizeObserver(later);sizes.observe(all);sizes.observe(doc.body);
 new MutationObserver(later).observe(all,{childList:true,subtree:true,characterData:true});try{doc.fonts.ready.then(later)}catch{}later();return true};
if(!watch()){const first=new MutationObserver(()=>{if(watch())first.disconnect()});first.observe(doc,{childList:true,subtree:true})}
})()"""
}

/** A part of a page that a finger moves: its place in the page, and the ways that what is in it can still be drawn. */
internal data class PagePart(val left: Float, val top: Float, val right: Float, val bottom: Float, private val ways: Int) {
    fun has(x: Float, y: Float) = x in left..right && y in top..bottom
    /** Whether a finger that went so far across and down moves it. */
    fun goes(across: Float, down: Float) = ways and (if (abs(down) > abs(across)) { if (down > 0) UP else DOWN } else if (across > 0) LEFT else RIGHT) != 0
    /** Whether one that goes up or down may be meant for it. */
    val upright get() = ways and (UP or DOWN) != 0

    companion object {
        /** What lies over it, under it and at its sides is out of sight. */
        private const val UP = 1
        private const val DOWN = 2
        private const val LEFT = 4
        private const val RIGHT = 8

        fun of(told: JSONArray): List<PagePart> = (0 until told.length()).mapNotNull { at ->
            val one = told.optJSONArray(at)?.takeIf { it.length() == 5 } ?: return@mapNotNull null
            fun number(of: Int) = one.optDouble(of, 0.0).toFloat()
            PagePart(number(0), number(1), number(0) + number(2), number(1) + number(3), one.optInt(4))
        }
    }
}

/** How high a page stands in its answer, in dp, of what it tells of itself: at least [LEAST] and at most [MOST], after which it scrolls in itself. One that grows by its own height, or that
 * goes back and forth, is held where it is until it rests. All times in ms. */
internal class PageHeight {
    var high: Int? = null
        private set
    /** How wide it is there. */
    var wide: Int? = null
        private set
    private val changes = ArrayDeque<Long>()
    private var grew = 0
    private var last = 0L

    /** It says that it is [told] high where it is so [wide]; whether it takes another height by that. */
    fun takes(told: Int, wide: Int, now: Long): Boolean {
        if (wide != this.wide) {
            // Its lines break elsewhere: that is no growth of its own.
            this.wide = wide
            high = null
            changes.clear()
        }
        val next = told.coerceIn(LEAST, MOST)
        val before = high
        if (next == before) return false
        while (changes.isNotEmpty() && now - changes.first() > 2_000) changes.removeFirst()
        val grows = before != null && next > before
        grew = if (grows && now - last <= 500) grew + 1 else if (grows) 1 else if (before == null) 0 else grew
        last = now
        if (grows && grew > GROWTHS || !grows && before != null && changes.size > CHANGES) return false
        if (!grows) grew = 0
        changes += now
        high = next
        return true
    }

    companion object {
        /** So high a page is taken to be until it says so itself. */
        const val USUAL = 160
        const val LEAST = 80
        const val MOST = 1_600
        /** So often in a row it may grow, each time within half a second, and so often change at all within two. */
        const val GROWTHS = 10
        const val CHANGES = 24
    }
}

/** How a page is drawn: with the app's colours, on this ground, light or dark, and with letters so much larger than usual, in percent. */
internal data class PageLook(val colors: String, val ground: Int, val dark: Boolean, val letters: Int)

/** A web view that shows one page of an answer and nothing else. The page is not to be trusted: whatever it tries, it loads only what [PageNet] has for it, goes nowhere, opens nothing,
 * keeps nothing, and hears nothing of the app. What it says is how high it is, which parts of it move, and which link a person pressed. The main thread has it. */
@SuppressLint("SetJavaScriptEnabled", "RequiresFeature", "UnsafeOptInUsageError") // None is made where [begins] says no, and each switch is asked for before it is used.
internal class PageWeb(context: Context, val page: VisualPage, private val net: PageNet, look: PageLook, /** It has a screen of its own, scrolls in that and comes closer. */ private val large: Boolean = false) {
    private val base = MutableContextWrapper(themed(context, look.dark))
    private val height = PageHeight()
    /** How high it is, in dp, once it said so, and how wide it is there. */
    var high by mutableStateOf<Int?>(null)
        private set
    var wide by mutableIntStateOf(0)
        private set
    /** Follows a link that a person pressed in it, for as long as it stands on a screen. */
    var link: ((String) -> Unit)? = null
    /** So high it is by its own word, also where that is more than may stand in an answer, in dp. */
    var tall = 0
        private set
    /** The first of it is painted. */
    var drawn by mutableStateOf(false)
        private set
    /** All of it is loaded, and has been as high as it is for a moment. */
    var settled by mutableStateOf(false)
        private set
    private var loaded = false
    private val hand = Handler(Looper.getMainLooper())
    private val settles = Runnable { settled = true }
    /** Its process ended, or does nothing any more: nothing comes of it. */
    var stopped by mutableStateOf(false)
        private set
    /** Nobody saw it as it stopped: the phone had a better use for its memory, and it is not to blame. */
    var spared = false
        private set
    private var rests = false
    /** The parts of it that a finger moves, in its own measure. */
    var parts: List<PagePart> = emptyList()
        private set
    var look = look
        private set
    private val began = look
    /** Put together where it is asked for, on a thread of the web view's own: with its pictures in it, a page may be long. */
    private val document by lazy { PageWalls.document(page, began).encodeToByteArray() }
    private val given = AtomicBoolean()
    /** By this the app knows what its own script says: no page can say it. */
    private val key = ByteArray(16).also(SecureRandom()::nextBytes).joinToString("") { "%02x".format(it) }
    /** Leads to the page's frame, once its document began. */
    private var reply: JavaScriptReplyProxy? = null
    /** When its document began lately: one may load itself anew, but not all the time. */
    private val starts = ArrayDeque<Long>()
    private val left = Runnable { end() }
    private var pressed = 0L
    /** When a finger or a key was at it last, by [SystemClock.uptimeMillis]. */
    var touched = 0L
        private set
    private val reader = context.getSystemService(AccessibilityManager::class.java)

    /** What is on the screen. A page takes the keys once a finger or a key came to it, and not by itself. */
    val view: WebView = object : WebView(base) {
        override fun onTouchEvent(event: MotionEvent): Boolean {
            touched = SystemClock.uptimeMillis()
            return super.onTouchEvent(event)
        }

        override fun dispatchKeyEvent(event: KeyEvent): Boolean {
            touched = SystemClock.uptimeMillis()
            return super.dispatchKeyEvent(event)
        }

        override fun requestFocus(direction: Int, previouslyFocusedRect: Rect?): Boolean =
            if (isInTouchMode && SystemClock.uptimeMillis() - touched > 1_000) false else super.requestFocus(direction, previouslyFocusedRect)
    }

    init {
        view.settings.apply {
            // What is asked for comes from here or not at all.
            blockNetworkLoads = true
            cacheMode = WebSettings.LOAD_NO_CACHE
            allowFileAccess = false
            allowContentAccess = false
            domStorageEnabled = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            setGeolocationEnabled(false)
            safeBrowsingEnabled = false
            mediaPlaybackRequiresUserGesture = true
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(false)
            // The app's own words run in it; whether any of the page's do, its policy says.
            javaScriptEnabled = true
            useWideViewPort = true
            loadWithOverviewMode = false
            setSupportZoom(large)
            builtInZoomControls = large
            displayZoomControls = false
            // Which phone it is stays with it.
            userAgentString = PageNet.BROWSER
            // All of it is there as it is scrolled into sight, and for its picture.
            offscreenPreRaster = !large
            textZoom = look.letters
        }
        view.setBackgroundColor(look.ground)
        view.overScrollMode = View.OVER_SCROLL_NEVER
        view.isHorizontalScrollBarEnabled = false
        view.isVerticalScrollBarEnabled = large
        view.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        view.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_BOUND, true)
        view.webViewClient = Client()
        view.webChromeClient = Chrome()
        if (WebViewFeature.isFeatureSupported(WebViewFeature.SPECULATIVE_LOADING)) WebSettingsCompat.setSpeculativeLoadingStatus(view.settings, WebSettingsCompat.SPECULATIVE_LOADING_DISABLED)
        if (WebViewFeature.isFeatureSupported(WebViewFeature.HYPERLINK_CONTEXT_MENU_ITEMS))
            WebSettingsCompat.setHyperlinkContextMenuItems(view.settings, WebSettingsCompat.HYPERLINK_CONTEXT_MENU_DISABLED)
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEBVIEW_MEDIA_INTEGRITY_API_STATUS)) WebSettingsCompat.setWebViewMediaIntegrityApiStatus(view.settings,
            WebViewMediaIntegrityApiStatusConfig.Builder(WebViewMediaIntegrityApiStatusConfig.WEBVIEW_MEDIA_INTEGRITY_API_DISABLED).build())
        WebViewCompat.addWebMessageListener(view, PageWalls.PORT, setOf("*")) { _, message, _, top, reply -> if (!top) message.data?.let { told(it, reply) } }
        WebViewCompat.addDocumentStartJavaScript(view, PageWalls.first(key), setOf("*"))
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_VIEW_RENDERER_CLIENT_BASIC_USAGE)) WebViewCompat.setWebViewRenderProcessClient(view, object : WebViewRenderProcessClient() {
            override fun onRenderProcessUnresponsive(view: WebView, renderer: WebViewRenderProcess?) { renderer?.terminate() }
            override fun onRenderProcessResponsive(view: WebView, renderer: WebViewRenderProcess?) = Unit
        })
        view.loadUrl(PageWalls.HOME)
    }

    private fun told(words: String, from: JavaScriptReplyProxy) {
        if (words.length > 9_000) return
        val said = try { JSONObject(words) } catch (_: JSONException) { return }
        if (said.text("key") != key) return
        val now = SystemClock.uptimeMillis()
        unheard = 0
        if (said.has("here")) {
            hand.removeCallbacks(left)
            // It was given its colours as they were at first.
            if (reply != null || look !== began) from.postMessage(PageWalls.COLORS + look.colors)
            reply = from
            starts += now
            while (now - starts.first() > 10_000) starts.removeFirst()
            if (starts.size > STARTS) return end()
        }
        // It went elsewhere, where there is nothing for it: unless it only begins anew, this is its end.
        if (said.has("leaves")) hand.postDelayed(left, LEFT)
        said.optJSONArray("parts")?.let { parts = PagePart.of(it) }
        if (said.has("high")) {
            tall = said.optInt("high")
            if (height.takes(tall, said.optInt("wide"), now)) {
                high = height.high
                wide = said.optInt("wide")
                still()
            }
            paints()
        }
        // Only where somebody was at it just now, whatever a page made of the script that says so. Who has the screen read, or presses by a switch or by word, does that through the system.
        said.text("to", 8_192).takeIf { it.isNotEmpty() && now - pressed >= 1_000 && (now - touched <= 1_000 || reader?.isEnabled == true) }?.let {
            pressed = now
            link?.invoke(it)
        }
    }

    /** It is on the screen as soon as what there is of it by now is painted. */
    private fun paints() {
        if (drawn || stopped) return
        view.postVisualStateCallback(0, object : WebView.VisualStateCallback() {
            override fun onComplete(requestId: Long) { drawn = true }
        })
    }

    private fun still() {
        hand.removeCallbacks(settles)
        if (loaded && !settled) hand.postDelayed(settles, SETTLES)
    }

    /** It is drawn otherwise from now on, and goes on where it is. */
    fun draw(next: PageLook) {
        if (next == look) return
        val before = look
        look = next
        if (stopped) return
        view.setBackgroundColor(next.ground)
        if (next.dark != before.dark) {
            // What a page asks of the system's own light and dark goes by the theme, which is read again as any of the settings changes: this one no page has a use for.
            (base.baseContext as? ContextThemeWrapper)?.let { base.baseContext = themed(it.baseContext, next.dark) }
            view.settings.fantasyFontFamily = if (next.dark) "serif" else "fantasy"
        }
        if (next.letters != before.letters) view.settings.textZoom = next.letters
        view.evaluateJavascript(PageWalls.goesAlong(next), null)
        reply?.postMessage(PageWalls.COLORS + next.colors)
    }

    /** Has it keep in mind how far it is scrolled in itself, and go back there. */
    fun keeps() { reply?.postMessage(PageWalls.KEEPS) }
    fun back() { reply?.postMessage(PageWalls.BACK) }
    fun stands(down: Float) { reply?.postMessage(PageWalls.STANDS + down) }

    /** It is shown in [context]'s window from now on. */
    fun comes(context: Context) {
        base.baseContext = themed(context, look.dark)
        looked(true)
    }

    /** It is out of sight, and kept for when it comes back. */
    fun goes() {
        link = null
        looked(false)
        base.baseContext = base.applicationContext
    }

    /** Whether somebody looks: it does next to nothing as long as nobody does. */
    fun looked(at: Boolean) {
        rests = !at
        if (stopped) return
        if (at) view.onResume() else view.onPause()
    }

    /** When it was made, by [SystemClock.uptimeMillis]. */
    val made = SystemClock.uptimeMillis()
    private var unheard = 0

    /** Asks it for a sign of life. One that gave none since it was asked the second time does something without an end, or there is nothing left of it: it is ended. */
    fun asks() {
        if (stopped) return
        if (unheard >= 2) return end()
        unheard++
        reply?.postMessage(PageWalls.HEARS)
    }

    /** Its process does nothing any more: it is ended, and with it all that it had at work. It has stopped once that is gone, so that nothing begins in what is left of it. */
    fun end() {
        if (stopped || ends) return
        ends = true
        val process = if (WebViewFeature.isFeatureSupported(WebViewFeature.GET_WEB_VIEW_RENDERER)) WebViewCompat.getWebViewRenderProcess(view) else null
        if (process?.terminate() != true) stopped = true else hand.postDelayed({ stopped = true }, 2_000)
    }
    private var ends = false

    fun close() {
        link = null
        hand.removeCallbacksAndMessages(null)
        (view.parent as? ViewGroup)?.removeView(view)
        view.destroy()
    }

    private fun nothing() = WebResourceResponse("text/plain", "utf-8", 204, "No Content", mapOf("Cache-Control" to "no-store"), ByteArrayInputStream(ByteArray(0)))
    private fun refused() = WebResourceResponse("text/plain", "utf-8", 403, "Refused", mapOf("Cache-Control" to "no-store"), ByteArrayInputStream(ByteArray(0)))

    private inner class Client : WebViewClient() {
        /** On a thread of the web view's own. All that the page would load is asked for here first, and nothing of it is loaded in another way. */
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
            val address = request.url.toString()
            if (request.method != "GET") return refused()
            // It would go elsewhere: it stays.
            if (!request.isForMainFrame && request.requestHeaders.any { (name, value) -> name.equals("Sec-Fetch-Dest", true) && value in FRAMES || name.equals("Upgrade-Insecure-Requests", true) }) return nothing()
            if (request.isForMainFrame) {
                if (address != PageWalls.HOME || given.getAndSet(true)) return refused()
                return WebResourceResponse("text/html", "utf-8", 200, "OK", PageWalls.headers(page), ByteArrayInputStream(document))
            }
            val came = (if (page.sealed) null else net.get(address)) ?: return refused()
            return WebResourceResponse(came.type, came.charset, 200, "OK", mapOf("Access-Control-Allow-Origin" to "*", "Cache-Control" to "max-age=3600"), ByteArrayInputStream(came.bytes))
        }

        /** It goes nowhere. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

        /** With all that is in the page's frame. */
        override fun onPageFinished(view: WebView, url: String?) {
            loaded = true
            paints()
            still()
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            if (!stopped) spared = rests && !detail.didCrash()
            stopped = true
            return true
        }
    }

    /** What a page would put over the app, or ask of it, is refused without a word. */
    private inner class Chrome : WebChromeClient() {
        override fun onJsAlert(view: WebView, url: String?, message: String?, result: JsResult) = no(result)
        override fun onJsConfirm(view: WebView, url: String?, message: String?, result: JsResult) = no(result)
        override fun onJsPrompt(view: WebView, url: String?, message: String?, defaultValue: String?, result: JsPromptResult) = no(result)
        override fun onJsBeforeUnload(view: WebView, url: String?, message: String?, result: JsResult) = no(result)
        override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message?) = false
        override fun onPermissionRequest(request: PermissionRequest) = request.deny()
        override fun onGeolocationPermissionsShowPrompt(origin: String?, callback: GeolocationPermissions.Callback) = callback.invoke(origin, false, false)
        override fun onShowFileChooser(view: WebView, chosen: ValueCallback<Array<Uri>>, params: FileChooserParams?): Boolean {
            chosen.onReceiveValue(null)
            return true
        }
        /** What it says to who builds it stays out of the phone's own record. */
        override fun onConsoleMessage(message: ConsoleMessage) = true

        private fun no(result: JsResult): Boolean {
            result.cancel()
            return true
        }
    }

    companion object {
        private val FRAMES = listOf("iframe", "frame", "document", "embed", "object")
        private const val SETTLES = 500L
        /** So often a page may begin within ten seconds, and so long after it went it has to have begun again, in ms. */
        private const val STARTS = 6
        private const val LEFT = 1_500L
        private var able: Boolean? = null

        /** Before the first page of the app: whether this phone's web view can hold one in, which one of before can't. Its code is read meanwhile, so that no list stands still for that; and from
         * here on nothing leaves by a web view of the app but by way of a computer. */
        suspend fun begins(context: Context): Boolean {
            able?.let { return it }
            val app = context.applicationContext
            val can = withContext(Dispatchers.Default) {
                try {
                    WebViewCompat.getCurrentWebViewPackage(app) != null && WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER) &&
                        WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)
                } catch (_: RuntimeException) { false }
            }
            if (can) PageHome.still()
            able = can
            return can
        }

        /** What is light or dark by itself goes by the context a web view is in: what a page asks of that, and the lists its menus open. */
        private fun themed(context: Context, dark: Boolean): Context =
            ContextThemeWrapper(context, if (dark) android.R.style.Theme_Material_NoActionBar else android.R.style.Theme_Material_Light_NoActionBar)
    }
}
