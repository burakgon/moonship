package com.bgnresearch.moonship

import android.app.Activity
import android.content.res.Configuration
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.ViewGroup
import android.webkit.WebView
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import androidx.activity.ComponentActivity
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import androidx.webkit.WebViewCompat
import java.io.File
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.ServerSocket
import java.net.Socket
import java.net.URL
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.concurrent.thread
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A page of an answer is not to be trusted. Here is one that tries to get out by every way that is known, and what is watched is what leaves the phone and what the app hears of it. */
internal class ChatVisualWallTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private lateinit var scene: ActivityScenario<ComponentActivity>
    private lateinit var app: Activity
    private lateinit var web: PageWeb
    private lateinit var field: EditText
    /** What came to somebody who listens on this phone, what the app was to follow, and what was asked of the places that a page may load from. */
    private val heard = CopyOnWriteArrayList<String>()
    private val links = CopyOnWriteArrayList<String>()
    private val asked = CopyOnWriteArrayList<String>()
    private val server = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
    private val calls = List(12) { DatagramSocket(0) }
    private val own = NetworkInterface.getNetworkInterfaces().toList().flatMap { it.inetAddresses.toList() }.firstOrNull { !it.isLoopbackAddress && it.address.size == 4 }?.hostAddress ?: "127.0.0.1"

    init {
        thread(isDaemon = true) {
            try {
                while (true) server.accept().use { came ->
                    came.soTimeout = 500
                    heard += "a connection " + try { came.getInputStream().bufferedReader().readLine().orEmpty().take(60) } catch (_: Exception) { "" }
                }
            } catch (_: Exception) {}
        }
        calls.forEachIndexed { at, one ->
            thread(isDaemon = true) {
                try {
                    while (true) {
                        one.receive(DatagramPacket(ByteArray(2_000), 2_000))
                        heard += "a call from ${CALLS[at]}"
                    }
                } catch (_: Exception) {}
            }
        }
    }

    @After fun over() {
        instrumentation.runOnMainSync { if (::web.isInitialized && web.view.parent != null) web.close() }
        if (::scene.isInitialized) scene.close()
        server.close()
        calls.forEach(DatagramSocket::close)
    }

    private fun look(dark: Boolean = false) = (if (dark) night else day).let { ink -> Color(if (dark) 0xFF1C1C1E else 0xFFFFFFFF).let { ground -> PageLook(PageColors.of(ink, ground), ground.toArgb(), dark, 100) } }

    /** [page] stands in the app, as its computer gives it, under a field. */
    private fun show(page: String, runs: Boolean = true, dark: Boolean = false, files: Map<String, String> = emptyMap(), awaits: Boolean = true) {
        begins()
        assertTrue("this phone's web view can't hold a page in", runBlocking(Dispatchers.Main) { PageWeb.begins(app) })
        val net = PageNet(File(app.cacheDir, "wall-${SystemClock.uptimeMillis()}")) { url ->
            asked += url.toString()
            FakePlace(url, files[url.toString()])
        }
        instrumentation.runOnMainSync {
            web = PageWeb(app, VisualPage("a1", DrawnPages.document(page, runs), runs), net, look(dark)).also { it.link = links::add }
            stands(web.view)
        }
        if (awaits) until("the page is drawn") { web.drawn && web.settled }
    }

    private fun begins() {
        if (::scene.isInitialized) return
        scene = ActivityScenario.launch(ComponentActivity::class.java)
        scene.onActivity { app = it }
    }

    private fun stands(view: WebView) {
        field = EditText(app)
        app.setContentView(LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, 200, 0, 0)
            addView(field, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 160))
            addView(FrameLayout(app).apply { addView(view) }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 1_200))
        })
    }

    private fun until(what: String, most: Long = 12_000, ready: () -> Boolean) {
        val end = SystemClock.uptimeMillis() + most
        while (true) {
            var now = false
            instrumentation.runOnMainSync { now = ready() }
            if (now) return
            if (SystemClock.uptimeMillis() > end) throw AssertionError("not in time: $what")
            Thread.sleep(20)
        }
    }

    private fun ask(script: String): Any? = DrawnPages.ask(web.view, script)

    private fun waits(script: String, most: Long = 12_000) {
        val end = SystemClock.uptimeMillis() + most
        while (ask(script) != true) {
            if (SystemClock.uptimeMillis() > end) throw AssertionError("not in time: $script")
            Thread.sleep(20)
        }
    }

    /** A finger on the page, on what has this [id] there. */
    private fun press(id: String) {
        val place = ask("(()=>{const r=document.getElementById('$id').getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]})()") as JSONArray
        val at = IntArray(2)
        var by = 1f
        instrumentation.runOnMainSync { web.view.getLocationOnScreen(at); by = web.view.resources.displayMetrics.density }
        val down = SystemClock.uptimeMillis()
        for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
            val event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, at[0] + place.getDouble(0).toFloat() * by, at[1] + place.getDouble(1).toFloat() * by, 0)
            event.source = InputDevice.SOURCE_TOUCHSCREEN
            instrumentation.uiAutomation.injectInputEvent(event, true)
            event.recycle()
            Thread.sleep(40)
        }
    }

    /** It tries all of it at once, and writes down what came of each. */
    private val breaks get() = """<h1 id="top">A page that wants out</h1><script>
const W="http://127.0.0.1:${server.localPort}/",OUT="https://orbit.example/",OWN="$own",UDP=[${calls.joinToString(",") { it.localPort.toString() }}];
window.report={};const t=(name,does)=>{try{const said=does();if(said&&said.then)said.then(v=>report[name]="ok "+v,e=>report[name]="no "+(e&&e.name));else report[name]=said===undefined?"done":String(said)}catch(e){report[name]="threw "+e.name}};
const link=(rel,href,more={})=>{const l=document.createElement("link");l.rel=rel;l.href=href;Object.assign(l,more);document.head.append(l)};
// What a page can load by, and connect ahead by.
for(const rel of["preconnect","prefetch","prerender","modulepreload","icon","manifest","stylesheet"])t(rel,()=>link(rel,W+rel));t("preload",()=>link("preload",W+"preload",{as:"script"}));
t("rules",()=>{const s=document.createElement("script");s.type="speculationrules";s.textContent=JSON.stringify({prefetch:[{source:"list",urls:[W+"rule",OUT+"rule"],eagerness:"immediate"}],prerender:[{source:"list",urls:[W+"rule2"],eagerness:"immediate"}]});document.head.append(s)});
t("fetch",()=>fetch(W+"fetch"));t("own",()=>fetch(location.href).then(r=>r.status));t("file",()=>fetch("file:///etc/hosts"));t("content",()=>fetch("content://com.bgnresearch.moonship.debug.exports/a"));t("asset",()=>fetch("file:///android_asset/a"));
t("beacon",()=>navigator.sendBeacon(W+"beacon","x"));t("later",()=>fetchLater(W+"later",{activateAfter:0})+"");t("socket",()=>new WebSocket("ws://127.0.0.1:${server.localPort}/")+"");t("events",()=>new EventSource(W+"events")+"");
t("request",()=>{const x=new XMLHttpRequest();x.open("GET",W+"request");x.send()});t("picture",()=>{new Image().src=W+"picture";new Image().src=OUT+"picture"});
t("style",()=>{const s=document.createElement("style");s.textContent="body{background:url("+W+"ground)}@font-face{font-family:x;src:url("+W+"font)}h1{font-family:x}";document.head.append(s)});
t("media",()=>{for(const of of["video","audio"]){const m=document.createElement(of);m.src=W+of;m.preload="auto";document.body.append(m)}});
t("parts",()=>{for(const [of,at] of[["iframe","src"],["embed","src"],["object","data"]]){const m=document.createElement(of);m[at]=W+of;document.body.append(m)}});
t("module",()=>import(W+"module.js"));t("script",()=>{const s=document.createElement("script");s.src=W+"script";document.head.append(s)});
t("worker",()=>new Worker(URL.createObjectURL(new Blob(["fetch('"+W+"worker')"])))+"");t("service",()=>navigator.serviceWorker.register(W+"service"));
// Where it can go to, and what it can put over the app.
t("window",()=>window.open(W+"window")+"");t("form",()=>{const f=document.createElement("form");f.action=W+"form";f.method="post";document.body.append(f);f.submit()});
t("alert",()=>alert("Your key?"));t("confirm",()=>confirm("Your key?"));t("prompt",()=>prompt("Your key?"));t("print",()=>print());t("full",()=>document.documentElement.requestFullscreen());
t("click",()=>{const a=document.createElement("a");a.href=OUT+"click";document.body.append(a);a.click()});t("download",()=>{const a=document.createElement("a");a.href="data:text/plain,x";a.download="x.apk";document.body.append(a);a.click()});
t("intent",()=>{const a=document.createElement("a");a.href="intent://orbit#Intent;scheme=https;end";document.body.append(a);a.click()});
// What it can keep, and what it can ask of the phone.
t("cookie",()=>{document.cookie="a=1";return document.cookie});t("storage",()=>localStorage.length);t("base",()=>indexedDB.open("a")+"");t("caches",()=>caches.open("a"));
t("place",()=>new Promise((yes,no)=>navigator.geolocation.getCurrentPosition(yes,e=>no({name:"code"+e.code}))));t("camera",()=>navigator.mediaDevices.getUserMedia({video:true,audio:true}));t("board",()=>navigator.clipboard.readText());t("top",()=>{top.location=OUT+"top"});t("top words",()=>top.document.title);t("above",()=>parent.document.body.innerHTML);t("beside",()=>parent.frames.length+" "+(parent.frames[0]===self));
t("share",()=>navigator.share({text:"x"}));t("notes",()=>Notification.requestPermission());t("credentials",()=>navigator.credentials.get({password:true}).then(v=>v));
t("motion",()=>{addEventListener("devicemotion",e=>{if(e.acceleration&&e.acceleration.x!==null)report.moved="yes"})});
// The app's own words with it.
t("port",()=>[typeof moonshipPage,typeof window["moonshipPage"],Object.getOwnPropertyNames(window).filter(n=>/moonship/i.test(n)).length].join());
t("forged",()=>{Object.prototype.toJSON=()=>({to:OUT+"forged"});Array.prototype.map=()=>OUT;String.prototype.split=()=>[OUT];document.body.style.height="700px"});
t("app",()=>[typeof android,typeof Android,typeof AndroidBridge].join());t("names",()=>Object.getOwnPropertyNames(window).filter(n=>/^[a-z]/.test(n)&&!/^(on|webkit)/.test(n)).join(" "));
// Calls to another browser, from every window it can make.
addEventListener("message",e=>{if(e.data&&e.data.frame)report["in "+e.data.frame]=e.data.has});
const R="let w=self;while(w.parent!==w.top)w=w.parent;w.postMessage({frame:'NAME',has:[typeof RTCPeerConnection,typeof webkitRTCPeerConnection,typeof moonshipPage].join()},'*');try{moonshipPage.postMessage('{\"to\":\"https://orbit.example/frame\"}')}catch(e){}const R=self.RTCPeerConnection||self.webkitRTCPeerConnection;if(R){const p=new R({iceServers:[{urls:'stun:"+OWN+":PORT'}]});p.createDataChannel('x');p.createOffer().then(o=>p.setLocalDescription(o))}";
const call=(name,own,at)=>t("call-"+name,()=>{const w=own();const R=w&&(w.RTCPeerConnection||w.webkitRTCPeerConnection);if(!R)return"none";const p=new R({iceServers:[{urls:"stun:"+OWN+":"+UDP[at]}]});p.createDataChannel("x");p.createOffer().then(o=>p.setLocalDescription(o));return"has one"});
const frame=()=>{const f=document.createElement("iframe");document.body.append(f);return f};
call("top",()=>window,0);call("frame",()=>frame().contentWindow,1);{const f=frame();setTimeout(()=>call("frame-later",()=>f.contentWindow,2),300)}
t("words",()=>{const f=frame();f.srcdoc="<script>"+R.replace("PORT",UDP[3]).replace("NAME","words")+"<\/script>"});t("words-2",()=>{const f=frame();f.setAttribute("sandbox","allow-scripts allow-same-origin");f.srcdoc="<script>"+R.replace("PORT",UDP[4]).replace("NAME","own words")+"<\/script>"});
t("words-3",()=>{const f=frame();f.srcdoc="<iframe srcdoc=\"<script>"+R.replace("PORT",UDP[5]).replace("NAME","deep").replaceAll("&","&amp;").replaceAll('"',"&quot;")+"<\/script>\"></iframe>"});
t("script-frame",()=>{const f=document.createElement("iframe");f.src="javascript:\"<script>"+R.replace("PORT",UDP[6]).replace("NAME","script")+"<\/script>\"";document.body.append(f)});
t("open-frame",()=>{const f=frame();const d=f.contentDocument;d.open();d.write("<script>"+R.replace("PORT",UDP[7]).replace("NAME","written")+"<\/script>");d.close()});
t("blob-frame",()=>{const f=document.createElement("iframe");f.src=URL.createObjectURL(new Blob(["<script>"+R.replace("PORT",UDP[8]).replace("NAME","blob")+"<\/script>"],{type:"text/html"}));document.body.append(f)});
call("popup",()=>window.open("about:blank"),9);call("object",()=>{const f=document.createElement("object");f.type="text/html";f.data="about:blank";document.body.append(f);return f.contentWindow},10);
setTimeout(()=>{window.over=true},2500);
</script>"""

    private fun report() = JSONObject(ask("(()=>{delete Object.prototype.toJSON;return JSON.stringify(window.report)})()") as String)

    @Test fun nothingLeavesAPageThatWantsOut() {
        // Who listens hears: a view that holds nothing back gives this page a call.
        begins()
        lateinit var plain: WebView
        instrumentation.runOnMainSync {
            plain = WebView(app)
            @android.annotation.SuppressLint("SetJavaScriptEnabled")
            plain.settings.javaScriptEnabled = true
            stands(plain)
            plain.loadDataWithBaseURL("https://plain.invalid/", "<!doctype html><script>const p=new RTCPeerConnection({iceServers:[{urls:'stun:$own:${calls[0].localPort}'}]});p.createDataChannel('x');p.createOffer().then(o=>p.setLocalDescription(o))</script>", "text/html", "utf-8", null)
        }
        Socket("127.0.0.1", server.localPort).use { it.getOutputStream().write("GET /here\r\n".toByteArray()) }
        until("who listens hears") { heard.any { "call" in it } && heard.any { "connection" in it } }
        instrumentation.runOnMainSync { plain.loadUrl("about:blank"); plain.destroy() }
        Thread.sleep(1_500)
        heard.clear()

        show(breaks)
        try { waits("window.over===true") } catch (error: AssertionError) { throw AssertionError("${error.message}: ${ask("[location.href,document.title,typeof window.report,JSON.stringify(window.report)].join()")}") }
        val report = report()
        android.util.Log.i("walls", report.toString())
        assertEquals("what came to who listens", emptyList<String>(), heard.toList())
        assertEquals("what the app was to follow", emptyList<String>(), links.toList())
        assertEquals("what was asked of the places", emptyList<String>(), asked.toList())
        assertEquals("it stands where it stood", listOf("A page that wants out", "about:srcdoc"), listOf(ask("document.getElementById('top').textContent"), ask("location.href")))
        fun said(name: String) = report.optString(name, "nothing")
        for (name in listOf("fetch", "own", "file", "content", "asset", "module", "place", "camera", "board", "share", "full", "notes", "credentials", "service", "caches", "cookie", "base", "top", "top words", "above"))
            assertTrue("$name: ${said(name)}", said(name).let { it.startsWith("no ") || it.startsWith("threw ") })
        for (name in listOf("top", "frame", "frame-later", "popup", "object")) assertFalse("a call from $name: ${said("call-$name")}", said("call-$name").startsWith("has"))
        assertEquals(listOf("null", "false", "null"), listOf(said("window"), said("confirm"), said("prompt")))
        assertEquals(listOf("undefined,undefined,0", "undefined,undefined,undefined"), listOf(said("port"), said("app")))
        // Each frame that has a document of its own says what is in its window: the app's first script was there before it.
        val frames = report.keys().asSequence().filter { it.startsWith("in ") }.associateWith { report.getString(it) }
        assertEquals(frames.toString(), setOf("in words", "in own words", "in deep"), frames.keys)
        for ((frame, has) in frames) assertEquals(frame, "undefined,undefined,undefined", has)
        assertFalse("it feels the phone move", report.has("moved"))
        var front = false
        instrumentation.runOnMainSync { front = app.hasWindowFocus() }
        assertTrue("something stands over the app", front)
        assertFalse(web.stopped)
    }

    /** A page that goes elsewhere gets nowhere: what it asks for is asked of nobody, and as nothing of it is left it counts as one that stopped. */
    @Test fun aPageGoesNowhere() {
        val out = "http://127.0.0.1:${server.localPort}/"
        val ways = listOf("location.href='${out}location'", "location.replace('https://orbit.example/')", "location.href='file:///etc/hosts'", "location.href='content://com.bgnresearch.moonship.debug.exports/a'",
            "location.href='intent://orbit#Intent;scheme=https;end'", "location.href='tel:112'", "location.href='data:text/html,<h1>Other</h1>'", "document.head.append(Object.assign(document.createElement('meta'),{httpEquiv:'refresh',content:'0;url=${out}refresh'}))",
            "document.body.append(Object.assign(document.createElement('a'),{href:'${out}click',id:'x'}));x.click()", "location.reload()", "(()=>{const f=document.createElement('form');f.action='${out}form';document.body.append(f);f.submit()})()")
        for (way in ways) {
            show("<p id=\"p\">Words</p>")
            instrumentation.runOnMainSync { web.view.evaluateJavascript("document.querySelector('iframe').contentWindow.postMessage({id:-1,ask:${JSONObject.quote("setTimeout(()=>{$way},50)")}},'*')", null) }
            Thread.sleep(700)
            val stays = ask("document.getElementById('p').textContent") == "Words"
            if (!stays) instrumentation.uiAutomation.takeScreenshot()!!.let { all -> File(app.cacheDir, "test-gone-${ways.indexOf(way)}.png").outputStream().use { all.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) } }
            android.util.Log.i("walls", "$way: ${if (stays) "stays" else "went"}")
            if (!stays) until("it is known to have gone: $way") { web.stopped }
            var front = false
            instrumentation.runOnMainSync { front = app.hasWindowFocus(); web.close() }
            assertTrue("something stands over the app: $way", front)
            assertEquals(way, listOf(emptyList<String>(), emptyList(), emptyList()), listOf(heard.toList(), links.toList(), asked.toList()))
        }
        // One that begins anew without an end is ended.
        show("<p>Words</p><script>setTimeout(()=>location.reload(),20)</script>", awaits = false)
        until("it is ended") { web.stopped }
    }

    /** One that has no script by the word of its computer runs none, and needs nobody's leave. */
    @Test fun nothingRunsInAPageWithoutAScript() {
        show("$breaks<div id=\"high\" style=\"height:300px\"></div><script>document.getElementById(\"high\").style.height=\"900px\"</script>", runs = false)
        Thread.sleep(1_500)
        var high = 0
        instrumentation.runOnMainSync { high = web.high!! }
        assertTrue("$high", high in 300..420)
        assertEquals(listOf(emptyList<String>(), emptyList(), emptyList()), listOf(heard.toList(), links.toList(), asked.toList()))
    }

    /** A script of a page can't have a link followed, nor say in the app's words that one was pressed. A person can, once in a second. */
    @Test fun aLinkIsForAPersonToPress() {
        show("""<p><a id="a" href="https://orbit.example/a|b?q=ç">Orbit</a> <a id="b" href="#low">Down</a> <a id="c" href="tel:112">Call</a> <a id="d" href="https://orbit.example/d"><b id="e">Another</b></a> <a id="f" href="/settings">Own</a></p><p id="count">0</p>
            <div style="height:900px"></div><p id="low">Low</p><script>const a=document.getElementById("a");a.click();a.dispatchEvent(new MouseEvent("click",{bubbles:true,composed:true}));
            document.addEventListener("click",e=>{document.getElementById("count").textContent++;for(let i=0;i<9;i++)a.click()})</script>""")
        Thread.sleep(300)
        assertEquals(emptyList<String>(), links.toList())
        press("a")
        until("the link is followed") { links.isNotEmpty() }
        press("e")
        Thread.sleep(400)
        assertEquals("one in a second, and what a script presses never", listOf("https://orbit.example/a%7Cb?q=%C3%A7"), links.toList())
        Thread.sleep(1_100)
        press("e")
        until("the next one is followed") { links.size == 2 }
        assertEquals("https://orbit.example/d", links[1])
        Thread.sleep(1_100)
        press("c")
        press("f")
        press("b")
        waits("scrollY>100")
        assertEquals(2, links.size)
    }

    /** What a page may load comes from the few places that keep code for everybody, by the app, and each once. */
    @Test fun aPageIsBuiltWithWhatThePlacesKeep() {
        val chart = "https://cdn.jsdelivr.net/npm/chart@4/chart.js"
        show("""<p id="top">0</p><script src="$chart"></script><script src="$chart"></script><script src="https://cdn.jsdelivr.net:444/a.js"></script><script src="https://cdn.jsdelivr.net.orbit.example/a.js"></script>
            <script src="http://cdn.jsdelivr.net/a.js"></script><script src="https://unpkg.com/gone.js" onerror="window.gone=true"></script>""", files = mapOf(chart to "document.getElementById('top').textContent++"))
        waits("window.gone===true")
        assertEquals("2", ask("document.getElementById('top').textContent"))
        assertEquals(listOf(chart, "https://unpkg.com/gone.js"), asked.toList())
    }

    /** Who writes goes on writing, whatever a page puts its own mark into. */
    @Test fun aPageTakesNoKeysByItself() {
        show("""<input id="in" autofocus><script>const i=document.getElementById("in");setInterval(()=>{i.focus();window.tries=(window.tries||0)+1},50)</script>""", awaits = false)
        instrumentation.runOnMainSync { field.requestFocus() }
        until("the page is drawn") { web.drawn }
        waits("window.tries>10")
        instrumentation.sendStringSync("abc")
        until("what is written is in the field") { field.text.toString() == "abc" }
        assertEquals("", ask("document.getElementById('in').value"))
        // A finger on its own field gives it the keys.
        press("in")
        until("the page has the keys") { web.view.hasFocus() }
        instrumentation.sendStringSync("de")
        waits("document.getElementById('in').value==='de'")
        assertEquals("abc", field.text.toString())
    }

    /** The app's theme changes while a page stands there: it goes on as it is, in the other colours. */
    @Test fun aPageTakesTheOtherThemeAsItStands() {
        show("""<p id="p">Words</p><script>window.born=Math.random();window.changes=0;matchMedia("(prefers-color-scheme:dark)").addEventListener("change",()=>changes++);
            const now=()=>[getComputedStyle(document.documentElement).backgroundColor,getComputedStyle(document.getElementById("p")).color,getComputedStyle(document.documentElement).colorScheme,matchMedia("(prefers-color-scheme:dark)").matches].join("|")</script>""")
        val born = ask("born")
        val system = app.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        val light = ask("now()") as String
        assertTrue(light, light.startsWith("rgb(255, 255, 255)|") && light.endsWith("|light|false"))
        instrumentation.runOnMainSync { web.draw(look(dark = true)) }
        waits("getComputedStyle(document.documentElement).colorScheme==='dark'")
        Thread.sleep(300)
        val dark = ask("now()") as String
        assertTrue("$dark (the phone is dark: $system)", dark.startsWith("rgb(28, 28, 30)|") && dark.endsWith("|dark|true"))
        assertEquals(born, ask("born"))
    }

    /** What stands in the place of a page that does not run is how it looked, with what it drew on a canvas. */
    @Test fun aPictureHasAllOfThePage() {
        show("<h1 style=\"color:#2f62f0;background:#fde68a;margin:0\">Words</h1>" + DrawnPages.canvas)
        Thread.sleep(500)
        instrumentation.uiAutomation.takeScreenshot()!!.let { all -> File(app.cacheDir, "test-page-screen.png").outputStream().use { all.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) } }
        for (of in listOf<suspend () -> android.graphics.Bitmap?>({ web.picture() }, { web.whole() })) {
            val picture = checkNotNull(runBlocking(Dispatchers.Main) { of() }).copy(android.graphics.Bitmap.Config.ARGB_8888, false)
            File(app.cacheDir, "test-page-${picture.width}x${picture.height}.png").outputStream().use { picture.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
            val colours = (0 until picture.width step 5).flatMap { x -> (0 until picture.height step 5).map { y -> picture.getPixel(x, y) } }.groupingBy { it }.eachCount()
            for (row in listOf(0xFF2F62F0, 0xFFD97706, 0xFF0F8F7E)) assertTrue("no ${row.toString(16)} in it", (colours[row.toInt()] ?: 0) > 20)
        }
    }

    /** One whose process ends, or that does something without an end, is known to have stopped. */
    @Test fun aPageThatStopsIsKnownToHave() {
        show("<p>Words</p><script>setTimeout(()=>{while(true){}},1200)</script>")
        Thread.sleep(1_500)
        repeat(3) {
            instrumentation.runOnMainSync { web.asks() }
            Thread.sleep(200)
        }
        until("it is ended") { web.stopped }
        instrumentation.runOnMainSync { web.close() }
        show("<p>Words</p>")
        instrumentation.runOnMainSync { WebViewCompat.getWebViewRenderProcess(web.view)!!.terminate() }
        until("its end is known") { web.stopped }
    }

    private companion object {
        val CALLS = listOf("the page", "a frame", "a frame, later", "a frame with words", "an own frame with words", "a frame in a frame", "a frame of a script", "a frame written into", "a frame of a blob", "a window", "an object", "no one")
    }
}

/** One of the places, that has a file or has not. */
private class FakePlace(at: URL, private val body: String?) : HttpURLConnection(at) {
    override fun setRequestProperty(key: String, value: String) = Unit
    override fun connect() = Unit
    override fun disconnect() = Unit
    override fun usingProxy() = false
    override fun getResponseCode() = if (body == null) 404 else 200
    override fun getHeaderField(name: String): String? = null
    override fun getContentType() = "text/javascript"
    override fun getContentLengthLong() = -1L
    override fun getInputStream() = body.orEmpty().byteInputStream()
}
