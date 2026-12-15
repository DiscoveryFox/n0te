package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiWebMark
import uniffi.n0te_ffi.webMarkForGuest
import uniffi.n0te_ffi.webMarkScript
import uniffi.n0te_ffi.webMarksClearScript

/** Marking a web page with the pen: which touch marks, a stroke in pieces, the page's script. */
class WebMarksTest {
    @Test fun thePenMarksAFingerScrollsUnlessItDraws() {
        assertEquals(WebMarks.Route.MARK, WebMarks.route(stylus = true, penOnly = true))
        assertEquals(WebMarks.Route.PAGE, WebMarks.route(stylus = false, penOnly = true))
        assertEquals("Nur Stift off: the finger draws", WebMarks.Route.MARK, WebMarks.route(stylus = false, penOnly = false))
        assertTrue("a tap: it must not click", WebMarks.tap(3f, 4f, 8f))
        assertFalse(WebMarks.tap(6f, 7f, 8f))
        assertEquals(listOf("marker", "pen", "laser"), WebMarks.KINDS.map { it.first })
        assertEquals(5, WebMarks.colours.size)
    }

    @Test fun aStrokeGoesInPiecesEachPointOnceTheLiftEndsIt() {
        val m = Marking("pen", WebMarks.colours[1])
        assertTrue("no stroke yet", m.flush().isEmpty())
        val first = m.down(10f, 10f, now = 1000)
        val d = first.single() as FfiWebMark.Draw
        assertEquals(1u, d.stroke)
        assertEquals("pen", d.kind)
        assertEquals(listOf(10f, 10f), d.points)
        assertFalse(d.done)
        m.add(10.2f, 10.1f, now = 1010)
        assertTrue("too close: left out", m.flush().isEmpty())
        m.add(20f, 10f, now = 1020)
        m.add(30f, 10f, now = 1030)
        assertEquals(listOf(20f, 10f, 30f, 10f), (m.flush().single() as FfiWebMark.Draw).points)
        val last = m.up(40f, 10f, now = 1040).single() as FfiWebMark.Draw
        assertEquals(listOf(40f, 10f), last.points)
        assertTrue(last.done)
        assertFalse(m.drawing)
        // The preview: the points that came lately (and the one before, to join them).
        assertEquals(listOf(30f, 10f, 40f, 10f), m.newest(15, now = 1050))
        assertTrue(m.newest(15, now = 5000).isEmpty())
        // The next stroke has the next number; a down during one ends it first; given up: its number.
        m.down(1f, 1f, now = 2000)
        val both = m.down(5f, 5f, now = 2010)
        assertEquals(listOf(2u, 3u), both.map { (it as FfiWebMark.Draw).stroke })
        assertTrue((both[0] as FfiWebMark.Draw).done)
        assertEquals(3, m.cancel())
        assertNull(m.cancel())
        assertTrue(m.up(1f, 1f, now = 2020).isEmpty())
    }

    @Test fun theScriptCarriesNumbersOnlyAndAGuestsMarkStaysOnThePage() {
        val s = webMarkScript(2u, FfiWebMark.Draw(9u, "laser", 0xFFFF3B30.toInt().toUInt(), listOf(400f, 150f, 800f, 600f), true), 800f, 600f)
        assertTrue(s, s.endsWith(".draw(2,9,2,16726832,4,1,[0.5,0.25,1,1],1)"))
        assertTrue(webMarksClearScript().endsWith(".clear(-1)"))
        val g = webMarkForGuest(FfiWebMark.Draw(1u, "marker", 0u, listOf(-5f, 900f), false), 800u, 600u) as FfiWebMark.Draw
        assertEquals(listOf(0f, 599f), g.points)
        assertNull("nothing to say", webMarkForGuest(FfiWebMark.Draw(1u, "marker", 0u, emptyList(), false), 800u, 600u))
        assertEquals(FfiWebMark.Clear, webMarkForGuest(FfiWebMark.Clear, 1u, 1u))
    }
}
