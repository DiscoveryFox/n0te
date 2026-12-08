package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.instrumentContains
import uniffi.n0te_ffi.instrumentFitted
import uniffi.n0te_ffi.instrumentGrip
import uniffi.n0te_ffi.instrumentGripDragged
import uniffi.n0te_ffi.instrumentScaledAbout
import uniffi.n0te_ffi.instrumentShape

/** Instruments made larger or smaller (core instruments): the bindings the view uses. */
class InstrumentSizeTest {
    private val mm = 72f / 25.4f

    @Test
    fun aSmallerRulerKeepsPageMillimetres() {
        val half = instrumentShape(0u, 0.5f)
        // The top edge's marks (y < 0): one page millimetre apart.
        val xs = half.marks.chunked(5).filter { it[1] < 0f }.map { it[0] }
        assertTrue(xs.size > 50)
        assertTrue(xs.zipWithNext().all { (a, b) -> kotlin.math.abs(b - a - mm) < 1e-3f })
        assertEquals(560f / 4f, half.outline[2], 1e-3f)
        assertTrue(instrumentContains(0u, 0f, 0f, 0f, 0.5f, 130f, 0f))
        assertTrue(!instrumentContains(0u, 0f, 0f, 0f, 0.5f, 150f, 0f))
    }

    @Test
    fun fittedPinchedAndGripped() {
        // A small view (far zoomed in): the Geodreieck lies whole in it.
        val f = instrumentFitted(1u, 1000f, 500f, 1120f, 580f)
        assertTrue(f[3] < 1f)
        assertEquals(0f, f[2], 0f)
        // A pinch about a point keeps it there.
        val s = instrumentScaledAbout(1u, 100f, 100f, 0f, 1f, 2f, 140f, 70f)
        assertEquals(2f, s[2], 1e-4f)
        assertEquals(60f, s[0], 1e-3f); assertEquals(130f, s[1], 1e-3f)
        // The grip dragged twice as far from the 0: twice as large.
        val g = instrumentGrip(1u, 1f)
        assertEquals(2f, instrumentGripDragged(1u, 0f, 0f, 1f, g[0], g[1], 2 * g[0], 2 * g[1]), 1e-3f)
    }
}
