package com.bgnresearch.moonship

import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import org.json.JSONObject
import org.json.JSONTokener

/** User-requested, read-only measurements. No request headers, document
 * text, form fields, cookies, query strings or resource paths. */
internal object PageMetrics {
    const val REPORT = """(() => {
        const timing = performance.getEntriesByType("navigation")[0];
        const resources = performance.getEntriesByType("resource");
        const ms = n => Number.isFinite(n) && n > 0 ? n : 0;
        const used = resources.slice(-120).map(r => {
            let domain = "";
            try {
                const u = new URL(r.name);
                if (u.origin !== location.origin && (u.protocol === "http:" || u.protocol === "https:"))
                    domain = u.hostname.slice(0,253);
            } catch (ignored) {}
            return { kind:r.initiatorType.slice(0,36), domain, status:r.responseStatus || 0,
                duration:ms(r.duration), bytes:r.transferSize || 0 };
        });
        const root = document.documentElement;
        return { width: innerWidth, height: innerHeight, contentWidth:root.scrollWidth, contentHeight:root.scrollHeight,
            elements:document.getElementsByTagName("*").length,
            headings:document.querySelectorAll("h1,h2,h3,h4,h5,h6").length,
            missingDescriptions:document.querySelectorAll("img:not([alt])").length, resourceCount:resources.length,
            firstByte:ms(timing && timing.responseStart), interactive:ms(timing && timing.domInteractive),
            complete:ms(timing && timing.loadEventEnd), resources:used };
    })()"""

    /** Coordinates are finite fractions. No page-supplied text or address
     * is interpolated into the JavaScript. */
    fun pick(x: Float, y: Float): String {
        require(x in 0f..1f && y in 0f..1f)
        return """(() => {
            const viewport = window.visualViewport;
            const x = $x * (viewport ? viewport.width : innerWidth) + (viewport ? viewport.offsetLeft : 0);
            const y = $y * (viewport ? viewport.height : innerHeight) + (viewport ? viewport.offsetTop : 0);
            const node = document.elementFromPoint(x, y);
            if (!node) return null;
            const segments = [];
            let item = node;
            for (let depth = 0; item && depth < 9; depth++, item = item.parentElement) {
                if (item.id && item.id.length <= 96) {
                    const id = "#" + CSS.escape(item.id);
                    if (document.querySelectorAll(id).length === 1) {
                        segments.unshift(id);
                        break;
                    }
                }
                let index = 1;
                for (let prev = item.previousElementSibling; prev; prev = prev.previousElementSibling) {
                    if (prev.localName === item.localName) index++;
                }
                segments.unshift(item.localName + ":nth-of-type(" + index + ")");
            }
            const rect = node.getBoundingClientRect();
            const style = getComputedStyle(node);
            return { tag:node.localName.slice(0,64), selector:segments.join(" > ").slice(0,2048),
                width:Math.round(rect.width), height:Math.round(rect.height),
                font:(style.fontWeight + " " + style.fontSize + " " + style.fontFamily).slice(0,300),
                foreground:style.color.slice(0,100), background:style.backgroundColor.slice(0,100) };
        })()"""
    }
}

private fun JSONObject.metric(name: String, range: IntRange = 0..100_000_000): Int {
    val n = get(name) as? Number ?: throw IllegalArgumentException(name)
    val integer = n.toInt()
    require(integer in range && integer.toDouble() == n.toDouble())
    return integer
}

private fun JSONObject.interval(name: String): Double {
    val value = (get(name) as? Number)?.toDouble() ?: throw IllegalArgumentException(name)
    require(value in 0.0..31_536_000_000.0)
    return value
}

private fun JSONObject.label(name: String, limit: Int, allowEmpty: Boolean = false): String {
    val value = get(name) as? String ?: throw IllegalArgumentException(name)
    require(value.length <= limit && (allowEmpty || value.isNotBlank()) &&
        value.none { it.isISOControl() || it.code in 0x2028..0x202e || it.code in 0x2066..0x2069 })
    return value
}

internal fun inspectionData(raw: String): JSONObject {
    require(raw.length <= 256 * 1024 && raw.toByteArray().size <= 256 * 1024)
    // Replies are flat objects with at most one list of resource objects.
    // Reject deep, page-controlled JSON before the platform JSON parser.
    var nesting = 0
    var quoted = false
    var escaped = false
    for (c in raw) {
        if (escaped) escaped = false
        else if (quoted && c == '\\') escaped = true
        else if (c == '"') quoted = !quoted
        else if (!quoted) {
            when (c) {
                '{', '[' -> require(++nesting <= 3)
                '}', ']' -> require(--nesting >= 0)
            }
        }
    }
    require(!quoted && nesting == 0 && raw.startsWith('{') && raw.endsWith('}'))
    return JSONTokener(raw).nextValue() as JSONObject
}

internal class WebResource(
    val kind: String, val domain: String, val status: Int, val duration: Double, val bytes: Long,
) {
    companion object {
        fun parse(item: JSONObject): WebResource {
            val domain = item.label("domain", 253, allowEmpty = true)
            require(domain.all { it.isLetterOrDigit() || it in ".-:[]" })
            val bytes = (item.get("bytes") as? Number)?.toDouble() ?: throw IllegalArgumentException()
            require(bytes in 0.0..1.0e15 && bytes == bytes.toLong().toDouble())
            return WebResource(item.label("kind", 36), domain, item.metric("status", 0..599), item.interval("duration"),
                bytes.toLong())
        }
    }
}

internal class PageReport(val location: String, data: JSONObject) {
    val width = data.metric("width")
    val height = data.metric("height")
    val contentWidth = data.metric("contentWidth")
    val contentHeight = data.metric("contentHeight")
    val elements = data.metric("elements")
    val headings = data.metric("headings")
    val missing = data.metric("missingDescriptions")
    val total = data.metric("resourceCount")
    val firstByte = data.interval("firstByte")
    val interactive = data.interval("interactive")
    val complete = data.interval("complete")
    val resources: List<WebResource> = data.getJSONArray("resources").let { list ->
        require(list.length() <= minOf(120, total))
        List(list.length()) { WebResource.parse(list.getJSONObject(it)) }
    }
    val summary get() = listOf(location, "Viewport $width × $height px", "Document $contentWidth × $contentHeight px",
        "Elements $elements · Headings $headings · Images missing alt $missing", "Resources $total",
        "First byte ${firstByte.toLong()} ms · Interactive ${interactive.toLong()} ms · Complete ${complete.toLong()} ms"
    ).joinToString("\n")
}

internal class ElementReport(val location: String, data: JSONObject) {
    val tag = data.label("tag", 64)
    val selector = data.label("selector", 2048)
    val size = "${data.metric("width")} × ${data.metric("height")} px"
    val font = data.label("font", 300)
    val foreground = data.label("foreground", 100)
    val background = data.label("background", 100)
    val summary get() = listOf(location, selector, size, font, "color: $foreground", "background: $background").joinToString("\n")
}

/** Explicit review can only append to the selected, still-current agent
 * draft. A new question, shell, folder or connection can't inherit it. */
internal class VisualDestination private constructor(val target: Target) {
    val host = target.host
    private val source = target.session
    private val folder = source.facts.folder
    private val account = host.accountKey
    private val profile = host.profile
    private val draft = source.agent
    val label = host.profile.name + " · " + source.facts.label + " · #" + source.id
    val valid get() = target.valid && source === host.selectedSession && !source.ended && source.facts.exitStatus == null &&
        source.facts.folder == folder && host.accountKey == account && profile.sameTarget(host.profile) &&
        draft.editable && !draft.stale(null) && source.agent === draft

    fun compose(fleet: Fleet, text: String, attachment: FileReference? = null) {
        if (!valid || host !in fleet.saved || fleet.locked) throw LinkException(Failure.Conflict)
        val body = if (text.isEmpty()) draft.text else appendReview(draft.text, text)
        val next = attachment?.addTo(body) ?: body
        if (next.toByteArray().size > AgentMessage.MAX_BYTES || '\u0000' in next) throw LinkException(Failure.Overflow)
        draft.task = false
        draft.change(next)
        if (attachment != null) draft.references.add(attachment)
        fleet.open(AgentPage(host, source, forceNew = true))
    }

    companion object {
        fun on(host: Computer): VisualDestination? {
            val source = host.selectedSession ?: return null
            if (source.raw || source.ended || !host.profile.isBridge || !host.interactive) return null
            return VisualDestination(Target(source))
        }
    }
}

internal class WebInspection(val tab: WebTab, val pick: Boolean) {
    private val revision = tab.revision
    private val url = tab.address.url
    private val original = tab.view
    val location = tab.address.saved(false)
    val forAgent = if (tab.browser.privateSession) null else VisualDestination.on(tab.browser.host)
    val valid get() = tab.browser.selected === tab && original != null && tab.view === original &&
        tab.revision == revision && tab.address.url == url && tab.loadedPage
    var page by mutableStateOf<PageReport?>(null)
    var element by mutableStateOf<ElementReport?>(null)
    var notes by mutableStateOf("")
    var error by mutableStateOf<Int?>(null)
    var debug by mutableStateOf(false)
    val summary get() = element?.summary ?: page?.summary

    suspend fun read(x: Float = 0f, y: Float = 0f) {
        if (!valid) throw LinkException(Failure.Conflict)
        val expression = if (pick) PageMetrics.pick(x, y) else PageMetrics.REPORT
        val reply = tab.inspector.measure(checkNotNull(original), expression)
        if (!valid) throw LinkException(Failure.Conflict)
        val data = inspectionData(reply)
        if (pick) element = ElementReport(location, data) else page = PageReport(location, data)
    }

    fun transfer(fleet: Fleet) {
        val destination = forAgent ?: return
        val text = summary ?: return
        if (!valid) {
            error = R.string.target_changed
            return
        }
        try {
            destination.compose(fleet, if (notes.isBlank()) text else text + "\n\n" + notes.trim())
        } catch (problem: LinkException) {
            error = if (problem.failure == Failure.Overflow) R.string.attach_long else R.string.target_changed
        }
    }
}
