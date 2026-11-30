package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The selection's "Linie" menu reads and changes only what core ink can dash. */
class LineStyleTest {
    @Test fun theDashIsInBitsFourAndFive() {
        assertEquals(0, LineStyle.dashOf(0x00))
        assertEquals(1, LineStyle.dashOf(0x10))
        assertEquals(2, LineStyle.dashOf(0x20))
        assertEquals(3, LineStyle.dashOf(0x33))
    }

    @Test fun penStrokesAndFillsHaveALinePencilAndMarkerDont() {
        assertTrue(LineStyle.dashable(0x00))
        assertTrue(LineStyle.dashable(0x20))
        assertTrue("a hatched fill", LineStyle.dashable(0x13))
        assertFalse("pencil", LineStyle.dashable(0x01))
        assertFalse("marker", LineStyle.dashable(0x02))
        assertEquals(4, LineStyle.NAMES.size)
        assertEquals(LineStyle.NAMES.size, LineStyle.DONE.size)
    }
}
