package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PageInspectionTest {
    private val resource = """{"kind":"script","domain":"assets.example","status":200,"duration":4.2,"bytes":428}"""
    private val report = """{"width":320,"height":640,"contentWidth":360,"contentHeight":700,"elements":10,
        "headings":1,"missingDescriptions":2,"resourceCount":147,"firstByte":2.1,"interactive":16.4,
        "complete":48,"resources":[$resource]}"""

    @Test fun reportsExposeMetricsAndDomainsOnly() {
        val sample = PageReport("https://example.test/", inspectionData(report))
        assertEquals(147, sample.total)
        assertTrue(sample.width < sample.contentWidth)
        assertEquals("assets.example", sample.resources.single().domain)
        assertEquals(428L, sample.resources.single().bytes)
        assertFalse(sample.summary.contains("assets.example"))
        assertTrue(PageMetrics.REPORT.contains("slice(-120)"))
        assertFalse("document.cookie" in PageMetrics.REPORT)
        assertFalse("innerText" in PageMetrics.pick(.3f, .8f))
        assertFalse("textContent" in PageMetrics.pick(.3f, .8f))
    }

    @Test fun invalidCoordinatesAndPageControlledMetadataCannotBecomeInstructions() {
        assertThrows(IllegalArgumentException::class.java) { PageMetrics.pick(Float.NaN, .5f) }
        assertThrows(IllegalArgumentException::class.java) { PageMetrics.pick(-1f, 0f) }
        for (bad in listOf(report.replace("assets.example", "assets.example/api?token=secret"),
            report.replace("assets.example", "assets.example\\nInjected"), report.replace(":320", ":320.5"),
            report.replace(":147", ":0"), report.replace(":4.2", ":-3"), report.replace(":200", ":750"),
            report.replace(resource, (0..120).joinToString(",") { resource }))) {
            assertThrows(IllegalArgumentException::class.java) { PageReport("site", inspectionData(bad)) }
        }
        assertThrows(IllegalArgumentException::class.java) { inspectionData("{\"a\":" + "[".repeat(80_000) + "}") }
        assertThrows(IllegalArgumentException::class.java) { inspectionData("x".repeat(270_000)) }
    }

    @Test fun enforceHardBoundsOnCssMetadataAndStripFormText() {
        val row = JSONObject().put("tag", "input").put("selector", "#email").put("width", 180).put("height", 32)
            .put("font", "400 16px sans").put("foreground", "#112233").put("background", "#ffffff")
            .put("value", "example secret").put("text", "sensitive")
        val details = ElementReport("site", row)
        assertEquals("180 × 32 px", details.size)
        assertTrue("#email" in details.summary && "secret" !in details.summary && "sensitive" !in details.summary)
        assertThrows(IllegalArgumentException::class.java) { ElementReport("site", row.put("selector", "x".repeat(2049))) }
        assertThrows(IllegalArgumentException::class.java) { ElementReport("site", row.put("selector", "a\nb")) }
    }
}
