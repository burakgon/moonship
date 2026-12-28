package com.bgnresearch.moonship

import org.json.JSONObject

/** Pages as agents draw them, made up, each in the document that a computer makes of it (`chat/visuals/document.rs`). */
internal object DrawnPages {
    private const val PLACES = "https://cdn.jsdelivr.net https://unpkg.com https://cdnjs.cloudflare.com https://esm.sh https://fonts.googleapis.com https://fonts.gstatic.com"
    private const val LIGHT = ":root{color-scheme:light;--background:#ffffff;--foreground:#1c1c1e;--card:#f4f4f5;--muted-foreground:#646876;--border:#1c1c1e21;--primary:#2f62f0;--primary-foreground:#ffffff;" +
        "--chart-1:#2f62f0;--chart-2:#d97706;--chart-3:#0f8f7e;--radius:10px;--font-sans:sans-serif;--font-mono:monospace}"
    private const val DARK = ":root{color-scheme:dark;--background:#1c1c1e;--foreground:#f2f2f7;--card:#2a2a2c;--muted-foreground:#8e8e93;--border:#f2f2f729;--primary:#4f7dff;--primary-foreground:#ffffff;" +
        "--chart-1:#6b91ff;--chart-2:#f59e0b;--chart-3:#2dbfa8}"

    /** Has a page with a script answer what a test asks in it: by the document around it, as nobody else reaches it. */
    private const val EAR = """<script>addEventListener("message",e=>{if(!e.data||!e.data.ask)return;const s=document.createElement("script");
        s.textContent="{delete Object.prototype.toJSON;let said;try{said=JSON.stringify(["+e.data.ask+"])}catch(e){said=JSON.stringify([String(e)])}parent.postMessage({id:"+e.data.id+",said},'*')}";document.documentElement.append(s);s.remove()})</script>"""
    private var asked = 0

    /** What [script] is worth in the page of [web], one that has a script; nothing where it does not say so in time. */
    fun ask(web: android.webkit.WebView, script: String): Any? {
        val id = ++asked
        fun around(script: String): String {
            val done = java.util.concurrent.CountDownLatch(1)
            var said = "null"
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().runOnMainSync { web.evaluateJavascript(script) { said = it; done.countDown() } }
            done.await(5, java.util.concurrent.TimeUnit.SECONDS)
            return said
        }
        around("(()=>{if(!window.told){window.told={};addEventListener('message',e=>{if(e.data&&e.data.id)told[e.data.id]=e.data.said})}" +
            "document.querySelector('iframe').contentWindow.postMessage({id:$id,ask:${JSONObject.quote(script)}},'*')})()")
        repeat(200) {
            val said = around("told[$id]")
            if (said != "null") return org.json.JSONArray(org.json.JSONArray("[$said]").getString(0)).opt(0)
            Thread.sleep(15)
        }
        return null
    }

    fun document(page: String, runs: Boolean, sealed: Boolean = false): String {
        val from = if (sealed) "data: blob:" else "data: blob: $PLACES"
        val policy = "default-src 'none'; script-src ${if (runs) "'unsafe-inline' $from" else "'none'"}; style-src 'unsafe-inline' $from; font-src $from; img-src $from; connect-src 'none'; frame-src 'none'; " +
            "child-src 'none'; worker-src 'none'; object-src 'none'; media-src 'none'; manifest-src 'none'; form-action 'none'; base-uri 'none'"
        return "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"$policy\">\n<meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">\n" +
            "<meta name=\"referrer\" content=\"no-referrer\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<style id=\"moonship-theme\">$LIGHT@media (prefers-color-scheme:dark){$DARK}</style>\n" +
            "<style>html{background:var(--background);color:var(--foreground);font:14px/1.5 var(--font-sans);-webkit-text-size-adjust:100%}body{margin:0}code,pre,kbd,samp{font-family:var(--font-mono)}</style>\n" +
            (if (runs) "<script>for(const name of[\"RTCPeerConnection\",\"webkitRTCPeerConnection\"])try{Object.defineProperty(window,name,{value:undefined})}catch{}</script>\n$EAR\n" else "") + page
    }

    /** What a computer answers to whoever asks for one of these. */
    fun told(file: String, page: String, runs: Boolean = "<script" in page, stamp: String = "a1"): JSONObject = JSONObject().put("visual", JSONObject().put("file", file).put("stamp", stamp).put("path", "/orbit/.pages/$file")
        .put("sealed", false).put("runs", runs).put("html", document(page, runs)))

    /** Bars without a script, in the colours of the chat. */
    val bars = """<svg viewBox="0 0 360 190" style="width:100%;height:auto;display:block" role="img" aria-label="Seconds of each test">
        ${listOf("orbit" to 212, "workbench" to 148, "notes" to 96, "hava-durumu" to 61).mapIndexed { at, (name, wide) ->
        """<text x="0" y="${26 + at * 46}" font-size="12" fill="var(--muted-foreground)">$name</text><rect x="0" y="${32 + at * 46}" width="$wide" height="14" rx="4" fill="var(--chart-${at % 3 + 1})"/>""" +
            """<text x="${wide + 8}" y="${44 + at * 46}" font-size="12" fill="var(--foreground)">${wide / 10.0} s</text>""" }.joinToString("\n")}</svg>"""

    /** The same drawn by a script, on a canvas. */
    val canvas = """<canvas id="c" style="width:100%;height:200px;display:block"></canvas><script>
        const draw=()=>{const c=document.getElementById("c"),r=devicePixelRatio,w=c.clientWidth,h=c.clientHeight,g=c.getContext("2d"),v=n=>getComputedStyle(document.documentElement).getPropertyValue(n);
        c.width=w*r;c.height=h*r;g.scale(r,r);g.font="12px sans-serif";[212,148,96,61,170,120].forEach((n,i)=>{const b=w/6;g.fillStyle=v("--chart-"+(i%3+1));g.beginPath();g.roundRect(i*b+6,h-20-n*.8,b-12,n*.8,4);g.fill();
        g.fillStyle=v("--muted-foreground");g.fillText("t"+(i+1),i*b+b/2-6,h-4)})};draw();addEventListener("resize",draw)</script>"""

    /** A table that is wider than any phone, and sorts. */
    val table = """<style>table{border-collapse:collapse;font-size:13px;white-space:nowrap}th,td{padding:8px 14px;text-align:right;border-bottom:1px solid var(--border)}th:first-child,td:first-child{text-align:left}
        th{color:var(--muted-foreground);font-weight:600;cursor:pointer}.wide{overflow-x:auto}</style><div class="wide"><table id="t"><thead><tr>${
        listOf("Test", "Runs", "Median", "Slowest", "Fastest", "Kept", "Failed", "Memory", "Since").joinToString("") { "<th>$it</th>" }}</tr></thead><tbody>${
        (1..6).joinToString("") { row -> "<tr><td>timer_${listOf("sleeps", "wakes", "stops", "counts", "drifts", "rests")[row - 1]}</td>" + (1..8).joinToString("") { "<td>${row * it * 7 % 97}</td>" } + "</tr>" }}</tbody></table></div>
        <script>document.querySelectorAll("th").forEach((h,i)=>h.addEventListener("click",()=>{const b=document.querySelector("tbody");[...b.rows].sort((x,y)=>x.cells[i].textContent.localeCompare(y.cells[i].textContent,undefined,{numeric:true})).forEach(r=>b.append(r))}))</script>"""

    /** A mock-up in colours of its own. */
    val mockup = """<style>.app{background:linear-gradient(160deg,#0b3d2e,#14532d);color:#ecfdf5;border-radius:16px;padding:18px;font-family:sans-serif}.app h2{margin:0 0 4px;font-size:18px}.app p{margin:0 0 14px;opacity:.8}
        .row{display:flex;gap:10px}.day{flex:1;background:#ffffff1f;border-radius:12px;padding:10px;text-align:center}.day b{display:block;font-size:20px}button{margin-top:14px;width:100%;border:0;border-radius:12px;padding:12px;background:#fde68a;
        color:#422006;font-weight:600}</style><div class="app"><h2>Hava Durumu</h2><p>Bugün açık, akşam serin</p><div class="row">${
        listOf("Sal" to 14, "Çar" to 17, "Per" to 12, "Cum" to 9).joinToString("") { (day, warm) -> """<div class="day">$day<b>$warm°</b></div>""" }}</div><button>Haftayı Göster</button></div>"""

    /** One that is as high as several screens. */
    val long = """<style>li{height:49px;border-bottom:1px solid var(--border);display:flex;align-items:center;justify-content:space-between}ul{margin:0;padding:0;list-style:none}</style><ul>${
        (1..60).joinToString("") { "<li><span>Run $it of the night</span><b>${it * 37 % 90 + 10} s</b></li>" }}</ul>"""
}
