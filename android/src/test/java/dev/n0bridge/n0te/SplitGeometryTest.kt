package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Two notebooks side by side: where the panes go, where the divider rests, what is kept. */
class SplitGeometryTest {
    @Test fun onePaneTakesTheWholeScreen() {
        assertEquals(listOf(Area(0, 0, 2560, 1600)), SplitGeometry.rects(2560, 1600, 1, 0.3f, 12))
    }

    @Test fun twoPanesShareTheWidthOnALandscapeScreenWithAGapBetween() {
        val (a, b) = SplitGeometry.rects(2560, 1600, 2, 0.5f, 12)
        assertEquals(Area(0, 0, 1274, 1600), a)
        assertEquals(Area(1286, 0, 2560, 1600), b)
        assertEquals(12, b.left - a.right)
    }

    @Test fun uprightTheyStandAboveEachOther() {
        val (a, b) = SplitGeometry.rects(1600, 2560, 2, 1f / 3f, 10)
        assertEquals(0, a.top); assertEquals(1600, a.width())
        assertEquals(853 - 5, a.bottom)
        assertEquals(853 + 5, b.top); assertEquals(2560, b.bottom)
    }

    @Test fun aPaneShownAloneTakesEverythingTheOtherNothing() {
        val r = SplitGeometry.rects(2560, 1600, 2, 0.5f, 12, maxed = 1)
        assertTrue(r[0].isEmpty)
        assertEquals(Area(0, 0, 2560, 1600), r[1])
    }

    @Test fun theDividerNeverLeavesAPaneTooSmall() {
        val (a, _) = SplitGeometry.rects(2000, 1000, 2, 0.01f, 0)
        assertEquals(200, a.width())
    }

    @Test fun lettingGoSnapsToThirdsAndTheHalfOrClosesAtTheEdges() {
        // Any size: it rests where it is let go (it snapped to thirds).
        assertEquals(SplitGeometry.Release.Snap(0.46f), SplitGeometry.release(0.46f))
        assertEquals(SplitGeometry.Release.Snap(0.30f), SplitGeometry.release(0.30f))
        assertEquals(SplitGeometry.Release.Snap(0.80f), SplitGeometry.release(0.80f))
        assertEquals(SplitGeometry.Release.Close(0), SplitGeometry.release(0.08f))
        assertEquals(SplitGeometry.Release.Close(1), SplitGeometry.release(0.93f))
        assertEquals(0, SplitGeometry.closing(0.1f))
        assertEquals(-1, SplitGeometry.closing(0.5f))
    }

    @Test fun thePanesAreKeptWhenTheScreenIsRebuilt() {
        val s = SplitGeometry.saveState(listOf("nb-a", "nb-a"), main = 1, active = 0, fraction = 2f / 3f)
        val r = SplitGeometry.readState(s)!!
        assertEquals(listOf("nb-a", "nb-a"), r.ids)
        assertEquals(1, r.main); assertEquals(0, r.active)
        assertEquals(2f / 3f, r.fraction, 1e-6f)
        // Broken or missing: nothing (the notebook opens alone as usual).
        assertNull(SplitGeometry.readState(null))
        assertNull(SplitGeometry.readState("garbage"))
        assertEquals(0, SplitGeometry.readState("nb-a\n7|9|5")!!.main)
    }

    @Test fun theDividersMenuOpensBesideTheTapAndStaysOnScreen() {
        // Right of the tap, its middle at the tap's height.
        assertEquals(1294 to 600, SplitGeometry.menuAt(1280, 800, 500, 400, 2560, 1600, 14))
        // No room on the right: left of it; near the top or bottom edge: inside the window.
        assertEquals(1766 to 14, SplitGeometry.menuAt(2280, 50, 500, 400, 2560, 1600, 14))
        assertEquals(1294 to 1186, SplitGeometry.menuAt(1280, 1590, 500, 400, 2560, 1600, 14))
    }

    @Test fun morePanesAreCutAgainAndCloseIntoThePartBeside() {
        // 1 | 2, then 2 split above/below with 3 (core panes through the FFI).
        val two = uniffi.n0te_ffi.panesTwo(true, 0.5f, 1u, 2u)
        val three = uniffi.n0te_ffi.panesSplit(two, 2u, 3u, false)
        assertEquals(listOf(1uL, 2uL, 3uL), uniffi.n0te_ffi.panesKeys(three))
        val l = uniffi.n0te_ffi.panesLayout(three, 1000f, 600f, 6f)
        val at = { k: ULong -> l.panes.first { it.key == k } }
        assertEquals(497f, at(1u).w, 0.01f); assertEquals(600f, at(1u).h, 0.01f)
        assertEquals(503f, at(3u).x, 0.01f); assertEquals(303f, at(3u).y, 0.01f)
        assertEquals(2, l.cuts.size)
        assertEquals(3uL, uniffi.n0te_ffi.panesNextAfter(three, 2u))
        // Closing one of three: two left in their cut; one of two: back to the usual split ("").
        val back = uniffi.n0te_ffi.panesWithout(three, 2u)
        assertEquals(listOf(1uL, 3uL), uniffi.n0te_ffi.panesKeys(back))
        assertEquals("", uniffi.n0te_ffi.panesWithout(back, 1u))
        assertEquals("", uniffi.n0te_ffi.panesSplit(two, 9u, 4u, true))
    }

    @Test fun areasKnowWhatTheyContain() {
        val a = Area(10, 10, 20, 20)
        assertTrue(a.contains(10, 10)); assertTrue(!a.contains(20, 20)); assertTrue(!Area.NONE.contains(0, 0))
    }
}
