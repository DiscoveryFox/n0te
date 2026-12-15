package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiBackground

/**
 * Package S as the app relies on the core: the current page (zoomed far out the one at the top,
 * where the outline's jump puts it), the jump's zoom (items 24), the paper under a cut-out (12).
 */
class PageViewContractTest {
    private val tops = (0 until 10).map { it * 882f }
    private val bottoms = tops.map { it + 842f }

    @Test fun zoomedFarOutTheCurrentPageIsTheOneAtTheTop() {
        // About five pages in view, page 3 at the top (just jumped to): page 3, not page 5.
        val top = 3 * 882f - 28f
        assertEquals(3u, uniffi.n0te_ffi.currentPage(tops, bottoms, top, top + 4400f))
        // Zoomed in: the page in view.
        assertEquals(2u, uniffi.n0te_ffi.currentPage(tops, bottoms, 2 * 882f + 100f, 2 * 882f + 380f))
        assertNull(uniffi.n0te_ffi.currentPage(emptyList(), emptyList(), 0f, 100f))
    }

    @Test fun aJumpZoomsInToTheWidthAskedForNeverOut() {
        // A tablet's tall screen: its width decides (the whole page fits at 2.0).
        assertEquals(1.5f, uniffi.n0te_ffi.jumpZoom(0.75f, 1190f, 2400f, 595f, 842f, 0.2f), 1e-4f)
        assertEquals(2.5f, uniffi.n0te_ffi.jumpZoom(0.75f, 1190f, 2400f, 595f, 842f, 2.5f), 0f)
        assertEquals(0.2f, uniffi.n0te_ffi.jumpZoom(0f, 1190f, 2400f, 595f, 842f, 0.2f), 0f)
    }

    @Test fun squaredPaperUnderACutOutHasItsLinesWhereThePageHasThem() {
        val r = uniffi.n0te_ffi.paperRuling(FfiBackground.GRID, 17f, 595f, 842f, false, 20f, 30f, 100f, 60f)
        // Vertical lines at x = 34, 51, 68, 85, horizontal ones at y = 34, 51 (4 floats each).
        val xs = r.lines.chunked(4).filter { it[0] == it[2] }.map { it[0] }
        val ys = r.lines.chunked(4).filter { it[1] == it[3] }.map { it[1] }
        assertEquals(listOf(34f, 51f, 68f, 85f), xs)
        assertEquals(listOf(34f, 51f), ys)
        assertTrue(uniffi.n0te_ffi.paperRuling(FfiBackground.BLANK, 17f, 595f, 842f, false, 0f, 0f, 100f, 100f).lines.isEmpty())
        val dots = uniffi.n0te_ffi.paperRuling(FfiBackground.DOTS, 20f, 0f, 0f, true, -30f, -30f, 10f, 10f).dots
        assertEquals(listOf(-20f, -20f, 0f, -20f, -20f, 0f, 0f, 0f), dots)
    }
}
