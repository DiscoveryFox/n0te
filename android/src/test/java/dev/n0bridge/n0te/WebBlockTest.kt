package dev.n0bridge.n0te

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiWebMark
import uniffi.n0te_ffi.blockerBlocks
import uniffi.n0te_ffi.blockerBuild
import uniffi.n0te_ffi.blockerCosmeticScript
import uniffi.n0te_ffi.blockerDue
import uniffi.n0te_ffi.blockerOffHere
import uniffi.n0te_ffi.blockerSetOff
import uniffi.n0te_ffi.blockerSetup
import uniffi.n0te_ffi.blockerStore
import uniffi.n0te_ffi.webMarkEnded
import uniffi.n0te_ffi.webMarkFinishScript
import uniffi.n0te_ffi.webMarksForget
import uniffi.n0te_ffi.webMarksKeep
import uniffi.n0te_ffi.webMarksKept
import uniffi.n0te_ffi.webMarksNeedText
import uniffi.n0te_ffi.webMarksRestoreScript

/** pkg2 K: the blocker and kept marks as the tablet's WebTab / WebPane call them (no download: lists are handed over here). */
class WebBlockTest {
    @Test fun aDownloadLongerThanAllowedIsRefused() {
        assertArrayEquals(byteArrayOf(1, 2, 3), WebBlock.read(java.io.ByteArrayInputStream(byteArrayOf(1, 2, 3)), 3))
        assertNull(WebBlock.read(java.io.ByteArrayInputStream(ByteArray(10)), 9))
    }

    @Test fun theCoreBlocksHidesAndStaysOffWhereTurnedOff() {
        val dir = java.nio.file.Files.createTempDirectory("n0te-block").toString()
        blockerSetup(dir, true, true, "")
        assertEquals(4, blockerDue(1L).size)
        blockerBuild()
        // The built-in rules before any list: a tracker as a third party, never the page itself.
        assertTrue(blockerBlocks("https://www.google-analytics.com/analytics.js", "https://news.de/", "*/*", false))
        assertFalse(blockerBlocks("https://www.google-analytics.com/analytics.js", "https://news.de/", "*/*", true))
        assertTrue(blockerCosmeticScript("https://news.de/").contains("#onetrust-consent-sdk{display:none!important}"))
        // A list handed over: its rules.
        assertTrue(blockerStore("easylist", "[Adblock Plus 2.0]\n||ads.example^\n##.promo\n", "\"e\"", "", 5L))
        assertEquals(listOf("EasyList"), blockerBuild())
        assertTrue(blockerBlocks("https://ads.example/a.gif", "https://news.de/", "image/*", false))
        // "Blocker auf dieser Seite" off.
        val off = blockerSetOff("", "https://www.news.de/x", true)
        assertEquals("news.de", off)
        assertTrue(blockerOffHere(off, "https://news.de/"))
        blockerSetup(dir, true, true, off)
        assertFalse(blockerBlocks("https://ads.example/a.gif", "https://news.de/", "image/*", false))
        assertEquals("", blockerCosmeticScript("https://news.de/"))
        assertEquals("", blockerSetOff(off, "https://news.de/", false))
        // Both switches off: nothing due, nothing blocked.
        blockerSetup(dir, false, false, "")
        assertTrue(blockerDue(Long.MAX_VALUE / 2).isEmpty())
        assertFalse(blockerBlocks("https://ads.example/a.gif", "https://x.de/", "*/*", false))
    }

    @Test fun keptMarksGoInAndComeBackAsAScript() {
        val dir = java.nio.file.Files.createTempDirectory("n0te-marks").toString()
        assertEquals(7u, webMarkEnded(FfiWebMark.Draw(7u, "marker", 1u, emptyList(), true)))
        assertNull(webMarkEnded(FfiWebMark.Draw(7u, "laser", 1u, emptyList(), true)))
        assertTrue(webMarkFinishScript(0u, 7u, true, true).endsWith(".finish(0,7,1,1)"))
        // evaluateJavascript hands the answer over JSON-quoted.
        val answer = "\"{\\\"t\\\":\\\"text\\\",\\\"c\\\":1,\\\"q\\\":\\\"Licht\\\",\\\"p\\\":\\\"\\\",\\\"s\\\":\\\"\\\",\\\"o\\\":4}\""
        assertTrue(webMarksKeep(dir, "nb", "https://a.de/", answer, 1L))
        assertFalse(webMarksKeep(dir, "nb", "https://a.de/", "\"\"", 2L))
        assertEquals(1u, webMarksKept(dir, "nb", "https://a.de/#x"))
        assertTrue(webMarksNeedText(dir, "nb", "https://a.de/"))
        val text = "\"[\\\"n0te\\\",\\\"Das Licht\\\"]\""
        assertTrue(webMarksRestoreScript(dir, "nb", "https://a.de/", text).endsWith(""".restore([{"t":"text","o":4,"n":5,"q":"Licht","c":1}])"""))
        webMarksForget(dir, "nb", "https://a.de/")
        assertEquals(0u, webMarksKept(dir, "nb", "https://a.de/"))
    }
}
