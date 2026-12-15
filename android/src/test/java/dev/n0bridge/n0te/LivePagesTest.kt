package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Live web pages as pages (LivePages): where a finger lands on the web view, the bar's place, the core's rules as the app uses them. */
class LivePagesTest {
    @Test
    fun aPagePointLandsOnTheWebViewInItsShape() {
        // A laptop page (960 × 540 pt) on a web view laid out 1280 × 720 dp at density 2.
        assertEquals(1280f to 720f, WebPageRules.toView(480f, 270f, 960f, 540f, 2560, 1440))
        assertEquals(0f to 1440f, WebPageRules.toView(-10f, 9999f, 960f, 540f, 2560, 1440))
        assertEquals(0f to 0f, WebPageRules.toView(5f, 5f, 0f, 540f, 2560, 1440))
    }

    @Test
    fun theBarSitsAboveThePagesRightCornerAndStaysInView() {
        // Above the page, right-aligned.
        assertEquals(570f to 58f, WebPageRules.barAt(100f, 100f, 800f, 500f, 1200f, 900f, 230f, 40f, 220f))
        // The page's top out of view: at the top of the view, on the page.
        assertEquals(570f to 4f, WebPageRules.barAt(100f, -300f, 800f, 500f, 1200f, 900f, 230f, 40f, 220f))
        // Right edge out of view: inside it.
        assertEquals(966f to 58f, WebPageRules.barAt(100f, 100f, 1500f, 500f, 1200f, 900f, 230f, 40f, 220f))
        // Out of view, or too small to use: none.
        assertNull(WebPageRules.barAt(100f, 1000f, 800f, 1400f, 1200f, 900f, 230f, 40f, 220f))
        assertNull(WebPageRules.barAt(100f, 100f, 250f, 200f, 1200f, 900f, 230f, 40f, 220f))
        assertEquals("example.org", WebPageRules.title("https://www.example.org/a?b"))
    }

    @Test
    fun aPictureOfOneColourIsBlank() {
        assertTrue(WebPageRules.blank(IntArray(81) { -1 }))
        assertTrue(WebPageRules.blank(IntArray(0)))
        assertFalse(WebPageRules.blank(IntArray(81) { if (it == 40) 0xFF3366CC.toInt() else -1 }))
    }

    @Test
    fun theCoreMakesWebPagesAndSaysWhichRunAndWhenAPictureIsDue() {
        val formats = uniffi.n0te_ffi.webFormats()
        assertEquals(listOf("a4", "a4-landscape", "tablet", "laptop", "square"), formats.map { it.id })
        val spec = uniffi.n0te_ffi.webPageSpec("https://example.org/x", "laptop")
        assertNotNull(spec)
        assertEquals(960f, spec!!.width)
        assertEquals("https://example.org/x", spec.webUrl)
        assertNull(uniffi.n0te_ffi.webPageSpec("file:///sdcard/a", "laptop"))
        assertEquals(listOf(1280u, 720u), uniffi.n0te_ffi.webViewport(960f, 540f))
        assertEquals("Tablet", uniffi.n0te_ffi.webFormatName(960f, 600f))
        // The page holding the view's middle runs first; far ones don't.
        val ids = listOf("a", "b", "far")
        val rects = listOf(0f, 0f, 960f, 540f, 0f, 600f, 960f, 1140f, 0f, 9000f, 960f, 9540f)
        assertEquals(listOf("b", "a"), uniffi.n0te_ffi.webLivePages(ids, rects, listOf(0f, 500f, 960f, 1300f), uniffi.n0te_ffi.webMaxLive(), null))
        assertEquals(listOf("far", "b"), uniffi.n0te_ffi.webLivePages(ids, rects, listOf(0f, 500f, 960f, 1300f), 2u, "far"))
        assertTrue(uniffi.n0te_ffi.webSnapshotDue("settled", -1L, true))
        assertFalse(uniffi.n0te_ffi.webSnapshotDue("settled", 5000L, true))
        assertTrue(uniffi.n0te_ffi.webSnapshotDue("asked", 5L, true))
        assertTrue(uniffi.n0te_ffi.webSnapshotDue("leaving", 5L, false))
        assertEquals(listOf(1280u, 720u), uniffi.n0te_ffi.webSnapshotSize(2560u, 1440u).take(2))
    }
}
